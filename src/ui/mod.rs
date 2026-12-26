//! The window: shows what `views` holds, and hands what the user does to player and catalog.
//! It runs on the main thread; whatever waits runs on a worker and comes back with `later`.

pub mod images;
mod mine;
pub(crate) mod pixel;
pub mod scene;
pub mod shell;
pub mod views;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use slint::{CloseRequestResponse, ComponentHandle, Global, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::{
    AppWindow, Backend, CardData, Do, Floating, Have, Nav, Now, Offer, Page, Phase, Prefs, Row, RowKind, Saved, Spot,
    Stage, Theme as Look, Tile, Tray, TrayMenu, Update, Who, WordLine, Words,
    account::{Account, Profile},
    cache::Cache,
    catalog::{Catalog, LibraryList},
    discord::Discord,
    error::{Error, Result},
    formats::Quality,
    innertube::InnerTube,
    log,
    lyrics::{self, Lyrics, Part},
    model::{CardKind, Filter, Item, Track},
    net::Http,
    pack::{self, Art},
    player::{Player, Snapshot},
    queue::Repeat,
    resolver::Resolver,
    romaji::{self, Reader},
    shop, signin,
    store::{Paths, Settings, usable_folder, write_json},
    theme::{self, Theme},
    tone::{self, Tone},
    update,
};
use images::Images;
use mine::Likes;
use shell::{Action, Media};
use views::{
    Block, Items, Layout, Loaded, Place, RowRef, Sizes, State, Strip, Views, blocks, format_size, format_time, home,
    library_sections, section,
};

/// Home changes over the day.
const HOME_KEEPS: Duration = Duration::from_secs(30 * 60);
/// History grows with every song.
const HISTORY_KEEPS: Duration = Duration::from_secs(60);
/// Answers of a long playlist's tracks, some 100 each.
const MAX_MORE: usize = 50;
/// Of the library's sections, those that YouTube fills when signed in.
const THEIRS: std::ops::Range<usize> = 1..4;
/// Rows built beyond both edges, so that a quick scroll shows no gap.
const SPARE: f32 = 300.0;
/// Between cards; `card-gap` in `ui/theme.slint`.
const GAP: f32 = 20.0;
/// How long the window takes from one cover's colour to the next.
const GLIDE_S: f32 = 0.9;
/// How often a user's theme file is looked at for changes.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// Tracks whose lyrics are remembered.
const MAX_WORDS: usize = 20;

const HISTORY_OFF: &str = "Watch history is off for this account, so plays are not kept. Turn it on at myactivity.google.com/product/youtube.";

const HISTORY_EMPTY: &str = "Songs you play show up here. If they do not, watch history is off for this account. Turn it on at myactivity.google.com/product/youtube.";

/// How long the window confirms what was done.
const TOLD: Duration = Duration::from_secs(3);

/// How often the lyrics move on while somebody looks.
const BEAT: Duration = Duration::from_millis(100);
/// How often a drawn scene is brought to where the song is: most of what moves goes a pixel in this time.
const PACE: Duration = Duration::from_millis(66);
/// While something goes further.
const HURRY: Duration = Duration::from_millis(50);
/// The player tells its position 4 times a second; in between it is worked out, but not for longer.
const TRUST_S: f64 = 0.5;

/// The size of the cover that gives the floating window its colour.
const FLOAT_COVER: u32 = 64;
/// `min-width` and `min-height` in `ui/floating.slint`.
const FLOAT_LEAST: (f32, f32) = (320.0, 56.0);

const NO_LIST: &str = "The themes could not be listed. Check your connection.";

/// How `offer-keys` calls the button that asks for the themes again.
const RETRY: &str = "?";

const NO_WORDS: &str = "No lyrics for this track.";

pub struct App {
    pub player: Arc<Player>,
    pub catalog: Catalog,
    pub cache: Arc<Cache>,
    pub account: Arc<Account>,
    pub resolver: Arc<Resolver>,
    pub http: Arc<Http>,
    pub yt: Arc<InnerTube>,
    pub settings: Mutex<Settings>,
    pub paths: Paths,
}

/// A download on its way, or one that failed.
struct Coming {
    track: Track,
    progress: f32,
    failed: bool,
}

/// When a theme that was fetched goes on.
enum Goes {
    /// Somebody got it, as the choice of that number: unless there was another since.
    Chosen(u32),
    /// In place of the theme of that name, as long as that is the chosen one.
    For(String),
    Not,
}

impl Goes {
    fn on(&self, choice: u32, theme: &str) -> bool {
        match self {
            Goes::Chosen(n) => *n == choice,
            Goes::For(name) => name == theme,
            Goes::Not => false,
        }
    }
}

/// The look of the window, and its way from one colour to the next.
#[derive(Default)]
struct Dress {
    /// As the theme's file says.
    own: Theme,
    changed: Option<std::time::SystemTime>,
    /// Empty but for pixel-art themes.
    stage: Stage,
    /// Of a theme whose scene changes with the song.
    scene: Option<Arc<scene::Scene>>,
    /// Of the last cover that had one to tell.
    tone: Option<Tone>,
    shown: Theme,
    from: Theme,
    to: Theme,
    began: Option<Instant>,
}

impl Dress {
    /// How far the colours are on their way, 0 to 1.
    fn way(&self) -> f32 {
        let way = self.began.map_or(1.0, |t| (t.elapsed().as_secs_f32() / GLIDE_S / self.own.motion).min(1.0));
        way * way * (3.0 - 2.0 * way)
    }
}

/// The ground of a light theme on its way to another colour.
struct Passing {
    from: images::Pixels,
    to: images::Pixels,
    /// How far the other colours were when it began.
    since: f32,
    /// Not before that is it painted again.
    next: Instant,
}

impl Passing {
    /// How it looks when the others are so far, unless it is too early for that. A large one takes long, so
    /// it has fewer steps, for the window waits for each.
    fn step(&mut self, way: f32) -> Option<images::Pixels> {
        let began = Instant::now();
        if way < 1.0 && began < self.next {
            return None;
        }
        let now = self.at(way);
        self.next = Instant::now() + began.elapsed() * 4;
        Some(now)
    }

    fn at(&self, way: f32) -> images::Pixels {
        let u = (way - self.since) / (1.0 - self.since).max(f32::EPSILON);
        scene::fade(&self.from, &self.to, (u.clamp(0.0, 1.0) * 256.0) as u16)
    }
}

/// The place, the radius of its corners, the colour under it, and the theme that a still picture was
/// painted for.
type StillOf = (scene::View, f32, theme::Rgba, i32);

/// A still picture of a theme on the player or behind the floating lyrics.
#[derive(Default)]
struct Still {
    /// Width, height and radius of what it lies on.
    size: Cell<(f32, f32, f32)>,
    of: Cell<Option<StillOf>>,
    painting: Cell<bool>,
}

/// A cover, the size in pixels, and the look of the window.
type MistOf = (String, (u32, u32), Theme);

struct Ui {
    app: Arc<App>,
    window: AppWindow,
    /// Without it the window cannot hide.
    tray: Option<Tray>,
    /// The tray's menu while it is open.
    menu: RefCell<Option<TrayMenu>>,
    menu_watch: Timer,
    /// The small window with the lyrics, while it is open.
    floating: RefCell<Option<Floating>>,
    float_soon: Timer,
    held: Cell<Option<shell::Held>>,
    float_art: Still,
    hidden: Cell<bool>,
    media: RefCell<Option<Media>>,
    /// `None` while the settings have it off.
    discord: RefCell<Option<Discord>>,
    /// Where the row lies that has the keyboard.
    focused: Cell<Option<f32>>,
    views: RefCell<Views>,
    layout: RefCell<Layout>,
    /// The rows in the window: a piece of `layout`.
    rows: Rc<VecModel<Row>>,
    shown: Cell<(usize, usize)>,
    height: Cell<f32>,
    /// How wide the rows are, and where the first begins.
    room: Cell<(f32, f32)>,
    dress: RefCell<Dress>,
    glide: Timer,
    watch: Timer,
    images: RefCell<Images>,
    queue_version: Cell<u64>,
    downloads: RefCell<Vec<Coming>>,
    accounts: RefCell<Vec<Profile>>,
    likes: RefCell<Likes>,
    /// The queue that songs were asked for last, and when to ask again if that failed.
    radio: RefCell<(u64, Option<Instant>)>,
    /// The song that a playlist is being chosen for.
    putting: RefCell<Option<Track>>,
    /// Lyrics of the last tracks, newest last; none for a track without.
    words: RefCell<Vec<(String, Option<Lyrics>)>>,
    /// The track whose lyrics show or are on their way.
    words_of: RefCell<String>,
    /// The lyrics that show, as they are sung.
    parts: RefCell<Vec<Part>>,
    beat: Timer,
    /// For Japanese lyrics, once somebody wanted that. A thread that fetches its dictionary keeps the others waiting.
    reader: Arc<Mutex<Option<Reader>>>,
    /// The position that the player told last, and when.
    told: Cell<(f64, Instant)>,
    /// How large the lyrics' background is, in pixels, and what it was made of last.
    misty: Cell<(u32, u32)>,
    mist_of: RefCell<Option<MistOf>>,
    mist_soon: Timer,
    /// Where a drawn scene goes, and what is there now.
    view: Cell<scene::View>,
    staged: RefCell<Option<scene::Shown>>,
    tiles: Rc<VecModel<Tile>>,
    painting: Cell<bool>,
    /// What the ground of a light theme was painted for last.
    grounded: Cell<Option<StillOf>>,
    passing: RefCell<Option<Passing>>,
    /// The player's ornament in a light theme.
    panel_art: Still,
    /// The next piece of it, once made.
    ahead: RefCell<Option<Arc<scene::Span>>>,
    making: Cell<bool>,
    /// The last progress line, for it is asked for more often than it changes.
    bar: RefCell<((u32, u32, i32), slint::Image)>,
    /// Moves a drawn scene on while something plays.
    pace: Timer,
    /// Until the window has painted and may be seen.
    reveal: Timer,
    save: Timer,
    /// A newer version of the app.
    release: RefCell<Option<update::Release>>,
    look_again: Timer,
    /// The themes that can be had, once the list came, and what Settings shows of them.
    shop: RefCell<Vec<shop::Offer>>,
    offers: Rc<VecModel<Offer>>,
    /// Whether Settings has asked for the list.
    listed: Cell<bool>,
    /// Which of its buttons has the keyboard, as `offer-keys` calls it, or nothing.
    offer_keys: RefCell<SharedString>,
    /// Rises with each theme that somebody chooses.
    chosen: Cell<u32>,
    /// What the timer will save is due then.
    saved: Cell<(u64, f32, bool, Repeat)>,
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

/// The progress line moves by half a pixel.
fn bar_step(at: f32, width: u32) -> u32 {
    (at * width as f32 * 2.0) as u32
}

/// For a download's progress: brings each new percent to the window.
fn percents(show: impl Fn(&Ui, f32) + Clone + Send + 'static) -> impl FnMut(f32) {
    let mut told = 0;
    move |p| {
        let percent = (p * 100.0) as u32;
        if percent != told {
            told = percent;
            let show = show.clone();
            later(move |ui| show(ui, p));
        }
    }
}

/// Downloads a track, and tells the window how far it is until it is there.
fn follow(app: &Arc<App>, t: &Track) -> Result<()> {
    let file = app.cache.download(t, &app.resolver)?;
    let mut told = 0.0;
    while !file.is_complete() {
        if let Some(why) = file.failure() {
            app.cache.remove(&t.video_id)?;
            return Err(Error::Unplayable(why));
        }
        if !app.cache.is_pinned(&t.video_id) {
            return Err(Error::Cancelled);
        }
        let progress = file.progress();
        if progress != told {
            told = progress;
            let id = t.video_id.clone();
            later(move |ui| ui.progressed(&id, progress));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(())
}

/// Brings the window back from the tray, from any thread.
pub fn show_window() {
    later(|ui| ui.show());
}

/// Shows the window until the user quits.
pub fn run(app: Arc<App>) -> Result<()> {
    let broken = |e: slint::PlatformError| Error::Refused(format!("The window did not open: {e}"));
    // Reads the installed themes while the window is made, which would wait for each of them later.
    let themes = app.paths.themes();
    let _ = std::thread::Builder::new().name("themes".into()).spawn(move || pack::installed(&themes));
    let window = AppWindow::new().map_err(broken)?;
    window.set_app_icon(shell::icon());
    let tray = Tray::new().inspect_err(|e| log::line(&format!("no tray: {e}"))).ok();
    let images = Images::new(app.http.clone(), |key, pixels| {
        later(move |ui| {
            ui.images.borrow_mut().arrived(key, pixels);
            let b = Backend::get(&ui.window);
            b.set_version(b.get_version().wrapping_add(1));
            ui.recolor(false);
            ui.mist();
        })
    });
    let rows = Rc::new(VecModel::default());
    Page::get(&window).set_rows(ModelRc::from(rows.clone()));
    let tiles = Rc::new(VecModel::default());
    Look::get(&window).set_tiles(ModelRc::from(tiles.clone()));
    let offers = Rc::new(VecModel::default());
    Prefs::get(&window).set_offers(ModelRc::from(offers.clone()));
    let first = app.player.saved();
    let discord = app.settings.lock().unwrap().discord.then(Discord::start);
    let ui = Rc::new(Ui {
        app,
        window,
        tray,
        menu: RefCell::default(),
        menu_watch: Timer::default(),
        floating: RefCell::default(),
        float_soon: Timer::default(),
        held: Cell::default(),
        float_art: Still::default(),
        hidden: Cell::new(false),
        media: RefCell::default(),
        discord: RefCell::new(discord),
        focused: Cell::new(None),
        views: RefCell::default(),
        layout: RefCell::default(),
        rows,
        shown: Cell::new((0, 0)),
        height: Cell::new(0.0),
        room: Cell::default(),
        dress: RefCell::default(),
        glide: Timer::default(),
        watch: Timer::default(),
        images: RefCell::new(images),
        queue_version: Cell::new(u64::MAX),
        downloads: RefCell::default(),
        accounts: RefCell::default(),
        likes: RefCell::default(),
        radio: RefCell::new((u64::MAX, None)),
        putting: RefCell::default(),
        words: RefCell::default(),
        words_of: RefCell::default(),
        parts: RefCell::default(),
        beat: Timer::default(),
        reader: Arc::default(),
        told: Cell::new((0.0, Instant::now())),
        misty: Cell::default(),
        mist_of: RefCell::default(),
        mist_soon: Timer::default(),
        view: Cell::default(),
        staged: RefCell::default(),
        tiles,
        painting: Cell::default(),
        grounded: Cell::default(),
        passing: RefCell::default(),
        panel_art: Still::default(),
        ahead: RefCell::default(),
        making: Cell::default(),
        bar: RefCell::default(),
        pace: Timer::default(),
        reveal: Timer::default(),
        save: Timer::default(),
        release: RefCell::default(),
        look_again: Timer::default(),
        shop: RefCell::default(),
        offers,
        listed: Cell::default(),
        offer_keys: RefCell::default(),
        chosen: Cell::default(),
        saved: Cell::new((0, first.volume, first.queue.shuffle, first.queue.repeat)),
    });
    UI.set(Some(ui.clone()));
    Prefs::get(&ui.window).set_signed_in(ui.app.account.signed_in());
    ui.connect();
    ui.dress();
    ui.go(Place::Home);
    ui.learn_likes();
    ui.show_player();
    ui.fetch_missing();
    // The first page comes first.
    Timer::single_shot(Duration::from_secs(10), || later(|ui| ui.look_for_update(false)));
    ui.look_again.start(TimerMode::Repeated, Duration::from_secs(24 * 3600), || {
        later(|ui| ui.look_for_update(false));
    });
    // The window gets its handle once the loop runs, and is hidden until then.
    later(|ui| {
        ui.show();
        if ui.tray.is_some() && !shell::on_tray_menu(|| later(|ui| ui.open_menu())) {
            log::line("the tray keeps Windows' own menu");
        }
    });
    let r = slint::run_event_loop_until_quit().map_err(broken);
    let _ = ui.window.hide();
    UI.set(None);
    if let Err(e) = write_json(&ui.app.paths.state(), &ui.app.player.saved()) {
        log::line(&format!("state not saved: {e}"));
    }
    r
}

fn card(c: &crate::model::Card) -> CardData {
    CardData {
        title: c.title.as_str().into(),
        subtitle: c.subtitle.as_str().into(),
        thumb: c.thumb.as_str().into(),
        round: c.kind == CardKind::Artist,
        liked: c.id == "LM",
        ..CardData::default()
    }
}

fn cover(i: &Item) -> CardData {
    match i {
        Item::Card(c) => card(c),
        Item::Track(t) => CardData {
            id: t.video_id.as_str().into(),
            title: t.title.as_str().into(),
            subtitle: with_plays(t, " • "),
            thumb: t.thumb.as_str().into(),
            ..CardData::default()
        },
    }
}

/// The artist, and how often it was played where there is no album to tell.
fn with_plays(t: &Track, between: &str) -> SharedString {
    let plays = if t.album.is_empty() { &*t.plays } else { "" };
    [&*t.artist, plays].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(between).into()
}

/// The covers of a strip; those far out of sight have no picture yet.
fn strip_cards(s: &Strip, columns: usize) -> impl Iterator<Item = CardData> {
    let near = s.first.saturating_sub(columns)..s.first + columns + 1;
    s.items.iter().enumerate().map(move |(i, item)| {
        let mut c = cover(item);
        if !near.contains(&i) {
            c.thumb = SharedString::new();
        }
        c
    })
}

/// What the entries of the tray's menu do, in ours and in Windows' own.
macro_rules! answer {
    ($ui:expr, $menu:expr) => {
        let me = Rc::downgrade($ui);
        $menu.on_show_window(move || me.upgrade().into_iter().for_each(|ui| ui.show()));
        let me = Rc::downgrade($ui);
        $menu.on_float(move || me.upgrade().into_iter().for_each(|ui| ui.float()));
        $menu.on_quit(|| drop(slint::quit_event_loop()));
        let p = $ui.app.player.clone();
        $menu.on_toggle(move || p.toggle());
        let p = $ui.app.player.clone();
        $menu.on_previous(move || p.previous());
        let p = $ui.app.player.clone();
        $menu.on_next(move || p.next());
    };
}

/// Shows these rows of the themes that can be had. What stays as it is keeps the keyboard.
fn put_rows(shown: &VecModel<Offer>, rows: Vec<Offer>) {
    (rows.len()..shown.row_count()).rev().for_each(|i| drop(shown.remove(i)));
    for (i, row) in rows.into_iter().enumerate() {
        match shown.row_data(i) {
            Some(old) if old == row => {}
            Some(_) => shown.set_row_data(i, row),
            None => shown.push(row),
        }
    }
}

/// Hands a theme's fonts and measures to a window.
fn put_shape(l: &Look, t: &Theme, stage: &Stage) {
    l.set_pixel(t.pixel_art);
    l.set_stage(stage.clone());
    l.set_font(t.font.as_str().into());
    l.set_title_font(t.title_font.as_str().into());
    l.set_icon_font(t.icon_font.as_str().into());
    l.set_text_size(t.text_size);
    l.set_title_size(t.title_size);
    l.set_title_weight(t.title_weight as i32);
    l.set_corner_radius(t.corner_radius);
    l.set_cover_radius(t.cover_radius);
    l.set_row_height(t.row_height);
    l.set_card_size(t.card_size);
    l.set_sidebar_width(t.sidebar_width);
    l.set_motion(t.motion);
    l.set_lyrics_blur(t.lyrics_blur);
    l.set_still(t.motion == 0.0 || shell::still());
}

fn put_colors(l: &Look, t: &Theme) {
    let c = |[r, g, b, a]: theme::Rgba| slint::Color::from_argb_u8(a, r, g, b);
    l.set_background(c(t.background));
    l.set_background_end(c(t.background_end));
    l.set_surface(c(t.surface));
    l.set_raised(c(t.raised));
    l.set_text(c(t.text));
    l.set_dim(c(t.dim));
    l.set_accent(c(t.accent));
    l.set_on_accent(c(t.on_accent));
    l.set_error(c(t.error));
    l.set_shadow(c(t.shadow));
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
            Nav::History => Place::History,
            Nav::Queue => Place::Queue,
            Nav::NowPlaying => Place::NowPlaying,
            Nav::Settings => Place::Settings,
            Nav::Home | Nav::Page | Nav::Section => Place::Home,
        }));
        on!(on_back, |ui| ui.back());
        on!(on_search, |ui, q| ui.search(&q));
        on!(on_filter, |ui, i| {
            let filter = Filter::ALL[(i as usize).min(Filter::ALL.len() - 1)];
            let p = Page::get(&ui.window);
            p.set_filter(i);
            ui.views.borrow_mut().now_mut().filter = filter;
            ui.views.borrow_mut().asks(&p.get_query());
            ui.load();
        });
        on!(on_retry, |ui| ui.load());
        on!(on_scrolled, |ui, y, height| {
            ui.height.set(height);
            ui.views.borrow_mut().now_mut().scroll = -y;
            ui.show_rows(false);
        });
        on!(on_resized, |ui, width, top| {
            let before = (ui.sizes(), ui.room.replace((width, top)).1);
            if (ui.sizes(), top) != before {
                ui.lay_out();
            }
        });
        on!(on_act, |ui, what, block, index| ui.act(what, block as usize, index as usize));
        on!(on_open, |ui, block, index| {
            let card = match ui.views.borrow().now().blocks.get(block as usize).map(|b| &b.items) {
                Some(Items::Cards(c)) => c.get(index as usize).cloned(),
                Some(Items::Strip(s)) => match s.items.get(index as usize) {
                    Some(Item::Card(c)) => Some(c.clone()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(c) = card {
                ui.go(Place::Page(c.kind, c.id));
                // What the card told already need not wait for the page.
                let mut views = ui.views.borrow_mut();
                let v = views.now_mut();
                if v.state == State::Loading {
                    (v.title, v.subtitle, v.thumb) = (c.title, c.subtitle, c.thumb);
                    drop(views);
                    ui.show_page();
                }
            }
        });
        on!(on_more, |ui, block| {
            let shelf = ui.views.borrow().now().blocks.get(block as usize).and_then(|b| b.more.clone());
            if let Some(s) = shelf {
                let list = s.more.as_ref().and_then(|(id, _)| id.strip_prefix("VL"));
                ui.go(match list {
                    Some(id) => Place::Page(CardKind::Playlist, id.into()),
                    None => Place::Section(Box::new(s)),
                });
            }
        });
        on!(on_slide, |ui, block, to| ui.slide(block as usize, to.max(0) as usize));
        on!(on_play_all, |ui, shuffled| ui.play_all(shuffled));
        on!(on_open_artist, |ui| {
            if let Some(id) = ui.app.player.snapshot().track.and_then(|t| t.artist_id) {
                ui.go(Place::Page(CardKind::Artist, id));
            }
        });
        on!(on_toggle, |ui| {
            if ui.app.player.queue().is_empty() {
                ui.tell("Nothing to play yet. Pick a song on Home, or search for one.");
            } else {
                ui.app.player.toggle();
            }
        });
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
        on!(on_misty, |ui, w, h| {
            let px = |l: f32| (l * ui.window.window().scale_factor()).round().clamp(0.0, 8000.0) as u32;
            ui.misty.set((px(w), px(h)));
            ui.mist();
        });
        on!(on_staged, |ui, w, h, column, above| {
            let scale = ui.window.window().scale_factor();
            let px = |l: f32| (l * scale).round().clamp(0.0, 8000.0);
            let (width, height) = (px(w) as u32, px(h) as u32);
            ui.view.set(scene::View { width, height, column: px(column), above: px(above), scale });
            ui.paint();
        });
        let me = Rc::downgrade(self);
        b.on_bar(move |at, width, worn| {
            let Some(ui) = me.upgrade() else { return Default::default() };
            let Some(scene) = ui.dress.borrow().scene.clone() else { return Default::default() };
            let width = (width * ui.window.window().scale_factor()).round();
            let of = (bar_step(at, width as u32), width as u32, worn);
            let mut last = ui.bar.borrow_mut();
            if last.0 != of {
                *last = (of, scene.bar(at, width));
            }
            last.1.clone()
        });
        let me = Rc::downgrade(self);
        b.on_panel(move |w, h, radius, _| {
            let Some(ui) = me.upgrade() else { return Default::default() };
            let Some(scene) = ui.dress.borrow().scene.clone() else { return Default::default() };
            let k = ui.window.window().scale_factor();
            let panel = scene.panel((w * k).round() as u32, (h * k).round() as u32, radius * k, k, 0.0);
            slint::Image::from_rgba8_premultiplied(panel)
        });
        on!(on_player_sized, |ui, w, h, radius| {
            ui.panel_art.size.set((w, h, radius));
            ui.paint_panel();
        });
        on!(on_float, |ui| ui.float());
        on!(on_open_credit, |ui, page| {
            if page.starts_with(lyrics::UNISON) {
                ui.start("explorer.exe", Ok(page.as_str().into()));
            }
        });
        on!(on_shift_lyrics, |ui, by| ui.shift_lyrics((by * 1000.0).round() as i32));
        on!(on_set_romaji, |ui, on| {
            ui.change(|s| s.romaji = on);
            ui.romanize();
        });
        on!(on_heart, |ui| ui.heart());
        on!(on_choose_list, |ui| ui.app.player.snapshot().track.into_iter().for_each(|t| ui.choose_list(t)));
        on!(on_put_in, |ui, id, name| ui.put_in(Some(id.into()), name.into()));
        on!(on_put_in_new, |ui, name| ui.put_in(None, name.into()));
        on!(on_ask_lists, |ui| ui.ask_lists());
        on!(on_close_lists, |ui| ui.close_lists());
        on!(on_dismiss, |ui| ui.app.player.dismiss());
        on!(on_sign_in, |ui| {
            let data = ui.app.paths.data.clone();
            ui.account(move |a| a.sign_in(&signin::ask(&data)?).map(drop))
        });
        on!(on_sign_in_with, |ui, pasted| ui.account(move |a| a.sign_in(&pasted).map(drop)));
        on!(on_switch_account, |ui, i| ui.account(move |a| a.switch(i as u32).map(drop)));
        on!(on_sign_out, |ui| ui.account(|a| a.sign_out()));
        on!(on_set_theme, |ui, name| ui.choose(name.into()));
        on!(on_new_theme, |ui| {
            let own = ui.dress.borrow().own.clone();
            match theme::create(&ui.app.paths.themes(), &own) {
                Ok(name) => {
                    ui.choose(name);
                    ui.edit_theme();
                }
                Err(e) => ui.app.player.say(&format!("The theme was not made: {e}")),
            }
        });
        on!(on_edit_theme, |ui| ui.edit_theme());
        on!(on_open_themes, |ui| {
            let folder = ui.app.paths.themes();
            ui.start("explorer.exe", std::fs::create_dir_all(&folder).map(|()| folder));
        });
        on!(on_list_themes, |ui| ui.list_themes(None));
        on!(on_get_theme, |ui, id| ui.get_theme(&id, false));
        on!(on_remove_theme, |ui, id| ui.remove_theme(&id));
        on!(on_offer_keys, |ui, who, on| {
            let mut keys = ui.offer_keys.borrow_mut();
            if on {
                *keys = who;
            // Behind another window it only waits for them.
            } else if *keys == who && shell::in_front(ui.window.window()) {
                *keys = SharedString::new();
            }
        });
        on!(on_set_data_saver, |ui, on| {
            let quality = if on { Quality::DataSaver } else { Quality::Best };
            ui.app.resolver.set_quality(quality);
            ui.change(|s| s.quality = quality);
        });
        on!(on_set_close_to_tray, |ui, on| ui.change(|s| s.close_to_tray = on));
        on!(on_set_endless, |ui, on| {
            ui.change(|s| s.endless = on);
            ui.app.player.snapshot().last.then(|| ui.show_player());
        });
        on!(on_set_discord, |ui, on| {
            ui.change(|s| s.discord = on);
            ui.discord.replace(on.then(Discord::start));
            ui.show_outside(&ui.app.player.snapshot());
        });
        on!(on_set_look_for_updates, |ui, on| {
            ui.change(|s| s.look_for_updates = on);
            if on {
                ui.look_for_update(false);
            }
        });
        on!(on_look_for_update, |ui| ui.look_for_update(true));
        on!(on_update, |ui| ui.update());
        on!(on_update_later, |ui| Update::get(&ui.window).set_offered(false));
        on!(on_update_page, |ui| {
            if let Some(r) = &*ui.release.borrow() {
                ui.start("explorer.exe", Ok(r.page.as_str().into()));
            }
        });
        on!(on_set_limit, |ui, mb| {
            ui.change(|s| s.cache_limit_mb = mb as u32);
            ui.tidy(move |c| {
                c.set_limit((mb as u64) << 20);
                Ok(())
            });
        });
        on!(on_clear_cache, |ui| ui.tidy(|c| c.clear()));
        on!(on_choose_folder, |ui| {
            let owner = shell::hwnd(ui.window.window()).map_or(0, |h| h as usize);
            spawn(
                move || shell::choose_folder(owner),
                |ui, folder| match folder.map(|f| usable_folder(&f.to_string_lossy())) {
                    Some(Ok(f)) => ui.keep_songs_in(f),
                    Some(Err(e)) => ui.app.player.say(&e.to_string()),
                    None => {}
                },
            );
        });
        on!(on_usual_folder, |ui| ui.keep_songs_in(None));
        on!(on_restart, |ui| ui.restart());
        on!(on_set_proxy, |ui, typed| {
            let typed = typed.trim().to_string();
            let note = Http::new(Some(&typed)).err().map(|e| e.to_string()).unwrap_or_default();
            let p = Prefs::get(&ui.window);
            if note.is_empty() && p.get_proxy_kept() != typed {
                ui.change(|s| s.proxy = typed.clone());
                p.set_proxy_kept(typed.into());
                p.set_restart(true);
            }
            p.set_proxy_note(note.into());
        });
        on!(on_row_focused, |ui, y| ui.focused.set((y >= 0.0).then_some(y)));
        if let Some(t) = &self.tray {
            t.set_picture(shell::icon());
            answer!(self, t);
        }
        let me = Rc::downgrade(self);
        self.window.window().on_close_requested(move || {
            match me.upgrade() {
                Some(ui) if ui.tray.is_some() && ui.app.settings.lock().unwrap().close_to_tray => ui.hidden.set(true),
                _ => drop(slint::quit_event_loop()),
            }
            CloseRequestResponse::HideWindow
        });
        b.on_time(|s| format_time(s as f64).into());
        let me = Rc::downgrade(self);
        b.on_cover(move |url, side, _| {
            let Some(ui) = me.upgrade() else { return slint::Image::default() };
            // Not laid out yet.
            if side < 1.0 {
                return slint::Image::default();
            }
            let px = (side * ui.window.window().scale_factor()).round().clamp(1.0, 1000.0) as u32;
            ui.images.borrow_mut().get(&url, px)
        });
    }

    fn show(self: &Rc<Self>) {
        self.hidden.set(false);
        let window = self.window.window();
        shell::cloak(window, !window.is_visible());
        if let Err(e) = self.window.show() {
            log::line(&format!("window not shown: {e}"));
        }
        self.show_player();
        self.recolor(true);
        let (me, began) = (Rc::downgrade(self), Instant::now());
        self.reveal.start(TimerMode::Repeated, Duration::from_millis(5), move || {
            let Some(ui) = me.upgrade() else { return };
            let window = ui.window.window();
            // Whatever happens, it does not stay away.
            if shell::painted(window) || began.elapsed() > Duration::from_millis(500) {
                ui.reveal.stop();
                shell::cloak(window, false);
                shell::raise(window);
            }
        });
    }

    /// Puts on the theme that the settings name, from its file.
    fn dress(self: &Rc<Self>) {
        let name = self.app.settings.lock().unwrap().theme.clone();
        let folder = self.app.paths.themes();
        let (own, mut notes) = theme::load(&folder, &name);
        let art = (own.pixel_art || own.drawn().is_some()).then(|| pack::art(&folder, &own.scene));
        // A missing one is in the notes already.
        if let Some(Err(e)) = &art
            && pack::is_installed(&folder, &own.scene)
        {
            notes.push(format!("The theme “{}” does not open: {e}", own.scene));
        }
        // Without its own pictures pixel art has the forest.
        let (stage, scene) = match art {
            Some(Ok(Art::Pixel(p))) if own.pixel_art => (pixel::stage(&p), None),
            Some(Ok(Art::Drawn(s))) if !own.pixel_art => (Stage::default(), Some(s)),
            _ if own.pixel_art => (pixel::stage(&pixel::forest()), None),
            _ => (Stage::default(), None),
        };
        {
            let mut d = self.dress.borrow_mut();
            d.changed = theme::changed(&folder, &name);
            d.stage = stage;
            d.scene = scene;
            d.own = own.clone();
        }
        let look = Look::get(&self.window);
        look.set_drawn(self.dress.borrow().scene.is_some());
        look.set_light(self.dress.borrow().scene.as_ref().is_some_and(|s| s.light()));
        look.set_worn(look.get_worn().wrapping_add(1));
        self.staged.take();
        self.ahead.take();
        self.passing.take();
        self.tiles.set_vec(vec![]);
        look.set_panel_art(slint::Image::default());
        let stage = self.dress.borrow().stage.clone();
        put_shape(&Look::get(&self.window), &own, &stage);
        if let Some(f) = &*self.floating.borrow() {
            put_shape(&f.global::<Look>(), &own, &stage);
        }
        self.mist();
        Prefs::get(&self.window).set_theme_note(notes.join("\n").into());
        self.recolor(true);
        self.lay_out();
        if !theme::is_file(&folder, &name) {
            return self.watch.stop();
        }
        let me = Rc::downgrade(self);
        self.watch.start(TimerMode::Repeated, LOOK_AGAIN, move || {
            let Some(ui) = me.upgrade().filter(|ui| !ui.hidden.get()) else { return };
            let changed = theme::changed(&ui.app.paths.themes(), &name);
            if changed != ui.dress.borrow().changed {
                ui.dress();
                ui.show_choices();
            }
        });
    }

    fn wear(self: &Rc<Self>, name: String) {
        self.change(|s| s.theme = name);
        self.dress();
    }

    /// `wear`, by somebody's hand.
    fn choose(self: &Rc<Self>, name: String) {
        self.chosen.set(self.chosen.get() + 1);
        self.wear(name);
    }

    /// Fetches the chosen theme if it is not here, such as one that came with the app before.
    fn fetch_missing(self: &Rc<Self>) {
        let name = self.app.settings.lock().unwrap().theme.clone();
        if theme::missing(&name, &self.app.paths.themes()) {
            Prefs::get(&self.window).set_theme_note(SharedString::new());
            self.list_themes(Some(name));
        }
    }

    /// Asks which themes can be had, and fetches the `missing` one.
    fn list_themes(self: &Rc<Self>, missing: Option<String>) {
        let p = Prefs::get(&self.window);
        if p.get_offers_asking() {
            return;
        }
        p.set_offers_asking(true);
        let app = self.app.clone();
        spawn(
            move || {
                let found = shop::offers(&app.http);
                let rows = views::offers(&app.paths.themes(), found.as_deref().unwrap_or_default());
                (found, rows)
            },
            move |ui, (found, rows)| {
                let p = Prefs::get(&ui.window);
                p.set_offers_asking(false);
                let had = ui.offer_keys.borrow().clone();
                let row = || ui.offers.iter().position(|o| o.id == had);
                let before = row();
                put_rows(&ui.offers, rows);
                let note = match &found {
                    Ok(_) => String::new(),
                    Err(Error::Net(_)) => NO_LIST.into(),
                    Err(e) => e.to_string(),
                };
                // The button that asked again goes, or a row has another theme now.
                let gone = if had == RETRY { note.is_empty() } else { row() != before };
                p.set_offers_note(note.into());
                if gone {
                    ui.leave_offers();
                }
                // Another one may have been chosen by now.
                let missing = missing.filter(|n| ui.app.settings.lock().unwrap().theme == *n);
                match found {
                    Ok(all) => {
                        *ui.shop.borrow_mut() = all;
                        let Some(name) = missing else { return };
                        let id = ui.shop.borrow().iter().find(|o| o.name == name).map(|o| o.id.clone());
                        match id {
                            Some(id) => ui.get_theme(&id, true),
                            // It is none of ours: its file is told to be missing.
                            None => ui.dress(),
                        }
                    }
                    Err(e) => {
                        log::line(&format!("no list of themes: {e:?}"));
                        missing.into_iter().for_each(|n| ui.not_fetched(&n));
                    }
                }
            },
        );
    }

    /// Takes the keyboard back from a button of the list that goes.
    fn leave_offers(&self) {
        self.offer_keys.take();
        if self.views.borrow().now().place == Place::Settings {
            self.window.invoke_take_keys();
        }
    }

    /// Says why the default look shows.
    fn not_fetched(self: &Rc<Self>, name: &str) {
        let chosen = self.app.settings.lock().unwrap().theme == name;
        if chosen && !theme::LEFT.contains(&name) {
            // Its file is told to be missing.
            self.dress();
        } else if chosen {
            let note = format!(
                "“{name}” is now an optional theme and could not be fetched. It is tried again at the next start."
            );
            Prefs::get(&self.window).set_theme_note(note.into());
        }
    }

    /// Changes what the list shows of a theme.
    fn show_offer(&self, id: &str, change: impl FnOnce(&mut Offer)) {
        if let Some((i, mut o)) = self.offers.iter().enumerate().find(|(_, o)| o.id == id) {
            change(&mut o);
            self.offers.set_row_data(i, o);
        }
    }

    /// Whether the settings name this installed theme.
    fn wears(&self, id: &str) -> bool {
        let theme = self.app.settings.lock().unwrap().theme.clone();
        pack::installed(&self.app.paths.themes()).contains(&(id.into(), theme))
    }

    /// Fetches a theme and puts it on. A newer one goes on only where the old one is, and none does
    /// when somebody chose another meanwhile. `missing` when nobody asked for it now.
    fn get_theme(self: &Rc<Self>, id: &str, missing: bool) {
        let Some(offer) = self.shop.borrow().iter().find(|o| o.id == id).cloned() else { return };
        let Some(had) = self.offers.iter().find(|o| o.id == id).map(|o| o.have) else { return };
        if had == Have::Coming {
            return;
        }
        let theme = self.app.settings.lock().unwrap().theme.clone();
        let goes = if had == Have::No && !missing {
            self.chosen.set(self.chosen.get() + 1);
            Goes::Chosen(self.chosen.get())
        // By its name where the old file is damaged, for then it is not among the installed ones.
        } else if missing || theme == offer.name || self.wears(id) {
            Goes::For(theme)
        } else {
            Goes::Not
        };
        self.show_offer(id, |o| (o.have, o.progress) = (Have::Coming, 0.0));
        let (app, id) = (self.app.clone(), SharedString::from(id));
        let name = offer.name.clone();
        spawn(
            move || {
                let themes = app.paths.themes();
                let id = offer.id.clone();
                let progress = percents(move |ui, p| ui.show_offer(&id, |o| o.progress = p));
                let p = shop::fetch(&app.http, &themes, &offer, progress)?;
                // So that the window need not read the file for its name.
                pack::installed(&themes);
                Ok(p.name)
            },
            move |ui, got: Result<String>| {
                ui.show_offer(&id, |o| o.have = if got.is_ok() { Have::Yes } else { had });
                let goes_on = goes.on(ui.chosen.get(), &ui.app.settings.lock().unwrap().theme);
                match got {
                    Ok(name) if goes_on => ui.wear(name),
                    Ok(_) => ui.theme_changed(&id),
                    Err(e) => {
                        log::line(&format!("no theme {id}: {e:?}"));
                        if missing {
                            ui.not_fetched(&name);
                        } else {
                            ui.app.player.say(&format!("“{name}” was not fetched. {e}"));
                        }
                    }
                }
            },
        );
    }

    /// Removes an installed theme. If it is on, the default one goes on first.
    fn remove_theme(self: &Rc<Self>, id: &str) {
        if self.wears(id) {
            self.wear(String::new());
        }
        let (app, id) = (self.app.clone(), id.to_string());
        let gone = id.clone();
        spawn(
            move || pack::remove(&app.paths.themes(), &gone),
            move |ui, r| {
                match r {
                    // Pressed twice.
                    Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return ui.app.player.say(&format!("The theme was not removed. {e}")),
                    Ok(()) => {}
                }
                if ui.shop.borrow().iter().any(|o| o.id == id) {
                    ui.show_offer(&id, |o| o.have = Have::No);
                } else if let Some(i) = ui.offers.iter().position(|o| o.id == id) {
                    ui.offers.remove(i);
                    if *ui.offer_keys.borrow() == id {
                        ui.leave_offers();
                    }
                }
                ui.theme_changed(&id);
            },
        );
    }

    /// An installed theme has another file, or none any more.
    fn theme_changed(self: &Rc<Self>, id: &str) {
        self.show_choices();
        // Somebody's own theme may have its scene.
        if self.dress.borrow().own.scene == id {
            self.dress();
        }
    }

    fn edit_theme(&self) {
        let name = self.app.settings.lock().unwrap().theme.clone();
        self.start("notepad.exe", Ok(theme::file(&self.app.paths.themes(), &name)));
    }

    fn start(&self, program: &str, with: std::io::Result<std::path::PathBuf>) {
        if let Err(e) = with.and_then(|w| std::process::Command::new(program).arg(w).spawn()) {
            self.app.player.say(&format!("{program} did not start: {e}"));
        }
    }

    /// Lets the window take on the colour of the cover that plays, at once or gliding.
    fn recolor(self: &Rc<Self>, at_once: bool) {
        let url = Now::get(&self.window).get_thumb();
        let mut d = self.dress.borrow_mut();
        // Until a new cover is there the colour of the last one stays.
        d.tone = self.images.borrow().tone(&url).unwrap_or(d.tone);
        let to = d.tone.map_or_else(|| d.own.clone(), |t| tone::tinted(&d.own, t));
        if to == d.to && !at_once {
            return;
        }
        let glides = !at_once && d.own.motion > 0.0;
        let was = d.way();
        d.from = d.shown.clone();
        d.to = to;
        d.began = glides.then(Instant::now);
        // Until the ground has the new colour it goes on to the last one from where it is.
        if let Some(p) = self.passing.borrow_mut().as_mut().filter(|_| glides) {
            (p.from, p.since) = (p.at(was), 0.0);
        }
        drop(d);
        self.color();
        self.paint();
        self.paint_float();
        if glides {
            let me = Rc::downgrade(self);
            self.glide.start(TimerMode::Repeated, Duration::from_millis(16), move || {
                me.upgrade().into_iter().for_each(|ui| ui.color())
            });
        }
    }

    /// Paints the window as far as the glide has come.
    fn color(&self) {
        let mut d = self.dress.borrow_mut();
        let way = d.way();
        if way == 1.0 {
            d.began = None;
            self.glide.stop();
        }
        d.shown = tone::between(&d.from, &d.to, way);
        let t = &d.shown;
        put_colors(&Look::get(&self.window), t);
        if let Some(f) = &*self.floating.borrow() {
            put_colors(&f.global::<Look>(), t);
        }
        shell::title_bar(self.window.window(), t.background, t.text);
        if let Some(mut p) = self.passing.take() {
            if let Some(now) = p.step(way) {
                self.show_ground(now);
            }
            *self.passing.borrow_mut() = (way < 1.0).then_some(p);
        }
    }

    fn sizes(&self) -> Sizes {
        let d = self.dress.borrow();
        let t = &d.own;
        let heading = t.title_size * 0.85 + 40.0;
        // Title and subtitle under the cover, and room to the next row.
        let cards = t.card_size + t.text_size * 2.7 + 36.0;
        Sizes {
            track: t.row_height,
            heading,
            cards,
            strip: heading + cards,
            columns: (((self.room.get().0 + GAP) / (t.card_size + GAP)) as usize).max(1),
        }
    }

    /// Tells the window that another page opened, and where it comes from.
    fn turn(&self, from: Option<Place>, back: bool) {
        let to = self.views.borrow().now().place.clone();
        let Some(from) = from.filter(|f| *f != to) else { return };
        let p = Page::get(&self.window);
        let (x, y) = Place::side(&from, &to, back);
        p.set_from_x(x);
        p.set_from_y(y);
        p.set_visit(p.get_visit().wrapping_add(1));
    }

    fn go(self: &Rc<Self>, place: Place) {
        let from = self.views.borrow().get().map(|v| v.place.clone());
        let new = self.views.borrow_mut().go(place.clone());
        let keeps = if place == Place::History { HISTORY_KEEPS } else { HOME_KEEPS };
        let old = self.views.borrow().now().loaded_at.is_none_or(|t| t.elapsed() > keeps);
        let failed = matches!(self.views.borrow().now().state, State::Failed { .. });
        if new || failed || (matches!(place, Place::Home | Place::History) && old) || place.is_ours() {
            self.load();
        } else {
            self.show_page();
        }
        self.turn(from, false);
        self.show_query();
        if place == Place::Search { self.window.invoke_focus_search() } else { self.window.invoke_take_keys() }
    }

    /// Only when a page opens: an answer that arrives must leave alone what is being typed.
    fn show_query(&self) {
        Page::get(&self.window).set_query(self.views.borrow().now().query.as_str().into());
    }

    fn back(self: &Rc<Self>) {
        let from = self.views.borrow().now().place.clone();
        if self.views.borrow_mut().back() {
            let ours = self.views.borrow().now().place.is_ours();
            if ours {
                self.load()
            } else {
                self.show_page()
            }
            self.turn(Some(from), true);
            self.show_query();
            self.window.invoke_take_keys();
        }
    }

    fn search(self: &Rc<Self>, query: &str) {
        let asks = self.views.borrow_mut().asks(query);
        if asks {
            self.load();
        }
    }

    /// Confirms something for a moment.
    fn tell(&self, what: &str) {
        self.app.player.say(what);
        let (player, what) = (self.app.player.clone(), what.to_string());
        Timer::single_shot(TOLD, move || {
            if player.snapshot().message == what {
                player.dismiss();
            }
        });
    }

    /// Asks for what the page that shows needs.
    fn load(self: &Rc<Self>) {
        let (place, query, filter) = {
            let v = self.views.borrow();
            (v.now().place.clone(), v.now().query.clone(), v.now().filter)
        };
        let app = self.app.clone();
        let ask: Box<dyn FnOnce() -> Result<Loaded> + Send> = match place {
            Place::Home => Box::new(move || {
                let (shelves, playlists) = std::thread::scope(|s| {
                    let ask = || app.catalog.library(LibraryList::Playlists);
                    let playlists = app.account.signed_in().then(|| s.spawn(ask));
                    (app.catalog.home(), playlists.and_then(|p| p.join().ok()))
                });
                let playlists = playlists.and_then(|p| {
                    p.inspect_err(|e| app.player.say(&format!("Your playlists could not be loaded: {e}"))).ok()
                });
                Ok(Loaded { blocks: home(shelves?, playlists), ..Loaded::default() })
            }),
            Place::Section(shelf) => Box::new(move || {
                let page = shelf.more.as_ref().map_or(Ok(vec![]), |m| app.catalog.all_of(m));
                let page = page.or_else(|e| if e.retryable() { Err(e) } else { Ok(vec![]) })?;
                Ok(Loaded { title: shelf.title.clone(), blocks: section(*shelf, page), ..Loaded::default() })
            }),
            Place::History => Box::new(move || {
                if !app.account.signed_in() {
                    return Err(Error::SignedOut);
                }
                Ok(Loaded { blocks: blocks(app.catalog.history()?), ..Loaded::default() })
            }),
            Place::Search if query.is_empty() => {
                // An answer still on its way is for words that are gone.
                self.views.borrow_mut().begin();
                self.views.borrow_mut().now_mut().state = State::Blank;
                return self.show_page();
            }
            Place::Search => Box::new(move || {
                let items = app.catalog.search(&query, filter)?;
                let shelf = crate::model::Shelf { items, ..Default::default() };
                Ok(Loaded { blocks: blocks(vec![shelf]), ..Loaded::default() })
            }),
            Place::Page(kind, id) => Box::new(move || {
                let p = app.catalog.open(kind, &id)?;
                let mut all = vec![];
                if !p.tracks.is_empty() {
                    all.push(Block { title: String::new(), items: Items::Tracks(p.tracks), more: None });
                }
                all.extend(blocks(p.shelves));
                Ok(Loaded {
                    title: p.title,
                    subtitle: p.subtitle,
                    thumb: p.thumb,
                    blocks: all,
                    more: p.more,
                    own: p.own,
                })
            }),
            Place::Queue => {
                let tracks = self.app.player.queue();
                let blocks = if tracks.is_empty() {
                    vec![]
                } else {
                    vec![Block { title: String::new(), items: Items::Tracks(tracks), more: None }]
                };
                let mut v = self.views.borrow_mut();
                let scroll = v.now().scroll;
                let ticket = v.begin();
                v.finish(ticket, Ok(Loaded { blocks, ..Loaded::default() }));
                v.now_mut().scroll = scroll;
                drop(v);
                return self.show_page();
            }
            Place::Library => return self.load_library(),
            Place::Settings => {
                self.offer_keys.take();
                self.show_page();
                if !self.listed.replace(true) && self.shop.borrow().is_empty() {
                    self.list_themes(None);
                }
                return self.show_settings(true);
            }
            Place::NowPlaying => {
                self.show_page();
                self.words_of.borrow_mut().clear();
                return self.load_words();
            }
        };
        let ticket = self.views.borrow_mut().begin();
        self.show_page();
        spawn(ask, move |ui, r| {
            if let Err(e) = &r {
                log::line(&format!("page not loaded: {e:?}"));
            }
            if let Some(l) = r.as_ref().ok().filter(|_| ui.views.borrow_mut().holder(ticket).is_some()) {
                ui.likes.borrow_mut().learn_from(l.blocks.iter().flat_map(|b| b.tracks()));
            }
            if ui.views.borrow_mut().finish(ticket, r) {
                ui.show_page();
            }
            ui.load_more(ticket, MAX_MORE);
        });
    }

    /// What is on this computer shows at once; what YouTube keeps comes after.
    fn load_library(self: &Rc<Self>) {
        let who = self.app.account.profile();
        let coming: Vec<Track> = self.downloads.borrow().iter().map(|d| d.track.clone()).collect();
        let mut blocks = library_sections(who.is_some(), &self.app.cache.entries(), &coming);
        let ask = {
            let mut views = self.views.borrow_mut();
            let v = views.now_mut();
            let since = v.loaded_at.filter(|t| t.elapsed() < HOME_KEEPS);
            if who.is_some() && v.blocks.len() == blocks.len() {
                blocks.splice(THEIRS, v.blocks.drain(THEIRS));
            }
            let scroll = v.scroll;
            let ticket = views.begin();
            views.finish(ticket, Ok(Loaded { blocks, ..Loaded::default() }));
            let v = views.now_mut();
            v.scroll = scroll;
            if since.is_some() {
                v.loaded_at = since;
            }
            who.is_some() && since.is_none()
        };
        self.show_page();
        if !ask {
            return;
        }
        for (i, list) in [LibraryList::Playlists, LibraryList::Albums, LibraryList::Artists].into_iter().enumerate() {
            let (app, who) = (self.app.clone(), who.clone());
            spawn(
                move || app.catalog.library(list),
                move |ui, r| {
                    let mut views = ui.views.borrow_mut();
                    // Not another account's.
                    let Some(v) = views.find(&Place::Library).filter(|_| ui.app.account.profile() == who) else {
                        return;
                    };
                    match (r, v.blocks.get_mut(THEIRS.start + i)) {
                        (Ok(cards), Some(Block { items: Items::Cards(c), .. })) => {
                            // Liked songs stay in front of the playlists.
                            c.retain(|c| c.id == "LM");
                            c.extend(cards);
                        }
                        (Err(e), _) => {
                            v.loaded_at = None;
                            ui.app.player.say(&format!("Your library is not complete: {e}"));
                        }
                        _ => {}
                    }
                    let shows = views.now().place == Place::Library;
                    drop(views);
                    if shows {
                        ui.show_page();
                    }
                },
            );
        }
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
                ui.likes.borrow_mut().learn_from(tracks.iter());
                v.more = more;
                // Whoever pressed Play all meant these, too.
                if v.queued.is_some_and(|q| q == ui.app.player.snapshot().queue_version) && !tracks.is_empty() {
                    ui.app.player.with_queue(|q| q.more(tracks));
                    v.queued = Some(ui.app.player.snapshot().queue_version);
                }
                drop(views);
                ui.lay_out();
                ui.load_more(ticket, left - 1);
            },
        );
    }

    fn show_page(self: &Rc<Self>) {
        let p = Page::get(&self.window);
        let views = self.views.borrow();
        let v = views.now();
        p.set_nav(match v.place {
            Place::Home => Nav::Home,
            Place::Search => Nav::Search,
            Place::Library => Nav::Library,
            Place::History => Nav::History,
            Place::Queue => Nav::Queue,
            Place::NowPlaying => Nav::NowPlaying,
            Place::Settings => Nav::Settings,
            Place::Page(..) => Nav::Page,
            Place::Section(_) => Nav::Section,
        });
        let title = if let Place::Section(s) = &v.place { &s.title } else { &v.title };
        p.set_title(title.as_str().into());
        p.set_subtitle(v.subtitle.as_str().into());
        p.set_thumb(v.thumb.as_str().into());
        p.set_can_go_back(views.can_go_back());
        if v.place == Place::Search {
            p.set_filter(Filter::ALL.iter().position(|f| *f == v.filter).unwrap_or(0) as i32);
        }
        p.set_has_tracks(v.blocks.iter().any(|b| !b.tracks().is_empty()));
        p.set_nothing(match (&v.place, v.blocks.iter().all(Block::is_empty)) {
            (_, false) => SharedString::new(),
            (Place::Search, _) => format!("No results for “{}”.", v.query).into(),
            (Place::Queue, _) => "The queue is empty. Play a song and what follows it shows up here.".into(),
            (Place::Library, _) => "Songs you play or download show up here.".into(),
            (Place::History, _) => HISTORY_EMPTY.into(),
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
        self.keep_beat(&self.app.player.snapshot());
        self.mist();
        self.lay_out();
    }

    /// Finds anew where the rows of the page lie.
    fn lay_out(&self) {
        let (layout, scroll) = {
            let views = self.views.borrow();
            let Some(v) = views.get() else { return };
            (Layout::new(&v.blocks, self.room.get().1, &self.sizes()), v.scroll)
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
        let sizes = self.sizes();
        let row = |i: usize| {
            let (y, r) = &layout.rows[i];
            Row { y: *y, height: sizes.of(r), ..self.row(v, r) }
        };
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
        let there = |y: f32| layout.rows[want.clone()].iter().any(|(at, _)| *at == y);
        if self.focused.get().is_some_and(|y| all || !there(y)) {
            self.focused.set(None);
            self.window.invoke_take_keys();
        }
    }

    /// Brings another cover of a strip to its left edge.
    fn slide(&self, block: usize, to: usize) {
        use slint::Model;
        let columns = self.sizes().columns;
        let mut views = self.views.borrow_mut();
        let Some(Block { items: Items::Strip(s), .. }) = views.now_mut().blocks.get_mut(block) else { return };
        s.slide(to, columns);
        let is_it = |r: &Row| r.kind == RowKind::Strip && r.block == block as i32;
        let Some((i, mut row)) = self.rows.iter().enumerate().find(|(_, r)| is_it(r)) else { return };
        // The covers stay the same ones, so that they glide and keep the keyboard.
        for (n, card) in strip_cards(s, columns).map(|c| self.loved(c)).enumerate() {
            if row.cards.row_data(n).is_some_and(|c| c != card) {
                row.cards.set_row_data(n, card);
            }
        }
        row.first = s.first as i32;
        self.rows.set_row_data(i, row);
    }

    /// The card with what the account thinks of its song.
    fn loved(&self, c: CardData) -> CardData {
        CardData { heart: self.likes.borrow().has(&c.id), ..c }
    }

    fn row(&self, v: &views::View, r: &RowRef) -> Row {
        match r {
            RowRef::Heading(b) => {
                let more = v.blocks[*b].more.is_some();
                let title = v.blocks[*b].title.as_str().into();
                Row { kind: RowKind::Heading, block: *b as i32, title, more, ..Row::default() }
            }
            RowRef::Track(b, i) => {
                let t = &v.blocks[*b].tracks()[*i];
                let (saved, progress) = self.saved(&t.video_id);
                let time = if t.duration_s > 0 { format_time(t.duration_s as f64) } else { String::new() };
                Row {
                    kind: RowKind::Track,
                    block: *b as i32,
                    index: *i as i32,
                    id: t.video_id.as_str().into(),
                    title: t.title.as_str().into(),
                    artist: with_plays(t, " · "),
                    album: t.album.as_str().into(),
                    time: time.into(),
                    thumb: t.thumb.as_str().into(),
                    explicit: t.explicit,
                    saved,
                    progress,
                    has_artist: t.artist_id.is_some(),
                    has_album: t.album_id.is_some(),
                    heart: self.likes.borrow().has(&t.video_id),
                    ours: v.own && !t.entry.is_empty(),
                    ..Row::default()
                }
            }
            RowRef::Cards(b, range) => {
                let cards: Vec<_> = match &v.blocks[*b].items {
                    Items::Cards(c) => c[range.clone()].iter().map(card).collect(),
                    Items::Strip(s) => s.items[range.clone()].iter().map(|i| self.loved(cover(i))).collect(),
                    Items::Tracks(_) => return Row::default(),
                };
                Row {
                    kind: RowKind::Cards,
                    block: *b as i32,
                    index: range.start as i32,
                    cards: ModelRc::new(VecModel::from(cards)),
                    ..Row::default()
                }
            }
            RowRef::Strip(b) => {
                let Items::Strip(s) = &v.blocks[*b].items else { return Row::default() };
                let columns = self.sizes().columns;
                Row {
                    kind: RowKind::Strip,
                    block: *b as i32,
                    title: v.blocks[*b].title.as_str().into(),
                    artist: s.who.as_str().into(),
                    thumb: s.face.as_str().into(),
                    first: s.first.min(s.items.len().saturating_sub(columns)) as i32,
                    fits: columns as i32,
                    more: v.blocks[*b].more.as_ref().is_some_and(|m| m.more.is_some() || s.items.len() > columns),
                    cards: ModelRc::new(VecModel::from_iter(strip_cards(s, columns).map(|c| self.loved(c)))),
                    ..Row::default()
                }
            }
        }
    }

    fn act(self: &Rc<Self>, what: Do, block: usize, index: usize) {
        let (track, index, all, in_queue, searched) = {
            let views = self.views.borrow();
            let Some(b) = views.now().blocks.get(block) else { return };
            let (all, index) = match &b.items {
                Items::Strip(s) => s.tracks(index).unwrap_or_default(),
                _ => (b.tracks().to_vec(), index),
            };
            let Some(t) = all.get(index) else { return };
            let place = &views.now().place;
            (t.clone(), index, all, *place == Place::Queue, *place == Place::Search)
        };
        let player = &self.app.player;
        match what {
            Do::Play if in_queue => player.jump(index),
            // The other results are not what somebody searched for: songs like this one follow.
            Do::Play if searched && self.app.settings.lock().unwrap().endless => player.play_all(vec![track], 0),
            Do::Radio => self.start_radio(track),
            Do::Play => {
                player.play_all(all, index);
                self.queued_here();
            }
            Do::PlayNext => {
                let told = format!("“{}” plays next.", track.title);
                player.with_queue(|q| q.play_next(track));
                self.tell(&told);
            }
            Do::Append => {
                let told = format!("“{}” is at the end of the queue.", track.title);
                player.with_queue(|q| q.append(vec![track]));
                self.tell(&told);
            }
            Do::Remove => player.with_queue(|q| q.remove(index)),
            Do::Artist => track.artist_id.into_iter().for_each(|id| self.go(Place::Page(CardKind::Artist, id))),
            Do::Album => track.album_id.into_iter().for_each(|id| self.go(Place::Page(CardKind::Album, id))),
            Do::Like | Do::Unlike => {
                let on = what == Do::Like;
                let told = if on { "is in your liked songs now" } else { "is not in your liked songs any more" };
                let told = format!("“{}” {told}.", track.title);
                if self.like(track, on) {
                    self.tell(&told);
                }
            }
            Do::ToPlaylist => self.choose_list(track),
            Do::TakeOut => self.take_out(track),
            Do::Download => self.download(track),
            Do::Forget => {
                self.downloads.borrow_mut().retain(|d| d.track.video_id != track.video_id);
                if let Err(e) = self.app.cache.remove(&track.video_id) {
                    player.say(&e.to_string());
                }
                self.files_changed();
            }
        }
    }

    /// Plays a song, and then those like it. One that plays already goes on.
    fn start_radio(self: &Rc<Self>, t: Track) {
        let player = &self.app.player;
        let now = player.snapshot();
        if now.playing && now.track.is_some_and(|n| n.video_id == t.video_id) {
            player.with_queue(|q| q.set(vec![t.clone()], 0));
        } else {
            player.play_all(vec![t.clone()], 0);
        }
        // After the change, which takes older messages away.
        self.tell(&format!("Songs like “{}” follow.", t.title));
        self.ask_radio(t, true);
    }

    /// Gets songs like the last of the queue while that plays.
    fn keep_going(self: &Rc<Self>, s: &Snapshot) {
        let Some(t) = s.track.as_ref().filter(|_| s.last && s.playing && !s.live) else { return };
        let asked = matches!(&*self.radio.borrow(), (version, again) if *version == s.queue_version
            && again.is_none_or(|at| Instant::now() < at));
        if !asked && self.app.settings.lock().unwrap().endless {
            self.ask_radio(t.clone(), false);
        }
    }

    /// Puts songs like `t` behind it. `wanted`: somebody waits for them.
    fn ask_radio(self: &Rc<Self>, t: Track, wanted: bool) {
        const AGAIN: Duration = Duration::from_secs(30);
        let version = self.app.player.snapshot().queue_version;
        *self.radio.borrow_mut() = (version, None);
        let (app, id) = (self.app.clone(), t.video_id.clone());
        spawn(
            move || app.catalog.radio(&id),
            move |ui, r| {
                match r {
                    Ok(tracks) if !tracks.is_empty() => return ui.app.player.follow(&t.video_id, tracks),
                    Ok(_) => log::line(&format!("{}: no radio", t.video_id)),
                    Err(e) => {
                        log::line(&format!("{}: no radio: {e}", t.video_id));
                        let mut asked = ui.radio.borrow_mut();
                        if asked.0 == version {
                            asked.1 = Some(Instant::now() + AGAIN);
                        }
                    }
                }
                if wanted && ui.app.player.snapshot().queue_version == version {
                    ui.app.player.say(&format!("No songs like “{}” were found.", t.title));
                }
            },
        );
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

    fn saved(&self, id: &str) -> (Saved, f32) {
        match self.downloads.borrow().iter().find(|d| d.track.video_id == id) {
            Some(d) if d.failed => (Saved::Failed, 0.0),
            Some(d) => (Saved::Coming, d.progress),
            None if self.app.cache.is_pinned(id) => (Saved::Yes, 1.0),
            None => (Saved::No, 0.0),
        }
    }

    // shortcut: a download that is not finished when the app quits is not taken up again, until
    // the index also keeps unfinished ones.
    fn download(self: &Rc<Self>, t: Track) {
        {
            let mut all = self.downloads.borrow_mut();
            if all.iter().any(|d| d.track.video_id == t.video_id && !d.failed) {
                return;
            }
            all.retain(|d| d.track.video_id != t.video_id);
            all.push(Coming { track: t.clone(), progress: 0.0, failed: false });
        }
        self.files_changed();
        let app = self.app.clone();
        let track = t.clone();
        spawn(
            move || follow(&app, &track),
            move |ui, r| {
                {
                    let mut all = ui.downloads.borrow_mut();
                    match all.iter_mut().find(|d| d.track.video_id == t.video_id) {
                        Some(d) if r.is_err() => d.failed = true,
                        _ => all.retain(|d| d.track.video_id != t.video_id),
                    }
                }
                match r {
                    Err(Error::Cancelled) | Ok(()) => {}
                    Err(e) => ui.app.player.say(&format!("“{}” was not downloaded: {e}", t.title)),
                }
                ui.files_changed();
            },
        );
    }

    fn progressed(&self, id: &str, progress: f32) {
        use slint::Model;
        let mut all = self.downloads.borrow_mut();
        let Some(d) = all.iter_mut().find(|d| d.track.video_id == id) else { return };
        d.progress = progress;
        for (i, mut row) in self.rows.iter().enumerate().filter(|(_, r)| r.id == id) {
            row.progress = progress;
            self.rows.set_row_data(i, row);
        }
    }

    /// Downloads began, ended or went.
    fn files_changed(self: &Rc<Self>) {
        let library = self.views.borrow().now().place == Place::Library;
        if library { self.load_library() } else { self.show_rows(true) }
    }

    fn restart(&self) {
        match shell::start_again() {
            Ok(()) => drop(slint::quit_event_loop()),
            Err(e) => self.app.player.say(&format!("Nadavoria did not start again: {e}")),
        }
    }

    /// Asks for a newer version, and offers one once. Without `asked`, trouble goes to the log only.
    fn look_for_update(self: &Rc<Self>, asked: bool) {
        let u = Update::get(&self.window);
        if u.get_asking() || u.get_loading() || !asked && !self.app.settings.lock().unwrap().look_for_updates {
            return;
        }
        u.set_asking(true);
        if asked {
            u.set_note("Asking…".into());
        }
        let app = self.app.clone();
        spawn(
            move || update::newer(&app.http),
            move |ui, found| {
                let u = Update::get(&ui.window);
                u.set_asking(false);
                u.set_failed(false);
                let note = match found {
                    Ok(Some(r)) => {
                        if ui.release.borrow().as_ref() != Some(&r) {
                            u.set_version(r.version.as_str().into());
                            u.set_offered(!asked);
                            *ui.release.borrow_mut() = Some(r);
                        }
                        ""
                    }
                    Ok(None) => "This is the newest version.",
                    Err(e) => {
                        log::line(&format!("no word of updates: {e:?}"));
                        "GitHub did not answer. Try again later."
                    }
                };
                u.set_note(if asked { note.into() } else { SharedString::new() });
            },
        );
    }

    /// Puts the newer version in place and starts it.
    fn update(self: &Rc<Self>) {
        let u = Update::get(&self.window);
        let Some(r) = self.release.borrow().clone().filter(|_| !u.get_loading()) else { return };
        u.set_loading(true);
        u.set_failed(false);
        u.set_note(SharedString::new());
        u.set_progress(0.0);
        let app = self.app.clone();
        let progress = percents(|ui, p| Update::get(&ui.window).set_progress(p));
        spawn(
            move || update::install(&app.http, &r, progress),
            |ui, done| {
                let u = Update::get(&ui.window);
                u.set_loading(false);
                let Err(e) = done else { return ui.restart() };
                log::line(&format!("not updated: {e:?}"));
                u.set_failed(true);
                let note = match e {
                    Error::Io(e) => format!("The program could not be replaced ({e}). Get it from “What’s new”."),
                    Error::Http(code) => format!("GitHub answered HTTP {code}. Try again later."),
                    e => e.to_string(),
                };
                u.set_note(note.into());
            },
        );
    }

    fn change(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.app.settings.lock().unwrap();
        f(&mut s);
        if let Err(e) = write_json(&self.app.paths.settings(), &*s) {
            self.app.player.say(&format!("The settings were not saved: {e}"));
        }
        drop(s);
        self.show_choices();
    }

    fn tidy(self: &Rc<Self>, work: impl FnOnce(&Cache) -> Result<()> + Send + 'static) {
        let app = self.app.clone();
        spawn(
            move || work(&app.cache),
            |ui, r| {
                if let Err(e) = r {
                    ui.app.player.say(&e.to_string());
                }
                ui.show_choices();
            },
        );
    }

    fn keep_songs_in(&self, folder: Option<std::path::PathBuf>) {
        self.change(|s| s.cache_dir = folder);
        self.show_folder();
        Prefs::get(&self.window).set_restart(true);
    }

    fn show_folder(&self) {
        let p = Prefs::get(&self.window);
        let own = self.app.settings.lock().unwrap().cache_dir.clone();
        p.set_own_folder(own.is_some());
        p.set_folder(own.as_ref().unwrap_or(&self.app.paths.cache).display().to_string().into());
    }

    fn show_choices(&self) {
        let p = Prefs::get(&self.window);
        let s = self.app.settings.lock().unwrap();
        p.set_theme(s.theme.as_str().into());
        let folder = self.app.paths.themes();
        p.set_own_theme(theme::is_file(&folder, &s.theme) && !theme::missing(&s.theme, &folder));
        let looks: Vec<_> = std::iter::once(String::new())
            .chain(theme::names(&folder))
            .map(|name| {
                let t = theme::load(&folder, &name).0;
                let c = |[r, g, b, a]: theme::Rgba| slint::Color::from_argb_u8(a, r, g, b);
                crate::Look {
                    shown: if name.is_empty() { theme::BUILT_IN.into() } else { name.as_str().into() },
                    name: name.into(),
                    ground: c(t.background),
                    end: c(t.background_end),
                    surface: c(t.surface),
                    text: c(t.text),
                    accent: c(t.accent),
                }
            })
            .collect();
        // The same ones again would take the keyboard from the one just chosen.
        if !p.get_themes().iter().eq(looks.iter().cloned()) {
            p.set_themes(ModelRc::new(VecModel::from(looks)));
        }
        p.set_data_saver(s.quality == Quality::DataSaver);
        p.set_close_to_tray(s.close_to_tray);
        p.set_endless(s.endless);
        p.set_discord(s.discord);
        p.set_look_for_updates(s.look_for_updates);
        p.set_limit_mb(s.cache_limit_mb as i32);
        p.set_used(format_size(self.app.cache.used()).into());
    }

    fn show_settings(self: &Rc<Self>, ask: bool) {
        self.show_choices();
        let p = Prefs::get(&self.window);
        p.set_version(env!("CARGO_PKG_VERSION").into());
        self.show_folder();
        let proxy = SharedString::from(self.app.settings.lock().unwrap().proxy.as_str());
        p.set_proxy(proxy.clone());
        p.set_proxy_kept(proxy);
        let who = self.app.account.profile();
        p.set_signed_in(who.is_some());
        let who = who.unwrap_or_default();
        p.set_initial(who.name.chars().next().unwrap_or('N').to_uppercase().to_string().into());
        p.set_name(if who.name.is_empty() { "Signed in".into() } else { who.name.as_str().into() });
        p.set_handle(who.handle.as_str().into());
        p.set_account(who.index as i32);
        let all = self.accounts.borrow();
        let row = |a: &Profile| Who { index: a.index as i32, name: a.name.as_str().into() };
        p.set_accounts(ModelRc::new(VecModel::from_iter(all.iter().map(row))));
        if !(ask && self.app.account.signed_in()) {
            return;
        }
        let known = !all.is_empty();
        let app = self.app.clone();
        spawn(
            move || (app.account.status(), if known { None } else { app.account.accounts().ok() }),
            |ui, (status, accounts)| {
                if !ui.app.account.signed_in() {
                    return;
                }
                if let Some(a) = accounts {
                    *ui.accounts.borrow_mut() = a;
                }
                let refused = matches!(&status, Ok(s) if !s.session_valid);
                Prefs::get(&ui.window).set_refused(refused);
                if refused {
                    ui.accounts.borrow_mut().clear();
                }
                let note = match status {
                    Ok(s) if !s.session_valid => Error::SessionRejected.to_string(),
                    Ok(s) if !s.watch_history => HISTORY_OFF.into(),
                    Ok(_) => String::new(),
                    Err(e) => e.to_string(),
                };
                Prefs::get(&ui.window).set_account_note(note.into());
                ui.show_settings(false);
            },
        );
    }

    /// Signs in, out or over.
    fn account(self: &Rc<Self>, work: impl FnOnce(&Account) -> Result<()> + Send + 'static) {
        let p = Prefs::get(&self.window);
        if p.get_busy() {
            return;
        }
        p.set_busy(true);
        p.set_account_note(SharedString::new());
        let app = self.app.clone();
        spawn(
            move || work(&app.account),
            |ui, r| {
                let p = Prefs::get(&ui.window);
                p.set_busy(false);
                match r {
                    Ok(()) => {
                        p.set_refused(false);
                        if !ui.app.account.signed_in() {
                            ui.accounts.borrow_mut().clear();
                        }
                        ui.likes.take();
                        ui.learn_likes();
                        ui.close_lists();
                        Prefs::get(&ui.window).set_signed_in(ui.app.account.signed_in());
                        ui.show_heart(&ui.app.player.snapshot().track.map(|t| t.video_id).unwrap_or_default());
                        let here = ui.views.borrow().now().place.clone();
                        ui.views.borrow_mut().forget();
                        if here == Place::Settings {
                            ui.show_page();
                        } else {
                            ui.load();
                        }
                    }
                    Err(Error::Cancelled) => {}
                    Err(e) => p.set_account_note(e.to_string().into()),
                }
                ui.show_settings(true);
            },
        );
    }

    /// Finds the lyrics of the track that plays, once somebody looks.
    fn load_words(self: &Rc<Self>) {
        let now = self.app.player.snapshot();
        let mut t = now.track.unwrap_or_default();
        if t.duration_s == 0 {
            t.duration_s = now.duration_s as u32;
        }
        *self.words_of.borrow_mut() = t.video_id.clone();
        if t.video_id.is_empty() {
            return self.show_words(None, "Play a track to see its lyrics.", false);
        }
        let known = self.words.borrow().iter().find(|(id, _)| *id == t.video_id).map(|(_, l)| l.clone());
        if let Some(l) = known {
            return self.show_words(l.as_ref(), NO_WORDS, false);
        }
        self.show_words(None, "Looking for lyrics…", false);
        let (app, id) = (self.app.clone(), t.video_id.clone());
        spawn(
            move || lyrics::fetch(&app.yt, &t),
            move |ui, r| {
                let shows = *ui.words_of.borrow() == id;
                match r {
                    Ok(l) => {
                        if shows {
                            ui.show_words(l.as_ref(), NO_WORDS, false);
                        }
                        let mut all = ui.words.borrow_mut();
                        all.retain(|(i, _)| *i != id);
                        if all.len() == MAX_WORDS {
                            all.remove(0);
                        }
                        all.push((id, l));
                    }
                    Err(e) => {
                        log::line(&format!("no lyrics: {e:?}"));
                        if shows {
                            ui.show_words(None, &format!("The lyrics could not be loaded. {e}"), true);
                        }
                    }
                }
            },
        );
    }

    // shortcut: every line becomes an element at once, fine for songs; long captions of a talk
    // would want the rows of `Layout`.
    fn show_words(self: &Rc<Self>, l: Option<&Lyrics>, note: &str, retry: bool) {
        let w = Words::get(&self.window);
        let synced = l.filter(|l| l.synced);
        let length = (Now::get(&self.window).get_duration() * 1000.0) as u32;
        let parts = synced.map_or(vec![], |l| lyrics::stage(&l.lines, length));
        let part =
            |p: &Part| WordLine { at: p.at_ms as f32 / 1000.0, text: p.text.as_str().into(), ..WordLine::default() };
        let line = |l: &lyrics::Line| WordLine { text: l.text.as_str().into(), ..WordLine::default() };
        let lines: Vec<WordLine> = match l {
            Some(l) if !l.synced => l.lines.iter().map(line).collect(),
            _ => parts.iter().map(part).collect(),
        };
        *self.parts.borrow_mut() = parts;
        w.set_active(-1);
        w.set_lines(ModelRc::new(VecModel::from(lines)));
        w.set_synced(synced.is_some());
        w.set_source(l.map_or("", |l| l.source).into());
        w.set_page(l.and_then(|l| l.page.as_deref()).unwrap_or_default().into());
        let (by, page) = l.and_then(|l| l.by.as_ref()).map_or(("", ""), |c| (&c.name, &c.url));
        w.set_by(by.into());
        w.set_by_page(page.into());
        w.set_note(if l.is_some() { "" } else { note }.into());
        w.set_can_retry(retry);
        w.set_shift(self.shift_ms() as f32 / 1000.0);
        self.romanize();
        self.float_words();
        self.keep_beat(&self.app.player.snapshot());
    }

    /// Has the lyrics that show read in Latin letters if they are Japanese, or takes that away.
    fn romanize(self: &Rc<Self>) {
        let w = Words::get(&self.window);
        let texts: Vec<String> = w.get_lines().iter().map(|l| l.text.into()).collect();
        let japanese = romaji::is_japanese(texts.iter().map(String::as_str));
        let on = self.app.settings.lock().unwrap().romaji;
        w.set_japanese(japanese);
        w.set_romaji(on);
        if !(japanese && on) {
            return put_romaji(&w.get_lines(), &HashMap::new());
        }
        w.set_romaji_loads(!self.app.paths.dictionary().is_dir());
        let (app, reader, id) = (self.app.clone(), self.reader.clone(), self.words_of.borrow().clone());
        let read = move || -> Result<HashMap<String, String>> {
            let mut reader = reader.lock().unwrap();
            if reader.is_none() {
                *reader = Some(Reader::open(&app.http, &app.paths.dictionary())?);
            }
            let read = |t: String| reader.as_ref().map(|r| (t.clone(), r.read(&t)));
            Ok(texts.into_iter().filter_map(read).collect())
        };
        spawn(read, move |ui, r| {
            let w = Words::get(&ui.window);
            w.set_romaji_loads(false);
            match r {
                Ok(read) => {
                    if *ui.words_of.borrow() == id && w.get_romaji() {
                        put_romaji(&w.get_lines(), &read);
                    }
                }
                Err(e) => {
                    log::line(&format!("no Japanese dictionary: {e:?}"));
                    ui.app.player.say(&format!("The Japanese dictionary could not be loaded. {e}"));
                    ui.change(|s| s.romaji = false);
                    ui.romanize();
                }
            }
        });
    }

    /// By how much the lyrics that show come later than written.
    fn shift_ms(&self) -> i32 {
        let shifts = &self.app.settings.lock().unwrap().lyrics_shift;
        shifts.get(&*self.words_of.borrow()).copied().unwrap_or(0)
    }

    fn shift_lyrics(&self, by_ms: i32) {
        let id = self.words_of.borrow().clone();
        self.change(|s| s.shift_lyrics(&id, by_ms));
        Words::get(&self.window).set_shift(self.shift_ms() as f32 / 1000.0);
        self.show_active(self.told.get().0);
    }

    fn show_active(&self, position_s: f64) {
        let parts = self.parts.borrow();
        let at = lyrics::clock(position_s, self.shift_ms());
        let i = lyrics::active(&parts, at);
        let w = Words::get(&self.window);
        // Only the dots of a break show how far it is.
        let length = (Now::get(&self.window).get_duration() * 1000.0) as u32;
        let rests = i.filter(|i| parts[*i].text.is_empty());
        w.set_passed(rests.map_or(0.0, |i| lyrics::passed(&parts, i, at, length)));
        let i = i.map_or(-1, |i| i as i32);
        w.set_active(i);
        if let Some(f) = &*self.floating.borrow() {
            f.set_active(i);
        }
    }

    /// Keeps the lyrics moving between two reports of the player, as long as there is a point.
    fn keep_beat(self: &Rc<Self>, s: &Snapshot) {
        let looks = self.wants_words();
        if !(looks && s.playing && !s.buffering && !self.parts.borrow().is_empty()) {
            self.beat.stop();
            if looks {
                self.show_active(s.position_s);
            }
            return;
        }
        if !self.beat.running() {
            let me = Rc::downgrade(self);
            self.beat.start(TimerMode::Repeated, BEAT, move || {
                if let Some(ui) = me.upgrade() {
                    let (at, when) = ui.told.get();
                    ui.show_active(at + when.elapsed().as_secs_f64().min(TRUST_S));
                }
            });
        }
    }

    /// Paints the background of the lyrics from the cover, when it is not the one there already.
    fn mist(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        // Soon: a window that is being resized asks many times.
        self.mist_soon.start(TimerMode::SingleShot, Duration::from_millis(80), move || {
            let Some(ui) = me.upgrade() else { return };
            let shows = !ui.hidden.get()
                && !ui.dress.borrow().own.pixel_art
                && ui.dress.borrow().scene.is_none()
                && ui.views.borrow().now().place == Place::NowPlaying;
            if !shows {
                if ui.mist_of.take().is_some() {
                    // Once it has faded away.
                    ui.mist_soon.start(TimerMode::SingleShot, Duration::from_secs(1), {
                        let me = me.clone();
                        move || {
                            me.upgrade()
                                .into_iter()
                                .for_each(|ui| Words::get(&ui.window).set_mist(slint::Image::default()))
                        }
                    });
                }
                return;
            }
            let (w, h) = ui.misty.get();
            let of = (Now::get(&ui.window).get_thumb().to_string(), (w, h), ui.dress.borrow().to.clone());
            if w == 0 || h == 0 || ui.mist_of.borrow().as_ref() == Some(&of) {
                return;
            }
            let Some((cover, side)) = ui.images.borrow().pixels(&of.0) else { return };
            let look = of.2.clone();
            *ui.mist_of.borrow_mut() = Some(of.clone());
            spawn(
                move || {
                    images::Pixels::clone_from_slice(
                        &tone::mist(cover.as_bytes(), side, &look, w as usize, h as usize),
                        w,
                        h,
                    )
                },
                move |ui, mist| {
                    if ui.mist_of.borrow().as_ref() == Some(&of) {
                        Words::get(&ui.window).set_mist(slint::Image::from_rgb8(mist));
                    }
                },
            );
        });
    }

    /// Where the song is now: the player tells it a few times a second only.
    fn heard(&self, s: &Snapshot) -> f64 {
        let (at, when) = self.told.get();
        if s.playing && !s.buffering && at == s.position_s {
            return at + when.elapsed().as_secs_f64().min(TRUST_S);
        }
        s.position_s
    }

    /// Moves a drawn scene and its progress line on, as long as they can be seen and something plays.
    fn keep_pace(self: &Rc<Self>, s: &Snapshot) {
        let moves = s.playing
            && !s.buffering
            && !self.hidden.get()
            && self.dress.borrow().scene.as_ref().is_some_and(|s| !s.light())
            && !Look::get(&self.window).get_still();
        if !moves {
            return self.pace.stop();
        }
        if !self.pace.running() {
            let me = Rc::downgrade(self);
            self.pace.start(TimerMode::Repeated, PACE, move || {
                let Some(ui) = me.upgrade().filter(|ui| !ui.window.window().is_minimized()) else { return };
                let s = ui.app.player.snapshot();
                // The progress line, too, but only where that can be seen.
                let (at, (step, width, _)) = (ui.heard(&s), ui.bar.borrow().0);
                if s.duration_s > 0.0 && step != bar_step((at / s.duration_s) as f32, width) {
                    Now::get(&ui.window).set_position(at as f32);
                }
                ui.paint();
            });
        }
    }

    /// Brings a drawn scene to where the song is. One picture at a time is under way.
    fn paint(self: &Rc<Self>) {
        let (scene, ground, tinted) = {
            let d = self.dress.borrow();
            let Some(scene) = d.scene.clone() else { return };
            (scene, d.own.background, d.to.background)
        };
        let view = self.view.get();
        if self.hidden.get() || self.painting.get() || view.width == 0 || view.height == 0 {
            return;
        }
        if scene.light() {
            return self.paint_ground(scene, view, tinted);
        }
        let s = self.app.player.snapshot();
        let at = if s.duration_s > 0.0 { (self.heard(&s) / s.duration_s) as f32 } else { 0.0 };
        let mut now = scene::moment(at);
        if Look::get(&self.window).get_still() {
            now = (now / 16.0).floor() * 16.0;
        }
        // Another scene or another size has all of it painted.
        let shown = self.staged.borrow_mut().take_if(|n| n.is(&scene, &view));
        if shown.as_ref().is_some_and(|n| n.lasts(now)) {
            *self.staged.borrow_mut() = shown;
            return;
        }
        let next = shown.as_ref().and_then(|s| self.ahead.borrow_mut().take_if(|n| s.follows(n)));
        self.painting.set(true);
        let worn = Look::get(&self.window).get_worn();
        spawn(
            move || match shown {
                Some(mut s) => {
                    let changed = s.go(now, next.clone());
                    // Not yet needed.
                    let next = next.filter(|n| s.follows(n));
                    (s, Some(changed), next)
                }
                None => (scene::Shown::new(scene, view, ground, now), None, None),
            },
            move |ui, (shown, changed, next)| {
                ui.painting.set(false);
                // Another theme, or this one edited, has all painted anew.
                if Look::get(&ui.window).get_worn() == worn {
                    let places = view.tiles();
                    let tile = |i: usize| {
                        let (x, y, w, h) = places[i];
                        let picture = slint::Image::from_rgb8(shown.tiles[i].clone());
                        Tile { x: x as i32, y: y as i32, width: w as i32, height: h as i32, picture }
                    };
                    match changed {
                        Some(c) => c.into_iter().for_each(|i| ui.tiles.set_row_data(i, tile(i))),
                        None => ui.tiles.set_vec((0..shown.tiles.len()).map(tile).collect::<Vec<_>>()),
                    }
                    let pace = if shown.hurries { HURRY } else { PACE };
                    if ui.pace.running() && ui.pace.interval() != pace {
                        ui.pace.set_interval(pace);
                    }
                    ui.make_ahead(&shown, next);
                    *ui.staged.borrow_mut() = Some(shown);
                    if ui.view.get() == view {
                        return;
                    }
                }
                ui.paint();
            },
        );
    }

    /// Paints what stands still behind a light theme, when it is not the one there already.
    fn paint_ground(self: &Rc<Self>, scene: Arc<scene::Scene>, view: scene::View, color: theme::Rgba) {
        let of = (view, 0.0, color, Look::get(&self.window).get_worn());
        if self.grounded.get() == Some(of) {
            return;
        }
        self.painting.set(true);
        spawn(
            move || scene.ground(&view, color),
            move |ui, picture| {
                ui.painting.set(false);
                if Look::get(&ui.window).get_worn() == of.3 {
                    // Another colour comes as slowly as those of the window.
                    let since = ui.dress.borrow().way();
                    let old = ui.tiles.row_data(0).and_then(|t| t.picture.to_rgb8()).filter(|_| since < 1.0);
                    let from = old.filter(|o| (o.width(), o.height()) == (picture.width(), picture.height()));
                    ui.passing.take();
                    match from {
                        Some(from) => {
                            *ui.passing.borrow_mut() = Some(Passing { from, to: picture, since, next: Instant::now() })
                        }
                        None => ui.show_ground(picture),
                    }
                    ui.grounded.set(Some(of));
                }
                // The window may have another size by now.
                ui.paint();
            },
        );
    }

    fn show_ground(&self, picture: images::Pixels) {
        let (width, height) = (picture.width() as i32, picture.height() as i32);
        let tile = Tile { x: 0, y: 0, width, height, picture: slint::Image::from_rgb8(picture) };
        if self.tiles.row_count() == 1 { self.tiles.set_row_data(0, tile) } else { self.tiles.set_vec(vec![tile]) }
    }

    /// Paints what lies behind the floating lyrics.
    fn paint_float(self: &Rc<Self>) {
        let Some(scale) = self.floating.borrow().as_ref().map(|f| f.window().scale_factor()) else { return };
        let (scene, color) = {
            let d = self.dress.borrow();
            (d.scene.clone(), d.to.background)
        };
        self.paint_still(
            |ui| &ui.float_art,
            (scale, color),
            move |v, _| scene.map(|s| s.float(v.width, v.height, scale, color)),
            |ui, art| {
                if let Some(f) = &*ui.floating.borrow() {
                    f.global::<Look>().set_float_art(art.map(slint::Image::from_rgb8).unwrap_or_default());
                }
            },
            Self::paint_float,
        );
    }

    /// Paints the player's ornament in a light theme. Heavy ones have theirs from `Backend.panel`.
    fn paint_panel(self: &Rc<Self>) {
        let Some(scene) = self.dress.borrow().scene.clone().filter(|s| s.light()) else { return };
        let scale = self.window.window().scale_factor();
        self.paint_still(
            |ui| &ui.panel_art,
            (scale, theme::Rgba::default()),
            move |v, radius| scene.panel(v.width, v.height, radius * scale, scale, (scene::OVER * scale).round()),
            |ui, art| Look::get(&ui.window).set_panel_art(slint::Image::from_rgba8_premultiplied(art)),
            Self::paint_panel,
        );
    }

    /// Paints a still picture when it is not the one there already: the first of a theme at once, and
    /// one for another size or colour on a worker, one at a time. Until then the last one shows.
    fn paint_still<T: Send + 'static>(
        self: &Rc<Self>,
        which: fn(&Ui) -> &Still,
        (scale, color): (f32, theme::Rgba),
        paint: impl FnOnce(scene::View, f32) -> T + Send + 'static,
        show: fn(&Ui, T),
        again: fn(&Rc<Ui>),
    ) {
        let still = which(self);
        let (w, h, radius) = still.size.get();
        let px = |l: f32| (l * scale).round().clamp(0.0, 8000.0) as u32;
        let view = scene::View { width: px(w), height: px(h), scale, ..Default::default() };
        let of = (view, radius, color, Look::get(&self.window).get_worn());
        if still.of.get().is_none_or(|o| o.0.width == 0 || o.3 != of.3) {
            still.of.set(Some(of));
            return show(self, paint(view, radius));
        }
        if still.painting.get() || still.of.get() == Some(of) {
            return;
        }
        still.painting.set(true);
        spawn(
            move || paint(view, radius),
            move |ui, art| {
                which(ui).painting.set(false);
                if Look::get(&ui.window).get_worn() == of.3 {
                    which(ui).of.set(Some(of));
                    show(ui, art);
                }
                // It may have another size by now.
                again(ui);
            },
        );
    }

    /// Has the next piece of a drawn scene made while there is time.
    fn make_ahead(&self, shown: &scene::Shown, next: Option<Arc<scene::Span>>) {
        let there = next.is_some();
        *self.ahead.borrow_mut() = next;
        if there || self.making.get() {
            return;
        }
        if let Some(make) = shown.next() {
            self.making.set(true);
            spawn(make, |ui, next| {
                ui.making.set(false);
                *ui.ahead.borrow_mut() = Some(next);
            });
        }
    }

    fn show_player(self: &Rc<Self>) {
        let s = self.app.player.snapshot();
        if self.told.get().0 != s.position_s {
            self.told.set((s.position_s, Instant::now()));
        }
        self.keep_going(&s);
        self.keep_pace(&s);
        self.paint();
        self.show_outside(&s);
        // Soon after a change, and now and then for the position.
        let mark = (s.queue_version, s.volume, s.shuffle, s.repeat);
        if self.saved.replace(mark) != mark {
            self.save_in(Duration::from_secs(2));
        } else if s.playing && !self.save.running() {
            self.save_in(Duration::from_secs(10));
        }
        // What floats takes its words from the window, and its colours.
        if self.hidden.get() && self.floating.borrow().is_none() {
            return;
        }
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
        let t = s.track.clone().unwrap_or_default();
        n.set_any(!t.video_id.is_empty());
        n.set_id(t.video_id.as_str().into());
        n.set_title(t.title.as_str().into());
        n.set_artist(t.artist.as_str().into());
        n.set_has_artist(t.artist_id.is_some());
        n.set_thumb(t.thumb.as_str().into());
        self.show_heart(&t.video_id);
        if let Some(f) = &*self.floating.borrow() {
            f.set_any(!t.video_id.is_empty());
            f.set_name(t.title.as_str().into());
            f.set_artist(t.artist.as_str().into());
            f.set_playing(s.playing);
            f.set_position(s.position_s as f32);
            f.set_duration(s.duration_s as f32);
            // A hidden window asks for no cover, and without one there is no colour.
            self.images.borrow_mut().get(&t.thumb, FLOAT_COVER);
        }
        self.recolor(false);

        if self.queue_version.replace(s.queue_version) != s.queue_version
            && self.views.borrow().now().place == Place::Queue
        {
            self.load();
        }
        if self.wants_words() && *self.words_of.borrow() != t.video_id {
            self.load_words();
            self.mist();
        }
        self.keep_beat(&s);
    }

    /// Opens the tray's menu beside the pointer. It closes with a choice, Esc, or a click elsewhere.
    fn open_menu(self: &Rc<Self>) {
        self.close_menu();
        let m = match TrayMenu::new() {
            Ok(m) => m,
            Err(e) => return log::line(&format!("no tray menu: {e}")),
        };
        {
            let d = self.dress.borrow();
            put_shape(&m.global::<Look>(), &d.own, &d.stage);
            put_colors(&m.global::<Look>(), &d.shown);
        }
        m.set_playing(self.app.player.snapshot().playing);
        answer!(self, m);
        let me = Rc::downgrade(self);
        m.on_shut(move || me.upgrade().into_iter().for_each(|ui| ui.close_menu()));
        let at = shell::pointer();
        // On the right screen from the start, whose scale it takes.
        m.window().set_position(slint::PhysicalPosition::new(at.0, at.1));
        shell::cloak(m.window(), true);
        if let Err(e) = m.show() {
            return log::line(&format!("no tray menu: {e}"));
        }
        shell::cloak(m.window(), true);
        *self.menu.borrow_mut() = Some(m);
        let (me, mut open, mut had_keys) = (Rc::downgrade(self), false, false);
        self.menu_watch.start(TimerMode::Repeated, Duration::from_millis(15), move || {
            let Some(ui) = me.upgrade() else { return };
            let shut = {
                let menu = ui.menu.borrow();
                let Some(w) = menu.as_ref().map(|m| m.window()) else { return };
                if !open && shell::painted(w) {
                    shell::place_menu(w, at);
                    shell::cloak(w, false);
                    shell::raise(w);
                    open = true;
                    false
                } else {
                    let front = shell::in_front(w);
                    had_keys |= front;
                    // Windows may keep the keyboard elsewhere: then only a click tells.
                    open && !front && (had_keys || shell::clicked_beside(w))
                }
            };
            if shut {
                ui.close_menu();
            }
        });
    }

    fn close_menu(&self) {
        self.menu_watch.stop();
        if let Some(m) = self.menu.take() {
            let _ = m.hide();
            // It may be the one that asks.
            let _ = slint::spawn_local(async move { drop(m) });
        }
    }

    /// Whether lyrics are in sight.
    fn wants_words(&self) -> bool {
        let page = !self.hidden.get() && self.views.borrow().now().place == Place::NowPlaying;
        page || self.floating.borrow().is_some()
    }

    /// Opens the small window with the lyrics, or closes it.
    fn float(self: &Rc<Self>) {
        if self.floating.borrow().is_some() {
            return self.close_float();
        }
        let f = match Floating::new() {
            Ok(f) => f,
            Err(e) => return self.app.player.say(&format!("The floating lyrics did not open: {e}")),
        };
        {
            let d = self.dress.borrow();
            put_shape(&f.global::<Look>(), &d.own, &d.stage);
            put_colors(&f.global::<Look>(), &d.shown);
        }
        macro_rules! on {
            ($set:ident, |$ui:ident $(, $arg:ident)*| $body:expr) => {
                let me = Rc::downgrade(self);
                f.$set(move |$($arg),*| {
                    if let Some($ui) = me.upgrade() {
                        $body;
                    }
                });
            };
        }
        on!(on_toggle, |ui| ui.app.player.toggle());
        on!(on_previous, |ui| ui.app.player.previous());
        on!(on_next, |ui| ui.app.player.next());
        on!(on_show_window, |ui| ui.show());
        on!(on_shut, |ui| ui.close_float());
        on!(on_grab, |ui, x, y| {
            let held = ui.floating.borrow().as_ref().map(|f| shell::hold(f.window(), (x, y)));
            ui.held.set(held);
        });
        on!(on_sized, |ui, w, h| {
            ui.float_art.size.set((w, h, 0.0));
            ui.paint_float();
        });
        on!(on_drag, |ui| ui.pull());
        on!(on_drop, |ui| if ui.held.take().is_some() {
            ui.keep_place();
        });
        self.float_art.of.set(None);
        let front = shell::front();
        let was = self.app.settings.lock().unwrap().floating;
        if let Some([x, y, ..]) = was {
            // On the right screen from the start, whose scale it takes.
            f.window().set_position(slint::PhysicalPosition::new(x, y));
        }
        if let Err(e) = f.show() {
            return self.app.player.say(&format!("The floating lyrics did not open: {e}"));
        }
        shell::cloak(f.window(), true);
        *self.floating.borrow_mut() = Some(f);
        Now::get(&self.window).set_floating(true);
        self.show_player();
        self.float_words();
        let (me, began, mut placed) = (Rc::downgrade(self), Instant::now(), false);
        self.float_soon.start(TimerMode::Repeated, Duration::from_millis(15), move || {
            let Some(ui) = me.upgrade() else { return };
            let Some(f) = ui.floating.borrow().as_ref().map(|f| f.clone_strong()) else { return ui.float_soon.stop() };
            let w = f.window();
            if !shell::painted(w) && began.elapsed() < Duration::from_millis(500) {
                return;
            }
            // Showing it sets its style and size once more, so ours come after that.
            if !placed {
                placed = true;
                return shell::float(w, was);
            }
            ui.float_soon.stop();
            shell::cloak(w, false);
            // A new window takes the keyboard; whoever had it goes on.
            shell::bring_front(front);
        });
    }

    fn close_float(self: &Rc<Self>) {
        self.float_soon.stop();
        self.held.set(None);
        if let Some(f) = self.floating.take() {
            let _ = f.hide();
            // It may be the one that asks.
            let _ = slint::spawn_local(async move { drop(f) });
        }
        Now::get(&self.window).set_floating(false);
        self.keep_beat(&self.app.player.snapshot());
    }

    /// Lets the floating window follow the pointer that holds it.
    fn pull(&self) {
        let Some(held) = self.held.get() else { return };
        // Windows answers at once, so nothing may be borrowed by then.
        let to = self.floating.borrow().as_ref().and_then(|f| {
            let w = f.window();
            Some((shell::hwnd(w)?, shell::pulled(held, w.scale_factor(), FLOAT_LEAST)))
        });
        if let Some((window, area)) = to {
            shell::put(window, area);
        }
    }

    fn keep_place(&self) {
        let area = self.floating.borrow().as_ref().map(|f| {
            let (at, size) = (f.window().position(), f.window().size());
            [at.x, at.y, size.width as i32, size.height as i32]
        });
        if area != self.app.settings.lock().unwrap().floating {
            self.change(|s| s.floating = area);
        }
    }

    /// Hands the lyrics of the window to the small one.
    fn float_words(&self) {
        let floating = self.floating.borrow();
        let Some(f) = &*floating else { return };
        let w = Words::get(&self.window);
        let (at, when) = self.told.get();
        let on = if self.app.player.snapshot().playing { when.elapsed().as_secs_f64().min(TRUST_S) } else { 0.0 };
        let i = lyrics::active(&self.parts.borrow(), lyrics::clock(at + on, self.shift_ms()));
        f.set_active(i.map_or(-1, |i| i as i32));
        f.set_synced(w.get_synced());
        f.set_note(w.get_note());
        f.set_lines(w.get_lines());
    }

    /// Tray, media flyout and Discord, which the window need not be open for.
    fn show_outside(&self, s: &Snapshot) {
        if let Some(t) = &self.tray {
            t.set_playing(s.playing);
        }
        let mut media = self.media.borrow_mut();
        if media.is_none() {
            let p = self.app.player.clone();
            *media = Media::new(self.window.window(), move |e| match shell::action(&e, &p.snapshot()) {
                Some(Action::Toggle) => p.toggle(),
                Some(Action::Next) => p.next(),
                Some(Action::Previous) => p.previous(),
                Some(Action::Seek(s)) => p.seek(s),
                None => {}
            });
        }
        if let Some(m) = &mut *media {
            m.show(s);
        }
        if let Some(d) = &mut *self.discord.borrow_mut() {
            d.show(s);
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

/// Gives each line what was read for its text. The rows stay, so nothing glides in anew.
fn put_romaji(rows: &impl Model<Data = WordLine>, read: &HashMap<String, String>) {
    for (i, mut row) in rows.iter().enumerate() {
        let roman = read.get(row.text.as_str()).map_or("", String::as_str);
        if row.roman != roman {
            row.roman = roman.into();
            rows.set_row_data(i, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn romaji_goes_only_to_the_lines_it_was_read_from() {
        let row = |t: &str| WordLine { text: t.into(), ..WordLine::default() };
        let rows = VecModel::from(vec![row("空"), row(""), row("海")]);
        let read = |t: &str| (t.to_string(), t.to_uppercase() + "!");
        put_romaji(&rows, &HashMap::from([read("空"), read("山")]));
        let roman = |i| rows.row_data(i).unwrap().roman;
        assert_eq!([roman(0), roman(1), roman(2)], ["空!", "", ""]);
        put_romaji(&rows, &HashMap::new());
        assert_eq!(roman(0), "", "switched off");
    }

    #[test]
    fn a_fetched_theme_goes_on_unless_another_was_chosen() {
        assert!(Goes::Chosen(2).on(2, "Papercut") && !Goes::Chosen(1).on(2, "Papercut"));
        // One in place of an older one is no choice, so it does not count what was chosen.
        let newer = Goes::For("Papercut".into());
        assert!(newer.on(2, "Papercut") && newer.on(3, "Papercut") && !newer.on(2, "Wayang"));
        assert!(!Goes::Not.on(0, ""));
    }

    #[test]
    fn rows_become_others() {
        let row = |id: &str, have: Have| Offer { id: id.into(), have, ..Offer::default() };
        let shown = VecModel::from(vec![row("a", Have::Yes), row("b", Have::Yes)]);
        for rows in [
            vec![row("a", Have::Yes), row("b", Have::Old), row("c", Have::No)],
            vec![row("c", Have::No)],
            vec![],
            vec![row("a", Have::No)],
        ] {
            put_rows(&shown, rows.clone());
            assert_eq!(shown.iter().collect::<Vec<_>>(), rows);
        }
    }

    #[test]
    fn a_ground_takes_its_colour_with_the_others() {
        let plain = |c: u8| images::Pixels::clone_from_slice(&[c; 6], 2, 1);
        let mut p = Passing { from: plain(0), to: plain(200), since: 0.2, next: Instant::now() };
        assert_eq!([0.1, 0.2, 0.6, 1.0].map(|way| p.at(way).as_bytes()[0]), [0, 0, 100, 200]);
        // One that takes long waits, but never with the last step.
        p.next += Duration::from_secs(9);
        assert!(p.step(0.6).is_none() && p.step(1.0).is_some());
    }
}
