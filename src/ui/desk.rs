//! What only a desktop has around the window: the tray and its menu, the floating lyrics, media keys,
//! Discord, the choice of a folder and the title bar. `phone.rs` has the same names.

use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use slint::{
    CloseRequestResponse, ComponentHandle, Global, Timer, TimerMode,
    fontique_012::fontique::{Collection, GenericFamily},
};

pub(super) use super::shell::{in_front, still};
use super::{
    App, Still, TRUST_S, Ui, later, put_colors, put_shape,
    shell::{self, Action, Media},
    spawn,
};
use crate::{
    Backend, Floating, Now, Stage, Theme as Look, Tray, TrayMenu, Words, discord::Discord, log, lyrics, model::Track,
    player::Snapshot, shop, store::usable_folder, theme::Theme,
};

/// The size of the cover that gives the floating window its colour.
const FLOAT_COVER: u32 = 64;
/// `min-width` and `min-height` in `ui/floating.slint`.
const FLOAT_LEAST: (f32, f32) = (320.0, 56.0);

/// Whether downloads wait their turn, two at a time and for a network that will do.
pub(super) const QUEUES: bool = false;

/// All of it that `Ui` holds.
pub(super) struct Outside {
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
    media: RefCell<Option<Media>>,
    /// `None` while the settings have it off.
    discord: RefCell<Option<Discord>>,
    /// Until the window has painted and may be seen.
    reveal: Timer,
}

impl Outside {
    /// Call once the window is made.
    pub(super) fn new(app: &Arc<App>) -> Outside {
        lend_icons(&mut slint::fontique_012::shared_collection());
        let s = app.settings.lock().unwrap();
        let discord = s.discord.then(|| Discord::start(s.discord_names_app, s.discord_room));
        drop(s);
        Outside {
            tray: Tray::new().inspect_err(|e| log::line(&format!("no tray: {e}"))).ok(),
            menu: RefCell::default(),
            menu_watch: Timer::default(),
            floating: RefCell::default(),
            float_soon: Timer::default(),
            held: Cell::default(),
            float_art: Still::default(),
            media: RefCell::default(),
            discord: RefCell::new(discord),
            reveal: Timer::default(),
        }
    }
}

/// Fonts with the app's symbols, for a PC without the theme's own: Windows 11's, Windows 10's, and the one in the app.
const ICONS: [&str; 3] = ["Segoe Fluent Icons", "Segoe MDL2 Assets", "Nadavoria Pixel"];

/// Lets symbols come from `ICONS` where no other font has them.
fn lend_icons(fonts: &mut Collection) {
    // Set as a whole, since what is appended goes before the system's own.
    let mut all: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
    all.extend(ICONS.iter().filter_map(|n| fonts.family_id(n)));
    fonts.set_generic_families(GenericFamily::SansSerif, all.into_iter());
}

/// Every theme fits a desktop as it is.
pub(super) fn fit(t: Theme) -> Theme {
    t
}

pub(super) fn offers(_themes: &Path, _theme: &Theme) -> bool {
    true
}

pub(super) fn offerable(_all: &mut Vec<shop::Offer>) {}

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

impl Ui {
    /// Ties the tray, the window's close button and what else only a desktop can do to the app.
    pub(super) fn connect_outside(self: &Rc<Self>) {
        let b = Backend::get(&self.window);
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
        self.window.set_app_icon(shell::icon());
        if let Some(t) = &self.outside.tray {
            t.set_picture(shell::icon());
            answer!(self, t);
        }
        let me = Rc::downgrade(self);
        self.window.window().on_close_requested(move || {
            match me.upgrade() {
                Some(ui) if ui.outside.tray.is_some() && ui.app.settings.lock().unwrap().close_to_tray => {
                    ui.hidden.set(true)
                }
                _ => drop(slint::quit_event_loop()),
            }
            CloseRequestResponse::HideWindow
        });
        on!(on_float, |ui| ui.float());
        on!(on_set_discord, |ui, on| {
            ui.change(|s| s.discord = on);
            let s = ui.app.settings.lock().unwrap().clone();
            ui.outside.discord.replace(on.then(|| Discord::start(s.discord_names_app, s.discord_room)));
            ui.show_outside(&ui.app.player.snapshot());
        });
        on!(on_set_discord_names_app, |ui, on| {
            ui.change(|s| s.discord_names_app = on);
            if let Some(d) = &mut *ui.outside.discord.borrow_mut() {
                d.names_app = on;
            }
            ui.show_outside(&ui.app.player.snapshot());
        });
        on!(on_set_discord_room, |ui, on| {
            ui.change(|s| s.discord_room = on);
            if let Some(d) = &mut *ui.outside.discord.borrow_mut() {
                d.tells_room = on;
            }
            ui.show_outside(&ui.app.player.snapshot());
        });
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
    }

    /// Shows the window, once the event loop runs.
    pub(super) fn start_outside(self: &Rc<Self>) {
        self.show();
        shell::on_front(|| later(|ui| ui.came_to_front()));
        if self.outside.tray.is_some() && !shell::on_tray_menu(|| later(|ui| ui.open_menu())) {
            log::line("the tray keeps Windows' own menu");
        }
    }

    /// Whether going back was taken care of here. A desktop has nothing over its pages.
    pub(super) fn back_outside(self: &Rc<Self>) -> bool {
        false
    }

    pub(super) fn mist_elsewhere(&self) -> bool {
        false
    }

    pub(super) fn look_at_words(self: &Rc<Self>) {}

    /// The system's media controls take their cover by its address.
    pub(super) fn cover_outside(&self) {}

    /// Whether the lyrics are in sight elsewhere than on their page.
    pub(super) fn words_elsewhere(&self) -> bool {
        self.outside.floating.borrow().is_some()
    }

    pub(super) fn dress_outside(&self, own: &Theme, stage: &Stage) {
        if let Some(f) = &*self.outside.floating.borrow() {
            put_shape(&f.global::<Look>(), own, stage);
        }
    }

    /// Gives the floating window and the title bar the colours of the window.
    pub(super) fn color_outside(&self, t: &Theme) {
        if let Some(f) = &*self.outside.floating.borrow() {
            put_colors(&f.global::<Look>(), t);
        }
        shell::title_bar(self.window.window(), t.background, t.text);
    }

    /// Gives the recap the place of the title bar, or that back.
    pub(super) fn bare(&self, on: bool) {
        shell::bare(self.window.window(), on);
        self.bar();
    }

    /// How high the title bar is that the recap has, which another screen or size changes.
    pub(super) fn bar(&self) {
        let w = self.window.window();
        let r = crate::Recap::get(&self.window);
        r.set_bar(shell::bar(w) as f32 / w.scale_factor());
        r.set_large(w.is_maximized());
    }

    pub(super) fn frame(&self, what: i32) {
        shell::press(self.window.window(), what);
    }

    pub(super) fn float_player(&self, s: &Snapshot, t: &Track) {
        if let Some(f) = &*self.outside.floating.borrow() {
            f.set_any(!t.video_id.is_empty());
            f.set_name(t.title.as_str().into());
            f.set_artist(t.artist.as_str().into());
            f.set_playing(s.playing);
            f.set_position(s.position_s as f32);
            f.set_duration(s.duration_s as f32);
            // A hidden window asks for no cover, and without one there is no colour.
            self.images.borrow_mut().get(&t.thumb, FLOAT_COVER);
        }
    }

    pub(super) fn float_active(&self, i: i32) {
        if let Some(f) = &*self.outside.floating.borrow() {
            f.set_active(i);
        }
    }

    pub(super) fn show(self: &Rc<Self>) {
        self.hidden.set(false);
        let window = self.window.window();
        shell::cloak(window, !window.is_visible());
        if let Err(e) = self.window.show() {
            log::line(&format!("window not shown: {e}"));
        }
        // The window may be a new one.
        if crate::Recap::get(&self.window).get_open() {
            self.bare(true);
        }
        self.show_player();
        self.recolor(true);
        let (me, began) = (Rc::downgrade(self), Instant::now());
        self.outside.reveal.start(TimerMode::Repeated, Duration::from_millis(5), move || {
            let Some(ui) = me.upgrade() else { return };
            let window = ui.window.window();
            // Whatever happens, it does not stay away.
            if shell::painted(window) || began.elapsed() > Duration::from_millis(500) {
                ui.outside.reveal.stop();
                shell::cloak(window, false);
                shell::raise(window);
            }
        });
    }

    pub(super) fn restart(&self) {
        match shell::start_again() {
            Ok(()) => drop(slint::quit_event_loop()),
            Err(e) => self.app.player.say(&format!("Nadavoria did not start again: {e}")),
        }
    }

    /// Paints what lies behind the floating lyrics.
    pub(super) fn paint_float(self: &Rc<Self>) {
        let Some(scale) = self.outside.floating.borrow().as_ref().map(|f| f.window().scale_factor()) else { return };
        let (scene, color) = {
            let d = self.dress.borrow();
            (d.scene.clone(), d.to.background)
        };
        self.paint_still(
            |ui| &ui.outside.float_art,
            (scale, color),
            move |v, _| scene.map(|s| s.float(v.width, v.height, scale, color)),
            |ui, art| {
                if let Some(f) = &*ui.outside.floating.borrow() {
                    f.global::<Look>().set_float_art(art.map(slint::Image::from_rgb8).unwrap_or_default());
                }
            },
            Self::paint_float,
        );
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
        *self.outside.menu.borrow_mut() = Some(m);
        let (me, mut open, mut had_keys) = (Rc::downgrade(self), false, false);
        self.outside.menu_watch.start(TimerMode::Repeated, Duration::from_millis(15), move || {
            let Some(ui) = me.upgrade() else { return };
            let shut = {
                let menu = ui.outside.menu.borrow();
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
        self.outside.menu_watch.stop();
        if let Some(m) = self.outside.menu.take() {
            let _ = m.hide();
            // It may be the one that asks.
            let _ = slint::spawn_local(async move { drop(m) });
        }
    }

    /// Opens the small window with the lyrics, or closes it.
    fn float(self: &Rc<Self>) {
        if self.outside.floating.borrow().is_some() {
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
            let held = ui.outside.floating.borrow().as_ref().map(|f| shell::hold(f.window(), (x, y)));
            ui.outside.held.set(held);
        });
        on!(on_sized, |ui, w, h| {
            ui.outside.float_art.size.set((w, h, 0.0));
            ui.paint_float();
        });
        on!(on_drag, |ui| ui.pull());
        on!(on_drop, |ui| if ui.outside.held.take().is_some() {
            ui.keep_place();
        });
        self.outside.float_art.of.set(None);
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
        *self.outside.floating.borrow_mut() = Some(f);
        Now::get(&self.window).set_floating(true);
        self.show_player();
        self.float_words();
        let (me, began, mut placed) = (Rc::downgrade(self), Instant::now(), false);
        self.outside.float_soon.start(TimerMode::Repeated, Duration::from_millis(15), move || {
            let Some(ui) = me.upgrade() else { return };
            let Some(f) = ui.outside.floating.borrow().as_ref().map(|f| f.clone_strong()) else {
                return ui.outside.float_soon.stop();
            };
            let w = f.window();
            if !shell::painted(w) && began.elapsed() < Duration::from_millis(500) {
                return;
            }
            // Showing it sets its style and size once more, so ours come after that.
            if !placed {
                placed = true;
                return shell::float(w, was);
            }
            ui.outside.float_soon.stop();
            shell::cloak(w, false);
            // A new window takes the keyboard; whoever had it goes on.
            shell::bring_front(front);
        });
    }

    fn close_float(self: &Rc<Self>) {
        self.outside.float_soon.stop();
        self.outside.held.set(None);
        if let Some(f) = self.outside.floating.take() {
            let _ = f.hide();
            // It may be the one that asks.
            let _ = slint::spawn_local(async move { drop(f) });
        }
        Now::get(&self.window).set_floating(false);
        self.keep_beat(&self.app.player.snapshot());
    }

    /// Lets the floating window follow the pointer that holds it.
    fn pull(&self) {
        let Some(held) = self.outside.held.get() else { return };
        // Windows answers at once, so nothing may be borrowed by then.
        let to = self.outside.floating.borrow().as_ref().and_then(|f| {
            let w = f.window();
            Some((shell::hwnd(w)?, shell::pulled(held, w.scale_factor(), FLOAT_LEAST)))
        });
        if let Some((window, area)) = to {
            shell::put(window, area);
        }
    }

    fn keep_place(&self) {
        let area = self.outside.floating.borrow().as_ref().map(|f| {
            let (at, size) = (f.window().position(), f.window().size());
            [at.x, at.y, size.width as i32, size.height as i32]
        });
        if area != self.app.settings.lock().unwrap().floating {
            self.change(|s| s.floating = area);
        }
    }

    /// Hands the lyrics of the window to the small one.
    pub(super) fn float_words(&self) {
        let floating = self.outside.floating.borrow();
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
    pub(super) fn show_outside(&self, s: &Snapshot) {
        if let Some(t) = &self.outside.tray {
            t.set_playing(s.playing);
        }
        let mut media = self.outside.media.borrow_mut();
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
        if let Some(d) = &mut *self.outside.discord.borrow_mut() {
            d.show(s, &self.app.room.view());
        }
    }
}

#[cfg(test)]
mod tests {
    use slint::fontique_012::fontique::{Collection, CollectionOptions, GenericFamily};

    #[test]
    fn a_missing_icon_font_has_others_behind_it() {
        // As on Windows 10, and after all letters, so that no word changes.
        let mut fonts = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        let pixel = include_bytes!("../../assets/pixel/pixel.ttf");
        fonts.register_fonts(pixel.to_vec().into(), None);
        let letters: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        let icons: Vec<_> = super::ICONS.iter().filter_map(|n| fonts.family_id(n)).collect();
        super::lend_icons(&mut fonts);
        let all: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        assert!(all.starts_with(&[letters, icons.clone()].concat()));
        // Comes with the app, so it is there on every PC.
        assert_eq!(icons.last(), fonts.family_id("Nadavoria Pixel").as_ref());
        let old = fonts.family_id("Segoe MDL2 Assets").expect("a font of Windows 10 and 11");
        assert!(all.contains(&old));
    }
}
