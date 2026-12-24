//! The window: shows what `views` holds, and hands what the user does to player and catalog.
//! It runs on the main thread; whatever waits runs on a worker and comes back with `later`.

pub mod images;
pub mod views;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use slint::{ComponentHandle, Global, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::{
    AppWindow, Backend, CardData, Do, Nav, Now, Page, Phase, Row, RowKind, Saved,
    account::Account,
    cache::Cache,
    catalog::Catalog,
    error::{Error, Result},
    log,
    model::{CardKind, Filter, Track},
    net::Http,
    player::Player,
    queue::Repeat,
    resolver::Resolver,
    store::{Paths, Settings, write_json},
};
use images::Images;
use views::{Block, Items, Layout, Loaded, Place, RowRef, State, Views, blocks, format_time};

/// Home changes over the day.
const HOME_KEEPS: Duration = Duration::from_secs(30 * 60);
/// Answers of a long playlist's tracks, some 100 each.
const MAX_MORE: usize = 50;
/// Rows built beyond both edges, so that a quick scroll shows no gap.
const SPARE: f32 = 300.0;

pub struct App {
    pub player: Arc<Player>,
    pub catalog: Catalog,
    pub cache: Arc<Cache>,
    pub account: Arc<Account>,
    pub resolver: Arc<Resolver>,
    pub http: Arc<Http>,
    pub settings: Mutex<Settings>,
    pub paths: Paths,
}

struct Ui {
    app: Arc<App>,
    window: AppWindow,
    views: RefCell<Views>,
    layout: RefCell<Layout>,
    /// The rows in the window: a piece of `layout`.
    rows: Rc<VecModel<Row>>,
    shown: Cell<(usize, usize)>,
    height: Cell<f32>,
    columns: Cell<usize>,
    images: RefCell<Images>,
    queue_version: Cell<u64>,
    save: Timer,
    /// What the timer will save is due then.
    saved: Cell<(u64, f32)>,
}

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

/// Runs `f` on the window's thread, unless the window is gone.
fn later(f: impl FnOnce(&Rc<Ui>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        let ui = UI.with_borrow(|u| u.clone());
        if let Some(ui) = ui {
            f(&ui);
        }
    });
}

/// Runs `work` on a thread, then `done` with what it gave in the window.
fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&Rc<Ui>, T) + Send + 'static) {
    let run = move || {
        let r = work();
        later(move |ui| done(ui, r));
    };
    if let Err(e) = std::thread::Builder::new().name("work".into()).spawn(run) {
        log::line(&format!("no thread: {e}"));
    }
}

/// The player's `changed`: many changes at once become one refresh.
pub fn player_changed() {
    static WAITING: AtomicBool = AtomicBool::new(false);
    if !WAITING.swap(true, Relaxed) {
        let sent = slint::invoke_from_event_loop(|| {
            WAITING.store(false, Relaxed);
            let ui = UI.with_borrow(|u| u.clone());
            if let Some(ui) = ui {
                ui.show_player();
            }
        });
        if sent.is_err() {
            WAITING.store(false, Relaxed);
        }
    }
}

/// Shows the window until the user quits.
pub fn run(app: Arc<App>) -> Result<()> {
    let broken = |e: slint::PlatformError| Error::Refused(format!("The window did not open: {e}"));
    let window = AppWindow::new().map_err(broken)?;
    let images = Images::new(app.http.clone(), |key, pixels| {
        later(move |ui| {
            ui.images.borrow_mut().arrived(key, pixels);
            let b = Backend::get(&ui.window);
            b.set_version(b.get_version().wrapping_add(1));
        })
    });
    let rows = Rc::new(VecModel::default());
    Page::get(&window).set_rows(ModelRc::from(rows.clone()));
    let first = app.player.saved();
    let ui = Rc::new(Ui {
        app,
        window,
        views: RefCell::default(),
        layout: RefCell::default(),
        rows,
        shown: Cell::new((0, 0)),
        height: Cell::new(0.0),
        columns: Cell::new(4),
        images: RefCell::new(images),
        queue_version: Cell::new(u64::MAX),
        save: Timer::default(),
        saved: Cell::new((0, first.volume)),
    });
    UI.set(Some(ui.clone()));
    ui.connect();
    ui.go(Place::Home);
    ui.show_player();
    let r = ui.window.run().map_err(broken);
    UI.set(None);
    if let Err(e) = write_json(&ui.app.paths.state(), &ui.app.player.saved()) {
        log::line(&format!("state not saved: {e}"));
    }
    r
}

impl Ui {
    fn connect(self: &Rc<Self>) {
        let b = Backend::get(&self.window);
        // The window's callbacks end with the window, which `Ui` owns: hold it weakly.
        macro_rules! on {
            ($set:ident, |$ui:ident $(, $arg:ident)*| $body:expr) => {
                let me = Rc::downgrade(self);
                b.$set(move |$($arg),*| {
                    if let Some($ui) = me.upgrade() {
                        $body;
                    }
                });
            };
        }
        on!(on_go, |ui, to| ui.go(match to {
            Nav::Search => Place::Search,
            Nav::Library => Place::Library,
            Nav::Queue => Place::Queue,
            Nav::NowPlaying => Place::NowPlaying,
            Nav::Settings => Place::Settings,
            Nav::Home | Nav::Page => Place::Home,
        }));
        on!(on_back, |ui| ui.back());
        on!(on_search, |ui, q| ui.search(q.trim()));
        on!(on_filter, |ui, i| {
            let filter = Filter::ALL[(i as usize).min(Filter::ALL.len() - 1)];
            ui.views.borrow_mut().now_mut().filter = filter;
            Page::get(&ui.window).set_filter(i);
            let q = Page::get(&ui.window).get_query();
            ui.search(q.trim());
        });
        on!(on_retry, |ui| ui.load());
        on!(on_scrolled, |ui, y, height| {
            ui.height.set(height);
            ui.views.borrow_mut().now_mut().scroll = -y;
            ui.show_rows(false);
        });
        on!(on_resized, |ui, width| {
            let columns = (((width + 16.0) / 176.0) as usize).max(1);
            if ui.columns.replace(columns) != columns {
                ui.lay_out();
            }
        });
        on!(on_act, |ui, what, block, index| ui.act(what, block as usize, index as usize));
        on!(on_open, |ui, block, index| {
            let card = match ui.views.borrow().now().blocks.get(block as usize).map(|b| &b.items) {
                Some(Items::Cards(c)) => c.get(index as usize).cloned(),
                _ => None,
            };
            if let Some(c) = card {
                ui.go(Place::Page(c.kind, c.id));
            }
        });
        on!(on_play_all, |ui, shuffled| ui.play_all(shuffled));
        on!(on_open_artist, |ui| {
            if let Some(id) = ui.app.player.snapshot().track.and_then(|t| t.artist_id) {
                ui.go(Place::Page(CardKind::Artist, id));
            }
        });
        on!(on_toggle, |ui| ui.app.player.toggle());
        on!(on_next, |ui| ui.app.player.next());
        on!(on_previous, |ui| ui.app.player.previous());
        on!(on_seek, |ui, s| ui.app.player.seek(s as f64));
        on!(on_volume, |ui, v| ui.app.player.set_volume(v));
        on!(on_shuffle, |ui| ui.app.player.set_shuffle(!ui.app.player.snapshot().shuffle));
        on!(on_repeat, |ui| ui.app.player.set_repeat(match ui.app.player.snapshot().repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }));
        on!(on_dismiss, |ui| ui.app.player.dismiss());
        b.on_time(|s| format_time(s as f64).into());
        let me = Rc::downgrade(self);
        b.on_cover(move |url, side, _| {
            let Some(ui) = me.upgrade() else { return slint::Image::default() };
            let px = (side * ui.window.window().scale_factor()).round().clamp(1.0, 1000.0) as u32;
            ui.images.borrow_mut().get(&url, px)
        });
    }

    fn go(self: &Rc<Self>, place: Place) {
        let new = self.views.borrow_mut().go(place.clone());
        let old = self.views.borrow().now().loaded_at.is_none_or(|t| t.elapsed() > HOME_KEEPS);
        let failed = matches!(self.views.borrow().now().state, State::Failed { .. });
        if new || failed || (place == Place::Home && old) || place == Place::Queue {
            self.load();
        } else {
            self.show_page();
        }
        if place == Place::Search {
            self.window.invoke_focus_search();
        }
    }

    fn back(self: &Rc<Self>) {
        if self.views.borrow_mut().back() {
            // The queue may have changed since.
            if self.views.borrow().now().place == Place::Queue { self.load() } else { self.show_page() }
        }
    }

    fn search(self: &Rc<Self>, query: &str) {
        self.views.borrow_mut().now_mut().query = query.into();
        self.load();
    }

    /// Asks for what the page that shows needs.
    fn load(self: &Rc<Self>) {
        let (place, query, filter) = {
            let v = self.views.borrow();
            (v.now().place.clone(), v.now().query.clone(), v.now().filter)
        };
        let app = self.app.clone();
        let ask: Box<dyn FnOnce() -> Result<Loaded> + Send> = match place {
            Place::Home => Box::new(move || Ok(Loaded { blocks: blocks(app.catalog.home()?), ..Loaded::default() })),
            Place::Search if query.is_empty() => {
                self.views.borrow_mut().now_mut().state = State::Blank;
                return self.show_page();
            }
            Place::Search => Box::new(move || {
                let items = app.catalog.search(&query, filter)?;
                let shelf = crate::model::Shelf { title: String::new(), items };
                Ok(Loaded { blocks: blocks(vec![shelf]), ..Loaded::default() })
            }),
            Place::Page(kind, id) => Box::new(move || {
                let p = app.catalog.open(kind, &id)?;
                let mut all = vec![];
                if !p.tracks.is_empty() {
                    all.push(Block { title: String::new(), items: Items::Tracks(p.tracks) });
                }
                all.extend(blocks(p.shelves));
                Ok(Loaded { title: p.title, subtitle: p.subtitle, thumb: p.thumb, blocks: all, more: p.more })
            }),
            Place::Queue => {
                let tracks = self.app.player.queue();
                let blocks = if tracks.is_empty() {
                    vec![]
                } else {
                    vec![Block { title: String::new(), items: Items::Tracks(tracks) }]
                };
                let mut v = self.views.borrow_mut();
                let scroll = v.now().scroll;
                let ticket = v.begin();
                v.finish(ticket, Ok(Loaded { blocks, ..Loaded::default() }));
                v.now_mut().scroll = scroll;
                drop(v);
                return self.show_page();
            }
            Place::Library | Place::NowPlaying | Place::Settings => return self.show_page(),
        };
        let ticket = self.views.borrow_mut().begin();
        self.show_page();
        spawn(ask, move |ui, r| {
            if let Err(e) = &r {
                log::line(&format!("page not loaded: {e}"));
            }
            if ui.views.borrow_mut().finish(ticket, r) {
                ui.show_page();
            }
            ui.load_more(ticket, MAX_MORE);
        });
    }

    /// Brings the rest of a long playlist, answer by answer.
    fn load_more(self: &Rc<Self>, ticket: u64, left: usize) {
        let token = self.views.borrow_mut().holder(ticket).and_then(|v| v.more.take());
        let (Some(token), true) = (token, left > 0) else { return };
        let app = self.app.clone();
        spawn(
            move || app.catalog.more(&token),
            move |ui, r| {
                let Ok((tracks, more)) = r else { return };
                let mut views = ui.views.borrow_mut();
                let Some(v) = views.holder(ticket) else { return };
                if let Some(Block { items: Items::Tracks(t), .. }) = v.blocks.first_mut() {
                    t.extend(tracks.iter().cloned());
                }
                v.more = more;
                // Whoever pressed Play all meant these, too.
                if v.queued.is_some_and(|q| q == ui.app.player.snapshot().queue_version) && !tracks.is_empty() {
                    ui.app.player.with_queue(|q| q.append(tracks));
                    v.queued = Some(ui.app.player.snapshot().queue_version);
                }
                drop(views);
                ui.lay_out();
                ui.load_more(ticket, left - 1);
            },
        );
    }

    fn show_page(&self) {
        let p = Page::get(&self.window);
        let views = self.views.borrow();
        let v = views.now();
        p.set_nav(match v.place {
            Place::Home => Nav::Home,
            Place::Search => Nav::Search,
            Place::Library => Nav::Library,
            Place::Queue => Nav::Queue,
            Place::NowPlaying => Nav::NowPlaying,
            Place::Settings => Nav::Settings,
            Place::Page(..) => Nav::Page,
        });
        p.set_title(v.title.as_str().into());
        p.set_subtitle(v.subtitle.as_str().into());
        p.set_thumb(v.thumb.as_str().into());
        p.set_can_go_back(views.can_go_back());
        if v.place == Place::Search {
            p.set_query(v.query.as_str().into());
            p.set_filter(Filter::ALL.iter().position(|f| *f == v.filter).unwrap_or(0) as i32);
        }
        p.set_has_tracks(v.blocks.iter().any(|b| !b.tracks().is_empty()));
        p.set_nothing(match (&v.place, v.blocks.is_empty()) {
            (_, false) => SharedString::new(),
            (Place::Search, _) => format!("No results for “{}”.", v.query).into(),
            (Place::Queue, _) => "The queue is empty. Play something, or add tracks from their menu.".into(),
            _ => "There is nothing here.".into(),
        });
        let (phase, why, retry) = match &v.state {
            State::Blank => (Phase::Blank, "", false),
            State::Loading => (Phase::Loading, "", false),
            State::Ready => (Phase::Ready, "", false),
            State::Failed { why, retry } => (Phase::Failed, why.as_str(), *retry),
        };
        p.set_problem(why.into());
        p.set_can_retry(retry);
        p.set_phase(phase);
        drop(views);
        self.lay_out();
    }

    /// Finds anew where the rows of the page lie.
    fn lay_out(&self) {
        let (layout, scroll) = {
            let views = self.views.borrow();
            let Some(v) = views.get() else { return };
            let header = matches!(v.place, Place::Page(..));
            (Layout::new(&v.blocks, header, self.columns.get()), v.scroll)
        };
        let p = Page::get(&self.window);
        p.set_height(layout.height);
        *self.layout.borrow_mut() = layout;
        p.set_scroll(-scroll);
        self.show_rows(true);
    }

    /// Gives the window the rows in sight; `all` when also those it has may have changed.
    fn show_rows(&self, all: bool) {
        let layout = self.layout.borrow();
        let views = self.views.borrow();
        let v = views.now();
        let want = layout.visible((v.scroll - SPARE).max(0.0), self.height.get() + 2.0 * SPARE);
        let (from, to) = self.shown.get();
        if !all && want.start == from && want.end == to {
            return;
        }
        let row = |i: usize| self.row(v, layout.rows[i].0, &layout.rows[i].1);
        if all || want.start >= to || want.end <= from {
            self.rows.set_vec(want.clone().map(row).collect::<Vec<_>>());
        } else {
            // Only what came into sight is built; the others stay as they are.
            use slint::Model;
            (from..want.start).for_each(|_| drop(self.rows.remove(0)));
            (want.start..from).rev().for_each(|i| self.rows.insert(0, row(i)));
            (want.end..to).for_each(|_| drop(self.rows.remove(self.rows.row_count() - 1)));
            (to..want.end).for_each(|i| self.rows.push(row(i)));
        }
        self.shown.set((want.start, want.end));
    }

    fn row(&self, v: &views::View, y: f32, r: &RowRef) -> Row {
        match r {
            RowRef::Header => Row { kind: RowKind::Header, y, ..Row::default() },
            RowRef::Heading(b) => {
                Row { kind: RowKind::Heading, y, title: v.blocks[*b].title.as_str().into(), ..Row::default() }
            }
            RowRef::Track(b, i) => {
                let t = &v.blocks[*b].tracks()[*i];
                let time = if t.duration_s > 0 { format_time(t.duration_s as f64) } else { String::new() };
                Row {
                    kind: RowKind::Track,
                    y,
                    block: *b as i32,
                    index: *i as i32,
                    id: t.video_id.as_str().into(),
                    title: t.title.as_str().into(),
                    artist: t.artist.as_str().into(),
                    album: if t.album.is_empty() { t.plays.as_str() } else { t.album.as_str() }.into(),
                    time: time.into(),
                    thumb: t.thumb.as_str().into(),
                    explicit: t.explicit,
                    saved: if self.app.cache.is_pinned(&t.video_id) { Saved::Yes } else { Saved::No },
                    has_artist: t.artist_id.is_some(),
                    has_album: t.album_id.is_some(),
                    ..Row::default()
                }
            }
            RowRef::Cards(b, range) => {
                let Items::Cards(c) = &v.blocks[*b].items else { return Row::default() };
                let card = |c: &crate::model::Card| CardData {
                    title: c.title.as_str().into(),
                    subtitle: c.subtitle.as_str().into(),
                    thumb: c.thumb.as_str().into(),
                    round: c.kind == CardKind::Artist,
                };
                Row {
                    kind: RowKind::Cards,
                    y,
                    block: *b as i32,
                    index: range.start as i32,
                    cards: ModelRc::new(VecModel::from_iter(c[range.clone()].iter().map(card))),
                    ..Row::default()
                }
            }
        }
    }

    fn act(self: &Rc<Self>, what: Do, block: usize, index: usize) {
        let (track, all, in_queue) = {
            let views = self.views.borrow();
            let Some(b) = views.now().blocks.get(block) else { return };
            let Some(t) = b.tracks().get(index) else { return };
            (t.clone(), b.tracks().to_vec(), views.now().place == Place::Queue)
        };
        let player = &self.app.player;
        match what {
            Do::Play if in_queue => player.jump(index),
            Do::Play => {
                player.play_all(all, index);
                self.queued_here();
            }
            Do::PlayNext => player.with_queue(|q| q.play_next(track)),
            Do::Append => player.with_queue(|q| q.append(vec![track])),
            Do::Remove => player.with_queue(|q| q.remove(index)),
            Do::Artist => track.artist_id.into_iter().for_each(|id| self.go(Place::Page(CardKind::Artist, id))),
            Do::Album => track.album_id.into_iter().for_each(|id| self.go(Place::Page(CardKind::Album, id))),
            Do::Download => self.download(track),
            Do::Forget => {
                if let Err(e) = self.app.cache.remove(&track.video_id) {
                    player.say(&e.to_string());
                }
                self.show_rows(true);
            }
        }
    }

    fn play_all(&self, shuffled: bool) {
        let tracks: Vec<Track> =
            self.views.borrow().now().blocks.iter().flat_map(|b| b.tracks().iter().cloned()).collect();
        if tracks.is_empty() {
            return;
        }
        if shuffled {
            let mut r = [0; 4];
            let _ = getrandom::fill(&mut r);
            let start = u32::from_le_bytes(r) as usize % tracks.len();
            self.app.player.play_all(tracks, start);
            self.app.player.set_shuffle(true);
        } else {
            self.app.player.set_shuffle(false);
            self.app.player.play_all(tracks, 0);
        }
        self.queued_here();
    }

    /// Remembers that the queue is what this page holds, for tracks of it still to come.
    fn queued_here(&self) {
        let version = self.app.player.snapshot().queue_version;
        let mut views = self.views.borrow_mut();
        let v = views.now_mut();
        v.queued = v.more.is_some().then_some(version);
    }

    fn download(self: &Rc<Self>, t: Track) {
        let app = self.app.clone();
        let id = t.title.clone();
        spawn(
            move || app.cache.download(&t, &app.resolver),
            move |ui, r| {
                if let Err(e) = r {
                    ui.app.player.say(&format!("“{id}” was not downloaded: {e}"));
                }
                ui.show_rows(true);
            },
        );
    }

    fn show_player(self: &Rc<Self>) {
        let s = self.app.player.snapshot();
        let n = Now::get(&self.window);
        n.set_playing(s.playing);
        n.set_buffering(s.buffering);
        n.set_live(s.live);
        n.set_position(s.position_s as f32);
        n.set_position_text(format_time(s.position_s).into());
        n.set_duration(s.duration_s as f32);
        n.set_duration_text(if s.duration_s > 0.0 { format_time(s.duration_s).into() } else { SharedString::new() });
        n.set_volume(s.volume);
        n.set_shuffle(s.shuffle);
        n.set_repeat(match s.repeat {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        });
        n.set_message(s.message.as_str().into());
        n.set_index(s.index.map_or(-1, |i| i as i32));
        let t = s.track.unwrap_or_default();
        n.set_any(!t.video_id.is_empty());
        n.set_id(t.video_id.as_str().into());
        n.set_title(t.title.as_str().into());
        n.set_artist(t.artist.as_str().into());
        n.set_thumb(t.thumb.as_str().into());

        if self.queue_version.replace(s.queue_version) != s.queue_version
            && self.views.borrow().now().place == Place::Queue
        {
            self.load();
        }
        // Soon after a change, and now and then for the position.
        let mark = (s.queue_version, s.volume);
        if self.saved.replace(mark) != mark {
            self.save_in(Duration::from_secs(2));
        } else if s.playing && !self.save.running() {
            self.save_in(Duration::from_secs(10));
        }
    }

    fn save_in(&self, after: Duration) {
        let app = self.app.clone();
        self.save.start(TimerMode::SingleShot, after, move || {
            let app = app.clone();
            spawn(
                move || write_json(&app.paths.state(), &app.player.saved()),
                |_, r| {
                    if let Err(e) = r {
                        log::line(&format!("state not saved: {e}"));
                    }
                },
            );
        });
    }
}
