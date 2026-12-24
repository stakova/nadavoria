//! What the window shows, without the window: pages, the way back, and where each row lies.

use std::{ops::Range, time::Instant};

use crate::{
    cache::Entry,
    error::Error,
    model::{Card, CardKind, Filter, Item, Shelf, Track},
};

/// How high rows are, in the window's logical pixels, and how many cards one holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sizes {
    pub track: f32,
    pub heading: f32,
    pub cards: f32,
    pub columns: usize,
}

impl Sizes {
    pub fn of(&self, r: &RowRef) -> f32 {
        match r {
            RowRef::Heading(_) => self.heading,
            RowRef::Track(..) => self.track,
            RowRef::Cards(..) => self.cards,
        }
    }
}
const MAX_PLAYED: usize = 100;
/// Pages to go back through.
const MAX_VIEWS: usize = 30;

#[derive(Clone, PartialEq, Debug)]
pub enum Place {
    Home,
    Search,
    Library,
    Queue,
    NowPlaying,
    Settings,
    Page(CardKind, String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Items {
    Tracks(Vec<Track>),
    Cards(Vec<Card>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    /// Drawn above the items unless empty.
    pub title: String,
    pub items: Items,
}

impl Place {
    /// Shows what changes on this computer, so it is read anew every time.
    pub fn is_ours(&self) -> bool {
        matches!(self, Place::Queue | Place::Library | Place::NowPlaying | Place::Settings)
    }

    /// Where it stands in the sidebar.
    fn rank(&self) -> Option<u8> {
        match self {
            Place::Home => Some(0),
            Place::Search => Some(1),
            Place::Queue => Some(2),
            Place::Library => Some(3),
            Place::Settings => Some(4),
            Place::NowPlaying | Place::Page(..) => None,
        }
    }

    /// The side a page comes in from, right and down: the sidebar's lie below each other, and
    /// what they lead to lies to the right.
    pub fn side(from: &Place, to: &Place, back: bool) -> (f32, f32) {
        match (from.rank(), to.rank()) {
            (Some(a), Some(b)) if a == b => (0.0, 0.0),
            (Some(a), Some(b)) => (0.0, if b > a { 1.0 } else { -1.0 }),
            (Some(_), None) => (1.0, 0.0),
            (None, Some(_)) => (-1.0, 0.0),
            (None, None) => (if back { -1.0 } else { 1.0 }, 0.0),
        }
    }
}

impl Block {
    pub fn is_empty(&self) -> bool {
        match &self.items {
            Items::Tracks(t) => t.is_empty(),
            Items::Cards(c) => c.is_empty(),
        }
    }

    pub fn tracks(&self) -> &[Track] {
        match &self.items {
            Items::Tracks(t) => t,
            Items::Cards(_) => &[],
        }
    }
}

pub fn blocks(shelves: Vec<Shelf>) -> Vec<Block> {
    let mut out = vec![];
    for s in shelves {
        let (mut tracks, mut cards) = (vec![], vec![]);
        for i in s.items {
            match i {
                Item::Track(t) => tracks.push(t),
                Item::Card(c) => cards.push(c),
            }
        }
        let mut title = s.title;
        if !tracks.is_empty() {
            out.push(Block { title: std::mem::take(&mut title), items: Items::Tracks(tracks) });
        }
        if !cards.is_empty() {
            out.push(Block { title, items: Items::Cards(cards) });
        }
    }
    out
}

/// The library as far as this computer knows it; `Ui::load_library` asks YouTube for the rest.
pub fn library_sections(signed_in: bool, entries: &[Entry], coming: &[Track]) -> Vec<Block> {
    let kept = entries.iter().filter(|e| e.pinned && !coming.iter().any(|c| c.video_id == e.track.video_id));
    let downloads = coming.iter().cloned().chain(kept.map(|e| e.track.clone())).collect();
    let played = entries.iter().filter(|e| !e.pinned).take(MAX_PLAYED).map(|e| e.track.clone()).collect();
    let block = |title: &str, items| Block { title: title.into(), items };
    let mut out = vec![block("Downloads", Items::Tracks(downloads))];
    if signed_in {
        let liked = Card {
            kind: CardKind::Playlist,
            id: "LM".into(),
            title: "Liked songs".into(),
            subtitle: String::new(),
            thumb: String::new(),
        };
        out.push(block("Playlists", Items::Cards(vec![liked])));
        out.push(block("Albums", Items::Cards(vec![])));
        out.push(block("Artists", Items::Cards(vec![])));
    }
    out.push(block("Recently played", Items::Tracks(played)));
    out
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    /// Nothing was asked for yet.
    Blank,
    Loading,
    Ready,
    Failed {
        why: String,
        retry: bool,
    },
}

/// What a request brought.
#[derive(Default)]
pub struct Loaded {
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
    pub blocks: Vec<Block>,
    pub more: Option<String>,
}

pub struct View {
    pub place: Place,
    pub state: State,
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
    pub blocks: Vec<Block>,
    pub more: Option<String>,
    pub scroll: f32,
    pub query: String,
    pub filter: Filter,
    pub loaded_at: Option<Instant>,
    /// The queue's version when it was filled from here, for tracks still to come.
    pub queued: Option<u64>,
    /// The newest request for this page; answers to older ones are dropped.
    ticket: u64,
}

#[derive(Default)]
pub struct Views {
    /// The last one shows.
    stack: Vec<View>,
    tickets: u64,
}

impl Views {
    pub fn get(&self) -> Option<&View> {
        self.stack.last()
    }

    pub fn now(&self) -> &View {
        self.stack.last().expect("a page is open")
    }

    pub fn now_mut(&mut self) -> &mut View {
        self.stack.last_mut().expect("a page is open")
    }

    /// Opens a page; `true` when it is new and wants loading. One that is open already comes to
    /// the front as it was.
    pub fn go(&mut self, place: Place) -> bool {
        if let Some(i) = self.stack.iter().position(|v| v.place == place) {
            let v = self.stack.remove(i);
            self.stack.push(v);
            return false;
        }
        if self.stack.len() == MAX_VIEWS {
            self.stack.remove(0);
        }
        self.stack.push(View {
            place,
            state: State::Blank,
            title: String::new(),
            subtitle: String::new(),
            thumb: String::new(),
            blocks: vec![],
            more: None,
            scroll: 0.0,
            query: String::new(),
            filter: Filter::Songs,
            loaded_at: None,
            queued: None,
            ticket: 0,
        });
        true
    }

    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    pub fn back(&mut self) -> bool {
        self.can_go_back() && self.stack.pop().is_some()
    }

    /// Starts a request for the page that shows, and gives the ticket its answer needs.
    pub fn begin(&mut self) -> u64 {
        self.tickets += 1;
        let ticket = self.tickets;
        let v = self.now_mut();
        (v.ticket, v.state, v.scroll, v.more) = (ticket, State::Loading, 0.0, None);
        ticket
    }

    /// Takes what is typed in the search field; `true` when it wants loading.
    pub fn asks(&mut self, query: &str) -> bool {
        let v = self.now_mut();
        let known = match v.state {
            State::Blank => query.trim().is_empty(),
            State::Loading | State::Ready => v.query == query.trim(),
            State::Failed { .. } => false,
        };
        v.query = query.trim().into();
        !known
    }

    /// After signing in, out or over: what was loaded belongs to somebody else.
    pub fn forget(&mut self) {
        self.stack.drain(..self.stack.len().saturating_sub(1));
    }

    pub fn find(&mut self, place: &Place) -> Option<&mut View> {
        self.stack.iter_mut().find(|v| v.place == *place)
    }

    pub fn holder(&mut self, ticket: u64) -> Option<&mut View> {
        self.stack.iter_mut().find(|v| v.ticket == ticket)
    }

    /// Takes an answer; `true` when the page that shows changed.
    pub fn finish(&mut self, ticket: u64, r: Result<Loaded, Error>) -> bool {
        let Some(v) = self.holder(ticket) else { return false };
        match r {
            Ok(l) => {
                (v.title, v.subtitle, v.thumb) = (l.title, l.subtitle, l.thumb);
                (v.blocks, v.more) = (l.blocks, l.more);
                (v.state, v.loaded_at) = (State::Ready, Some(Instant::now()));
            }
            Err(e) => {
                v.blocks.clear();
                v.state = State::Failed { why: e.to_string(), retry: e.retryable() };
            }
        }
        self.now().ticket == ticket
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum RowRef {
    /// Numbers are of a block, and of an item in it.
    Heading(usize),
    Track(usize, usize),
    Cards(usize, Range<usize>),
}

/// The rows of a page and where they begin. The window only builds those in sight.
#[derive(Default)]
pub struct Layout {
    pub rows: Vec<(f32, RowRef)>,
    pub height: f32,
}

impl Layout {
    /// `top` is where the first row begins.
    pub fn new(blocks: &[Block], top: f32, sizes: &Sizes) -> Layout {
        let mut l = Layout { rows: vec![], height: top };
        let mut put = |r: RowRef| {
            let h = sizes.of(&r);
            l.rows.push((l.height, r));
            l.height += h;
        };
        for (b, block) in blocks.iter().enumerate() {
            if !block.title.is_empty() && !block.is_empty() {
                put(RowRef::Heading(b));
            }
            match &block.items {
                Items::Tracks(t) => (0..t.len()).for_each(|i| put(RowRef::Track(b, i))),
                Items::Cards(c) => {
                    let step = sizes.columns.max(1);
                    (0..c.len()).step_by(step).for_each(|i| put(RowRef::Cards(b, i..(i + step).min(c.len()))));
                }
            }
        }
        l
    }

    /// The rows that `from .. from + height` touches.
    pub fn visible(&self, from: f32, height: f32) -> Range<usize> {
        if from >= self.height {
            return self.rows.len()..self.rows.len();
        }
        let first = self.rows.partition_point(|(y, _)| *y <= from).saturating_sub(1);
        first..self.rows.partition_point(|(y, _)| *y < from + height).max(first)
    }
}

pub fn format_size(bytes: u64) -> String {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb < 1000.0 { format!("{mb:.0} MB") } else { format!("{:.1} GB", mb / 1024.0) }
}

pub fn format_time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(prefix: &str, n: usize) -> Vec<Block> {
        let t = |i| Track { title: format!("{prefix}{i}"), ..Track::default() };
        vec![Block { title: String::new(), items: Items::Tracks((0..n).map(t).collect()) }]
    }
    fn cards(n: usize) -> Block {
        let c = |i| Card {
            kind: CardKind::Album,
            id: format!("{i}"),
            title: String::new(),
            subtitle: String::new(),
            thumb: String::new(),
        };
        Block { title: "Albums".into(), items: Items::Cards((0..n).map(c).collect()) }
    }
    fn album(id: &str) -> Place {
        Place::Page(CardKind::Album, id.into())
    }
    fn loaded(b: Vec<Block>) -> Loaded {
        Loaded { blocks: b, ..Loaded::default() }
    }

    #[test]
    fn stale_results_are_dropped() {
        let mut v = Views::default();
        v.go(Place::Search);
        let a = v.begin();
        let b = v.begin();
        assert!(v.finish(b, Ok(loaded(tracks("b", 2)))));
        assert!(!v.finish(a, Ok(loaded(tracks("a", 3)))));
        assert_eq!(v.now().blocks, tracks("b", 2));
        assert_eq!(v.now().state, State::Ready);
    }

    #[test]
    fn typing_asks_only_for_what_is_new() {
        let mut v = Views::default();
        v.go(Place::Search);
        assert!(!v.asks("  "), "nothing typed, nothing to ask");
        assert!(v.asks("tulus "));
        let t = v.begin();
        assert!(!v.asks("tulus"), "already on its way");
        v.finish(t, Ok(loaded(tracks("a", 1))));
        assert!(!v.asks(" tulus"), "already here");
        assert!(v.asks("tulus gajah"));
        let t = v.begin();
        v.finish(t, Err(Error::Http(503)));
        assert!(v.asks("tulus gajah"), "it failed, so Enter tries again");
        assert!(v.asks(""), "an emptied field empties the page");
    }

    #[test]
    fn results_reach_their_page_also_in_the_background() {
        let mut v = Views::default();
        v.go(album("x"));
        let t = v.begin();
        v.go(album("y"));
        let u = v.begin();
        assert!(!v.finish(t, Ok(loaded(tracks("x", 1)))), "not the page that shows");
        assert_eq!(v.now().state, State::Loading);
        assert!(v.finish(u, Err(Error::Http(503))));
        assert!(matches!(&v.now().state, State::Failed { retry: true, .. }));
        assert!(v.back());
        assert_eq!(v.now().blocks, tracks("x", 1));
    }

    #[test]
    fn back_returns_to_the_same_place() {
        let mut v = Views::default();
        v.go(Place::Home);
        let t = v.begin();
        v.finish(t, Ok(loaded(tracks("h", 50))));
        v.now_mut().scroll = 700.0;
        assert!(v.go(album("x")), "a new page wants loading");
        assert!(v.back());
        assert_eq!((&v.now().place, v.now().scroll), (&Place::Home, 700.0));
        assert!(!v.back() && !v.can_go_back());
        // The sidebar goes back to what was there, too.
        v.go(album("x"));
        assert!(!v.go(Place::Home));
        assert_eq!(v.now().scroll, 700.0);
        assert!(v.back());
        assert_eq!(v.now().place, album("x"));
    }

    #[test]
    fn a_place_opened_twice_in_a_row_is_one() {
        let mut v = Views::default();
        v.go(album("x"));
        v.go(album("x"));
        assert!(!v.can_go_back());
        for i in 0..100 {
            v.go(album(&i.to_string()));
        }
        assert_eq!(v.stack.len(), MAX_VIEWS);
    }

    const SIZES: Sizes = Sizes { track: 50.0, heading: 40.0, cards: 200.0, columns: 2 };

    #[test]
    fn rows_lie_below_each_other() {
        let mut b = tracks("t", 3);
        b.push(cards(5));
        let l = Layout::new(&b, 100.0, &SIZES);
        assert_eq!(
            l.rows,
            [
                (100.0, RowRef::Track(0, 0)),
                (150.0, RowRef::Track(0, 1)),
                (200.0, RowRef::Track(0, 2)),
                (250.0, RowRef::Heading(1)),
                (290.0, RowRef::Cards(1, 0..2)),
                (490.0, RowRef::Cards(1, 2..4)),
                (690.0, RowRef::Cards(1, 4..5)),
            ]
        );
        assert_eq!(l.height, 890.0);
        assert_eq!(l.visible(0.0, 120.0), 0..1);
        assert_eq!(l.visible(151.0, 50.0), 1..3);
        assert_eq!(l.visible(9999.0, 100.0), 7..7);
        assert_eq!(Layout::new(&[], 100.0, &SIZES).visible(0.0, 100.0), 0..0);
    }

    #[test]
    fn pages_come_from_the_side_they_lie_on() {
        let page = album("x");
        for (from, to, back, side) in [
            (&Place::Home, &Place::Library, false, (0.0, 1.0)),
            (&Place::Settings, &Place::Queue, true, (0.0, -1.0)),
            (&Place::Home, &page, false, (1.0, 0.0)),
            (&page, &Place::Home, true, (-1.0, 0.0)),
            (&page, &album("y"), false, (1.0, 0.0)),
            (&page, &album("y"), true, (-1.0, 0.0)),
            (&Place::Queue, &Place::NowPlaying, false, (1.0, 0.0)),
            (&Place::Home, &Place::Home, false, (0.0, 0.0)),
        ] {
            assert_eq!(Place::side(from, to, back), side, "{from:?} to {to:?}");
        }
    }

    #[test]
    fn a_mixed_shelf_becomes_two_blocks() {
        let t = Track::default();
        let Items::Cards(c) = cards(1).items else { panic!() };
        let s = Shelf {
            title: "Mix".into(),
            items: vec![Item::Track(t.clone()), Item::Card(c[0].clone()), Item::Track(t)],
        };
        let b = blocks(vec![s]);
        assert_eq!((b.len(), &*b[0].title, &*b[1].title), (2, "Mix", ""));
        assert_eq!((b[0].tracks().len(), b[1].tracks().len()), (2, 0));
    }

    fn entry(id: &str, pinned: bool) -> Entry {
        let track = Track { video_id: id.into(), ..Track::default() };
        let container = crate::formats::Container::WebM;
        Entry { track, size: 1, pinned, last_played: 0, container, duration_ms: 0 }
    }

    #[test]
    fn library_sections_fit_who_is_signed_in() {
        let entries = [entry("new", false), entry("kept", true), entry("old", false)];
        let coming = [entry("coming", true).track, entry("kept", true).track];
        let show = |b: &[Block]| -> Vec<(String, Vec<String>)> {
            let ids = |b: &Block| match &b.items {
                Items::Tracks(t) => t.iter().map(|t| t.video_id.clone()).collect(),
                Items::Cards(c) => c.iter().map(|c| c.id.clone()).collect(),
            };
            b.iter().map(|b| (b.title.clone(), ids(b))).collect()
        };
        let row = |title: &str, ids: &[&str]| (title.to_string(), ids.iter().map(|s| s.to_string()).collect());
        let out = library_sections(false, &entries, &coming);
        let ours = [row("Downloads", &["coming", "kept"]), row("Recently played", &["new", "old"])];
        assert_eq!(show(&out), ours);
        let mut all = ours.to_vec();
        all.splice(1..1, [row("Playlists", &["LM"]), row("Albums", &[]), row("Artists", &[])]);
        assert_eq!(show(&library_sections(true, &entries, &coming)), all);
    }

    #[test]
    fn a_block_without_items_takes_no_room() {
        let l = Layout::new(&library_sections(false, &[], &[]), 0.0, &SIZES);
        assert_eq!((l.rows.len(), l.height), (0, 0.0));
    }

    #[test]
    fn another_account_makes_every_page_old() {
        let mut v = Views::default();
        v.go(Place::Home);
        let t = v.begin();
        v.finish(t, Ok(loaded(tracks("h", 2))));
        v.go(Place::Settings);
        v.forget();
        assert_eq!(v.now().place, Place::Settings);
        assert!(!v.can_go_back(), "pages of the other account are gone");
        assert!(!v.finish(t, Ok(loaded(tracks("h", 2)))));
        assert!(v.go(Place::Home));
    }

    #[test]
    fn sizes() {
        assert_eq!([0, 300 << 20, 1000 << 20, 5 << 30].map(format_size), ["0 MB", "300 MB", "1.0 GB", "5.0 GB"]);
    }

    #[test]
    fn times() {
        assert_eq!([0.0, 208.4, 3725.0, f64::NAN, -1.0].map(format_time), ["0:00", "3:28", "1:02:05", "0:00", "0:00"]);
    }
}
