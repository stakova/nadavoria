//! What the window shows, without the window: pages, the way back, and where each row lies.

use std::{collections::HashSet, ops::Range, path::Path, time::Instant};

use crate::{
    Have, Offer,
    cache::Entry,
    error::Error,
    model::{Card, CardKind, Filter, Item, Shelf, Track},
    pack, shop,
};

/// How high rows are, in the window's logical pixels, and how many cards one holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sizes {
    pub track: f32,
    pub heading: f32,
    pub cards: f32,
    /// Its title and one line of covers.
    pub strip: f32,
    pub columns: usize,
}

impl Sizes {
    pub fn of(&self, r: &RowRef) -> f32 {
        match r {
            RowRef::Heading(_) => self.heading,
            RowRef::Track(..) => self.track,
            RowRef::Cards(..) => self.cards,
            RowRef::Strip(_) => self.strip,
        }
    }
}
const MAX_PLAYED: usize = 100;
/// Rows of a list on home; the others are a click away.
const SHORT: usize = 5;
/// Pages to go back through.
const MAX_VIEWS: usize = 30;

#[derive(Clone, PartialEq, Debug)]
pub enum Place {
    Home,
    Search,
    Library,
    History,
    /// The months, each with its recap.
    Recaps,
    Queue,
    NowPlaying,
    Settings,
    Page(CardKind, String),
    /// All of a shelf of home.
    Section(Box<Shelf>),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Items {
    Tracks(Vec<Track>),
    Cards(Vec<Card>),
    Strip(Strip),
}

/// Covers in one line that slides sideways.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Strip {
    pub items: Vec<Item>,
    pub who: String,
    pub face: String,
    /// The one at the left edge.
    pub first: usize,
    /// All covers show, line below line.
    pub open: bool,
}

impl Strip {
    /// The tracks in it, and which of them the item at `index` is.
    pub fn tracks(&self, index: usize) -> Option<(Vec<Track>, usize)> {
        let track = |i: &Item| if let Item::Track(t) = i { Some(t.clone()) } else { None };
        track(self.items.get(index)?)?;
        Some((self.items.iter().filter_map(track).collect(), self.items[..index].iter().filter_map(track).count()))
    }

    pub fn tracks_in(&self) -> impl Iterator<Item = &Track> {
        self.items.iter().filter_map(|i| if let Item::Track(t) = i { Some(t) } else { None })
    }

    /// Slides as far as there are covers to fill the line.
    pub fn slide(&mut self, to: usize, columns: usize) {
        self.first = to.min(self.items.len().saturating_sub(columns));
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    /// Drawn above the items unless empty.
    pub title: String,
    pub items: Items,
    /// The shelf that only a part of shows here.
    pub more: Option<Shelf>,
}

impl Place {
    /// Shows what changes on this computer, so it is read anew every time.
    pub fn is_ours(&self) -> bool {
        matches!(self, Place::Queue | Place::Library | Place::NowPlaying | Place::Settings | Place::Recaps)
    }

    /// Where it stands in the sidebar.
    fn rank(&self) -> Option<u8> {
        match self {
            Place::Home => Some(0),
            Place::Search => Some(1),
            Place::Queue => Some(2),
            Place::Library => Some(3),
            Place::Recaps => Some(4),
            Place::Settings => Some(5),
            Place::NowPlaying | Place::History | Place::Page(..) | Place::Section(_) => None,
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
            Items::Strip(s) => s.items.is_empty(),
        }
    }

    pub fn tracks(&self) -> &[Track] {
        match &self.items {
            Items::Tracks(t) => t,
            Items::Cards(_) | Items::Strip(_) => &[],
        }
    }
}

/// Puts songs in place of their videos, and none beside itself; `true` when something changed.
pub fn put_songs(blocks: &mut [Block], song: &dyn Fn(&Track) -> Option<Track>) -> bool {
    /// What comes for each, `None` for one that goes.
    fn plan(all: &[&Track], song: &dyn Fn(&Track) -> Option<Track>) -> Option<Vec<Option<Track>>> {
        let songs: Vec<Option<Track>> = all.iter().map(|t| song(t)).collect();
        if songs.iter().all(Option::is_none) {
            return None;
        }
        let mut there: HashSet<String> =
            all.iter().zip(&songs).filter(|(_, s)| s.is_none()).map(|(t, _)| t.video_id.clone()).collect();
        let each = all.iter().zip(songs).map(|(t, s)| match s {
            None => Some((*t).clone()),
            Some(s) => there.insert(s.video_id.clone()).then_some(s),
        });
        Some(each.collect())
    }
    let mut changed = false;
    for b in blocks {
        match &mut b.items {
            Items::Tracks(all) => {
                if let Some(new) = plan(&all.iter().collect::<Vec<_>>(), song) {
                    *all = new.into_iter().flatten().collect();
                    changed = true;
                }
            }
            Items::Strip(s) => {
                if let Some(new) = plan(&s.tracks_in().collect::<Vec<_>>(), song) {
                    let mut new = new.into_iter();
                    let put = |i: Item| match i {
                        Item::Track(_) => new.next().flatten().map(Item::Track),
                        card => Some(card),
                    };
                    s.items = std::mem::take(&mut s.items).into_iter().filter_map(put).collect();
                    s.first = s.first.min(s.items.len().saturating_sub(1));
                    changed = true;
                }
            }
            Items::Cards(_) => {}
        }
    }
    changed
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
            out.push(Block { title: std::mem::take(&mut title), items: Items::Tracks(tracks), more: None });
        }
        if !cards.is_empty() {
            out.push(Block { title, items: Items::Cards(cards), more: None });
        }
    }
    out
}

/// Home: what is the user's own comes first, and covers lie in strips. No `playlists` when signed out.
pub fn home(shelves: Vec<Shelf>, playlists: Option<Vec<Card>>) -> Vec<Block> {
    let (mut out, rest): (Vec<Shelf>, Vec<Shelf>) = shelves.into_iter().partition(|s| s.title == "Listen again");
    if let Some(p) = playlists {
        let items = std::iter::once(liked()).chain(p).map(Item::Card).collect();
        out.push(Shelf { title: "Your playlists".into(), items, covers: true, ..Shelf::default() });
    }
    out.extend(rest);
    parts(out)
}

/// The same of Spotify.
pub fn spotify_home(mut shelves: Vec<Shelf>, playlists: Vec<Card>) -> Vec<Block> {
    if !playlists.is_empty() {
        let items = playlists.into_iter().map(Item::Card).collect();
        shelves.insert(0, Shelf { title: SPOTIFY_LISTS.into(), items, covers: true, ..Shelf::default() });
    }
    parts(shelves)
}

const SPOTIFY_LISTS: &str = "Your Spotify playlists";

/// Two homes in one: what is the user's own of both, and then the others in turn, so that neither is
/// buried under the other.
pub fn both(a: Vec<Block>, b: Vec<Block>) -> Vec<Block> {
    let own = |b: &Block| ["Listen again", "Your playlists", SPOTIFY_LISTS].contains(&&*b.title);
    let (mut out, a): (Vec<Block>, Vec<Block>) = a.into_iter().partition(own);
    let (theirs, b): (Vec<Block>, Vec<Block>) = b.into_iter().partition(own);
    out.extend(theirs);
    let (mut a, mut b) = (a.into_iter().peekable(), b.into_iter().peekable());
    while a.peek().is_some() || b.peek().is_some() {
        for from in [&mut a, &mut b] {
            out.extend(from.next());
            // One without a title belongs to the one before it.
            while let Some(more) = from.next_if(|b| b.title.is_empty()) {
                out.push(more);
            }
        }
    }
    out
}

fn parts(shelves: Vec<Shelf>) -> Vec<Block> {
    let part = |s: Shelf| {
        let mut b = covers(s.clone(), false);
        let cut = s.covers || s.more.is_some() || b.first().is_some_and(|b| b.tracks().len() > SHORT);
        if let Some(b) = b.first_mut().filter(|_| cut) {
            b.more = Some(s);
        }
        b
    };
    shelves.into_iter().flat_map(part).collect()
}

fn covers(s: Shelf, open: bool) -> Vec<Block> {
    if !s.covers {
        return blocks(vec![s]);
    }
    let strip = Strip { items: s.items, who: s.who, face: s.face, first: 0, open };
    vec![Block { title: s.title, items: Items::Strip(strip), more: None }]
}

/// All of a shelf: what its own page says, or what home had when that is nothing.
pub fn section(shelf: Shelf, page: Vec<Shelf>) -> Vec<Block> {
    let title = shelf.title.clone();
    let mut b: Vec<Block> = page.into_iter().flat_map(|s| covers(s, true)).collect();
    if b.is_empty() {
        b = covers(shelf, true);
    }
    // The page has this title already.
    b.iter_mut().filter(|b| b.title == title).for_each(|b| b.title.clear());
    b
}

fn liked() -> Card {
    Card {
        kind: CardKind::Playlist,
        id: "LM".into(),
        title: "Liked songs".into(),
        subtitle: String::new(),
        thumb: String::new(),
    }
}

/// Sections of the library that YouTube and Spotify fill.
pub const THEIRS: [&str; 3] = ["Playlists", "Albums", "Artists"];
pub const SPOTIFYS: [&str; 3] = ["Spotify playlists", "Spotify albums", "Spotify artists"];

/// The library as far as this computer knows it; `Ui::load_library` asks YouTube and Spotify for the rest,
/// if they are to show.
pub fn library_sections(youtube: bool, spotify: bool, entries: &[Entry], coming: &[Track]) -> Vec<Block> {
    let kept = entries.iter().filter(|e| e.pinned && !coming.iter().any(|c| c.video_id == e.track.video_id));
    let downloads = coming.iter().cloned().chain(kept.map(|e| e.track.clone())).collect();
    let played = entries.iter().filter(|e| !e.pinned).take(MAX_PLAYED).map(|e| e.track.clone()).collect();
    let block = |title: &str, items| Block { title: title.into(), items, more: None };
    let mut out = vec![block("Downloads", Items::Tracks(downloads))];
    let mut empty = |titles: [&str; 3]| out.extend(titles.map(|t| block(t, Items::Cards(vec![]))));
    if youtube {
        empty(THEIRS);
    }
    if spotify {
        empty(SPOTIFYS);
    }
    if youtube {
        out[1].items = Items::Cards(vec![liked()]);
    }
    out.push(block("Recently played", Items::Tracks(played)));
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Join {
    Nowhere,
    YouTube,
    Spotify,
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
        /// Where somebody has to sign in for it.
        join: Join,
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
    /// A playlist that the account may change.
    pub own: bool,
}

pub struct View {
    pub place: Place,
    pub state: State,
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
    pub blocks: Vec<Block>,
    pub more: Option<String>,
    pub own: bool,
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
            own: false,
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
                (v.blocks, v.more, v.own) = (l.blocks, l.more, l.own);
                (v.state, v.loaded_at) = (State::Ready, Some(Instant::now()));
            }
            Err(e) => {
                v.blocks.clear();
                let join = match e {
                    Error::SignedOut | Error::SessionRejected => Join::YouTube,
                    Error::NoSpotify => Join::Spotify,
                    _ => Join::Nowhere,
                };
                v.state = State::Failed { why: e.to_string(), retry: e.retryable(), join };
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
    /// With its title.
    Strip(usize),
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
        let step = sizes.columns.max(1);
        let lines = |n: usize| (0..n).step_by(step).map(move |i| i..(i + step).min(n));
        let mut put = |r: RowRef| {
            let h = sizes.of(&r);
            l.rows.push((l.height, r));
            l.height += h;
        };
        for (b, block) in blocks.iter().enumerate() {
            let strip = matches!(&block.items, Items::Strip(s) if !s.open);
            if !block.title.is_empty() && !block.is_empty() && !strip {
                put(RowRef::Heading(b));
            }
            match &block.items {
                Items::Tracks(t) if block.more.is_some() => {
                    (0..t.len().min(SHORT)).for_each(|i| put(RowRef::Track(b, i)));
                }
                Items::Tracks(t) => (0..t.len()).for_each(|i| put(RowRef::Track(b, i))),
                Items::Cards(c) => lines(c.len()).for_each(|r| put(RowRef::Cards(b, r))),
                Items::Strip(s) if s.items.is_empty() => {}
                Items::Strip(s) if s.open => lines(s.items.len()).for_each(|r| put(RowRef::Cards(b, r))),
                Items::Strip(_) => put(RowRef::Strip(b)),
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

/// The themes that can be had, then those that are installed and no longer among them. Reads files.
pub fn offers(themes: &Path, shop: &[shop::Offer]) -> Vec<Offer> {
    let cost = |heavy: bool, size: u64| {
        let (kind, note) = if heavy { ("Heavy", " · up to 9 % of a processor core") } else { ("Light", "") };
        format!("{kind} · {} KB{note}", size.div_ceil(1024)).into()
    };
    let row = |o: &shop::Offer| Offer {
        id: o.id.as_str().into(),
        name: o.name.as_str().into(),
        about: o.about.as_str().into(),
        cost: cost(o.heavy, o.size),
        picture: o.picture.as_str().into(),
        have: match pack::is_installed(themes, &o.id) {
            true if shop::stale(themes, o) => Have::Old,
            true => Have::Yes,
            false => Have::No,
        },
        progress: 0.0,
    };
    let gone = pack::covers(themes).into_iter().filter(|c| shop.iter().all(|o| o.id != c.id)).map(|c| Offer {
        cost: cost(c.heavy, pack::size(themes, &c.id)),
        id: c.id.into(),
        name: c.name.into(),
        have: Have::Yes,
        ..Offer::default()
    });
    shop.iter().map(row).chain(gone).collect()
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

    #[test]
    fn the_list_of_themes_says_what_can_be_done() {
        let d = tempfile::tempdir().unwrap();
        let file = |id: &str| std::fs::read(format!("TESTDATA/themes/{id}.theme")).unwrap();
        for id in ["papercut", "wayang", "train"] {
            pack::install(d.path(), id, &file(id)).unwrap();
        }
        let shop = [("blueprint", true), ("papercut", true), ("wayang", false)].map(|(id, heavy)| {
            let mut o = shop::tests::offer("", &file(id));
            (o.id, o.heavy) = (id.into(), heavy);
            o
        });
        std::fs::write(d.path().join("installed/wayang.theme"), "older").unwrap();
        let all = offers(d.path(), &shop);
        let told: Vec<_> = all.iter().map(|o| (&*o.id, o.have, &*o.cost)).collect();
        assert_eq!(
            told,
            [
                ("blueprint", Have::No, "Heavy · 80 KB · up to 9 % of a processor core"),
                ("papercut", Have::Yes, "Heavy · 44 KB · up to 9 % of a processor core"),
                ("wayang", Have::Old, "Light · 24 KB"),
                ("train", Have::Yes, "Light · 5 KB"),
            ]
        );
        assert_eq!(all[3].name, "Last Train");
        assert_eq!(offers(d.path(), &[]).len(), 2, "without a network the installed ones");
    }

    fn tracks(prefix: &str, n: usize) -> Vec<Block> {
        let t = |i| Track { title: format!("{prefix}{i}"), ..Track::default() };
        vec![Block { title: String::new(), items: Items::Tracks((0..n).map(t).collect()), more: None }]
    }
    fn cards(n: usize) -> Block {
        let c = |i| Card {
            kind: CardKind::Album,
            id: format!("{i}"),
            title: String::new(),
            subtitle: String::new(),
            thumb: String::new(),
        };
        Block { title: "Albums".into(), items: Items::Cards((0..n).map(c).collect()), more: None }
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

    const SIZES: Sizes = Sizes { track: 50.0, heading: 40.0, cards: 200.0, strip: 240.0, columns: 2 };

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
    fn songs_take_the_place_of_their_videos() {
        let t = |id: &str| Track { video_id: id.into(), ..Track::default() };
        // `v1` and `v2` are videos of `s1`, `v3` of `s3`.
        let song = |v: &Track| match &*v.video_id {
            "v1" | "v2" => Some(t("s1")),
            "v3" => Some(t("s3")),
            _ => None,
        };
        let list = |ids: &str| ids.split(' ').map(t).collect::<Vec<_>>();
        let b = |items| Block { title: String::new(), items, more: None };
        let strip =
            |ids| Strip { items: list(ids).into_iter().map(Item::Track).collect(), first: 3, ..Strip::default() };
        let mut all = [b(Items::Tracks(list("a v1 v2 v3"))), b(Items::Strip(strip("v1 a v3 s1"))), cards(1)];
        assert!(put_songs(&mut all, &song));
        assert_eq!(all[0].tracks(), list("a s1 s3"));
        let Items::Strip(s) = &all[1].items else { panic!() };
        assert_eq!((s.tracks_in().cloned().collect::<Vec<_>>(), s.first), (list("a s3 s1"), 2));
        assert!(!put_songs(&mut all, &song), "once is enough");
    }

    #[test]
    fn a_mixed_shelf_becomes_two_blocks() {
        let t = Track::default();
        let Items::Cards(c) = cards(1).items else { panic!() };
        let s = Shelf {
            title: "Mix".into(),
            items: vec![Item::Track(t.clone()), Item::Card(c[0].clone()), Item::Track(t)],
            ..Shelf::default()
        };
        let b = blocks(vec![s]);
        assert_eq!((b.len(), &*b[0].title, &*b[1].title), (2, "Mix", ""));
        assert_eq!((b[0].tracks().len(), b[1].tracks().len()), (2, 0));
    }

    #[test]
    fn home_begins_with_what_is_the_users_own() {
        let t = |id: &str| Track { video_id: id.into(), ..Track::default() };
        let Items::Cards(c) = cards(1).items else { panic!() };
        let mixed = vec![Item::Track(t("a")), Item::Card(c[0].clone()), Item::Track(t("b"))];
        let shelf = |title: &str, items, covers| Shelf { title: title.into(), items, covers, ..Shelf::default() };
        let shelves = || {
            vec![
                shelf("Quick picks", vec![Item::Track(t("q"))], false),
                shelf("Listen again", mixed.clone(), true),
                shelf("Mixes", vec![Item::Card(c[0].clone())], true),
            ]
        };
        let titles = |b: &[Block]| b.iter().map(|b| b.title.clone()).collect::<Vec<_>>();
        let b = home(shelves(), Some(c.clone()));
        assert_eq!(titles(&b), ["Listen again", "Your playlists", "Quick picks", "Mixes"]);
        assert_eq!(titles(&home(shelves(), None)), ["Listen again", "Quick picks", "Mixes"]);
        let l = Layout::new(&b, 0.0, &SIZES);
        let rows: Vec<_> = l.rows.into_iter().map(|(_, r)| r).collect();
        assert_eq!(
            rows,
            [RowRef::Strip(0), RowRef::Strip(1), RowRef::Heading(2), RowRef::Track(2, 0), RowRef::Strip(3)]
        );
        let Items::Strip(mut s) = b[0].items.clone() else { panic!() };
        // The third cover is the second song.
        assert_eq!(s.tracks(2).map(|(t, i)| (t.len(), i)), Some((2, 1)));
        assert!(s.tracks(1).is_none() && s.tracks(9).is_none());
        s.slide(9, 2);
        assert_eq!(s.first, 1, "the last covers fill the line");
        s.slide(1, 5);
        assert_eq!(s.first, 0);
    }

    #[test]
    fn two_homes_take_turns_after_what_is_the_users_own() {
        let Items::Cards(c) = cards(1).items else { panic!() };
        let shelf = |title: &str| Shelf {
            title: title.into(),
            items: vec![Item::Card(c[0].clone())],
            covers: true,
            ..Shelf::default()
        };
        let y = || home(["y1", "Listen again", "y2", "y3"].map(shelf).to_vec(), Some(c.clone()));
        let s = || spotify_home(["s1", "s2"].map(shelf).to_vec(), c.clone());
        let titles = |b: Vec<Block>| b.into_iter().map(|b| b.title).collect::<Vec<_>>();
        let own = ["Listen again", "Your playlists", "Your Spotify playlists"];
        assert_eq!(titles(both(y(), s())), [&own[..], &["y1", "s1", "y2", "s2", "y3"]].concat());
        assert_eq!(titles(both(vec![], s())), ["Your Spotify playlists", "s1", "s2"]);
        // A song and an album under one title stay together.
        let mixed =
            Shelf { items: vec![Item::Track(Track::default()), Item::Card(c[0].clone())], covers: false, ..shelf("m") };
        assert_eq!(titles(both(home(vec![mixed], None), spotify_home(vec![shelf("s")], vec![]))), ["m", "", "s"]);
    }

    #[test]
    fn a_part_of_a_shelf_leads_to_all_of_it() {
        let t = |i: usize| Item::Track(Track { video_id: format!("{i}"), ..Track::default() });
        let shelf =
            |n, covers| Shelf { title: "Picks".into(), items: (0..n).map(t).collect(), covers, ..Shelf::default() };
        let b = home(vec![shelf(20, false)], None);
        assert_eq!((Layout::new(&b, 0.0, &SIZES).rows.len(), b[0].tracks().len()), (1 + SHORT, 20), "all of it plays");
        assert!(home(vec![shelf(SHORT, false)], None)[0].more.is_none(), "nothing is left out");
        let all = section(b[0].more.clone().unwrap(), vec![]);
        assert_eq!((&*all[0].title, Layout::new(&all, 0.0, &SIZES).rows.len()), ("", 20));
        // Three covers in lines of two, and YouTube's own page before what home had.
        let page = section(shelf(1, true), vec![shelf(3, true)]);
        let rows: Vec<_> = Layout::new(&page, 0.0, &SIZES).rows.into_iter().map(|(_, r)| r).collect();
        assert_eq!(rows, [RowRef::Cards(0, 0..2), RowRef::Cards(0, 2..3)]);
    }

    fn entry(id: &str, pinned: bool) -> Entry {
        let track = Track { video_id: id.into(), ..Track::default() };
        let container = crate::formats::Container::WebM;
        Entry { track, size: 1, pinned, last_played: 0, container, duration_ms: 0, loudness: None }
    }

    #[test]
    fn library_sections_fit_who_is_signed_in() {
        let entries = [entry("new", false), entry("kept", true), entry("old", false)];
        let coming = [entry("coming", true).track, entry("kept", true).track];
        let show = |b: &[Block]| -> Vec<(String, Vec<String>)> {
            let ids = |b: &Block| match &b.items {
                Items::Tracks(t) => t.iter().map(|t| t.video_id.clone()).collect(),
                Items::Cards(c) => c.iter().map(|c| c.id.clone()).collect(),
                Items::Strip(_) => vec![],
            };
            b.iter().map(|b| (b.title.clone(), ids(b))).collect()
        };
        let row = |title: &str, ids: &[&str]| (title.to_string(), ids.iter().map(|s| s.to_string()).collect());
        let out = library_sections(false, false, &entries, &coming);
        let ours = [row("Downloads", &["coming", "kept"]), row("Recently played", &["new", "old"])];
        assert_eq!(show(&out), ours);
        let mut all = ours.to_vec();
        all.splice(1..1, [row("Playlists", &["LM"]), row("Albums", &[]), row("Artists", &[])]);
        assert_eq!(show(&library_sections(true, false, &entries, &coming)), all);
        all.splice(4..4, SPOTIFYS.map(|t| row(t, &[])));
        assert_eq!(show(&library_sections(true, true, &entries, &coming)), all);
        assert_eq!(library_sections(false, true, &entries, &coming).len(), 5);
    }

    #[test]
    fn a_block_without_items_takes_no_room() {
        let l = Layout::new(&library_sections(false, false, &[], &[]), 0.0, &SIZES);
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
