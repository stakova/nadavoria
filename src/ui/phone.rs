//! What only a phone has around the window. It offers the names of `desk.rs`, and does nothing where a
//! phone has no such thing.

use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use slint::{CloseRequestResponse, ComponentHandle, Global};

use super::views::Place;
use super::{App, Ui, later};
use crate::{
    Lists, Phone, Stage,
    model::Track,
    os::{self, heard},
    pack,
    player::{Player, Snapshot},
    shop,
    theme::Theme,
};

#[path = "phone/notice.rs"]
mod notice;
use notice::{Notice, Say, ms};

/// Whether downloads wait their turn, two at a time and for a network that will do.
pub(super) const QUEUES: bool = true;

/// The side of the cover that the notification gets, in pixels.
const COVER: u32 = 512;

/// All of it that `Ui` holds: what the system was told.
pub(super) struct Outside {
    notice: RefCell<Notice>,
    player: Arc<Player>,
}

impl Outside {
    pub(super) fn new(app: &Arc<App>) -> Outside {
        heard::listen(&app.player);
        Outside { notice: RefCell::default(), player: app.player.clone() }
    }
}

/// Android ended the window: with nothing to show it, nothing plays on.
impl Drop for Outside {
    fn drop(&mut self) {
        heard::deafen();
        self.player.pause();
    }
}

/// Whether the system has its animations off.
pub(super) fn still() -> bool {
    false
}

/// A phone's app is the only window in sight.
pub(super) fn in_front(_window: &slint::Window) -> bool {
    true
}

/// Gives a theme the measures of a phone. Fonts that only Windows has and pixel art stay out.
pub(super) fn fit(mut t: Theme) -> Theme {
    let usual = Theme::default();
    // Without a name the phone takes its own.
    if t.font == usual.font {
        t.font.clear();
    }
    if t.title_font == usual.title_font {
        t.title_font.clear();
    }
    if t.pixel_art {
        (t.pixel_art, t.scene) = (false, usual.scene);
    }
    (t.text_size, t.title_size, t.row_height, t.card_size) = (15.0, 28.0, 64.0, 148.0);
    t
}

/// Whether a theme is for a phone: the drawn ones cost battery, but a light one stands still.
pub(super) fn offers(themes: &Path, theme: &Theme) -> bool {
    let light = |id| pack::covers(themes).iter().any(|c| c.id == id && !c.heavy);
    !theme.pixel_art && theme.drawn().is_none_or(light)
}

/// Leaves out of the shop what `offers` would not take.
pub(super) fn offerable(all: &mut Vec<shop::Offer>) {
    all.retain(|o| !o.heavy);
}

/// What going back does first.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Back {
    Lists,
    Lyrics,
    Player,
    /// The app goes behind the home screen; it does not end.
    Away,
    Page,
    Home,
}

fn back_step(lists: bool, lyrics: bool, player: bool, at_home: bool, deeper: bool) -> Back {
    match () {
        _ if lists => Back::Lists,
        _ if lyrics => Back::Lyrics,
        _ if player => Back::Player,
        _ if at_home => Back::Away,
        _ if deeper => Back::Page,
        _ => Back::Home,
    }
}

impl Ui {
    pub(super) fn connect_outside(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        // What floats on a desktop is the lyrics over the player here: somebody may look at them now.
        crate::Backend::get(&self.window).on_float(move || {
            me.upgrade().into_iter().for_each(|ui| ui.show_player());
        });
        self.window.window().on_close_requested(|| {
            // The preview on a desktop has no home screen to go to.
            if cfg!(windows) {
                let _ = slint::quit_event_loop();
                return CloseRequestResponse::HideWindow;
            }
            os::background();
            CloseRequestResponse::KeepWindowShown
        });
    }

    pub(super) fn start_outside(self: &Rc<Self>) {
        self.show();
        heard::on_front(|| later(|ui| ui.came_to_front()));
        heard::on_network(|| later(|ui| ui.network_changed()));
        self.network_changed();
    }

    fn network_changed(self: &Rc<Self>) {
        let Some((online, metered)) = heard::network() else { return };
        super::offline::network(self, online, metered);
    }

    pub(super) fn show(self: &Rc<Self>) {
        self.hidden.set(false);
        if let Err(e) = self.window.show() {
            crate::log::line(&format!("window not shown: {e}"));
        }
        self.show_player();
        self.recolor(true);
    }

    /// Whether going back was taken care of here; else it goes back a page.
    pub(super) fn back_outside(self: &Rc<Self>) -> bool {
        let (phone, lists) = (Phone::get(&self.window), Lists::get(&self.window).get_open());
        let (at_home, deeper) = {
            let views = self.views.borrow();
            (views.now().place == Place::Home, views.can_go_back())
        };
        match back_step(lists, phone.get_lyrics_open(), phone.get_player_open(), at_home, deeper) {
            Back::Lists => self.close_lists(),
            Back::Lyrics => {
                phone.set_lyrics_open(false);
                self.show_player();
            }
            Back::Player => phone.set_player_open(false),
            Back::Away => os::background(),
            Back::Page => return false,
            Back::Home => self.go(Place::Home),
        }
        true
    }

    pub(super) fn words_elsewhere(&self) -> bool {
        Phone::get(&self.window).get_lyrics_open()
    }

    pub(super) fn dress_outside(&self, _own: &Theme, _stage: &Stage) {}

    pub(super) fn color_outside(&self, _theme: &Theme) {}

    pub(super) fn float_player(&self, _s: &Snapshot, _t: &Track) {}

    pub(super) fn float_active(&self, _i: i32) {}

    pub(super) fn float_words(&self) {}

    pub(super) fn paint_float(self: &Rc<Self>) {}

    /// Whether the lyrics that show have a ground of their own to paint.
    pub(super) fn mist_elsewhere(&self) -> bool {
        self.words_elsewhere()
    }

    /// The lyrics were opened: their words load and the beat starts, also while the player says nothing.
    pub(super) fn look_at_words(self: &Rc<Self>) {
        self.show_player();
    }

    /// Here the recap lies under the system's bars by itself, and the window has no buttons.
    pub(super) fn bare(&self, _: bool) {}
    pub(super) fn bar(&self) {}
    pub(super) fn frame(&self, _: i32) {}

    /// Keeps the notification, the lock screen and the screen's light up to date.
    pub(super) fn show_outside(&self, s: &Snapshot) {
        // So that Android gives the music of a recap the sound, and a call or unplugged headphones stop it.
        let behind = self.app.player.behind().map(|(track, playing)| Snapshot {
            track: Some(track),
            playing,
            buffering: false,
            live: true,
            ..s.clone()
        });
        let s = behind.as_ref().unwrap_or(s);
        let (say, awake) = {
            let mut n = self.outside.notice.borrow_mut();
            (n.say(s, Instant::now()), n.awake(self.words_elsewhere(), s.playing))
        };
        match (say, &s.track) {
            (Say::Show, Some(t)) => {
                os::show(&os::Playing {
                    title: &t.title,
                    artist: &t.artist,
                    album: &t.album,
                    playing: s.playing,
                    buffering: s.buffering,
                    live: s.live,
                    position_ms: ms(s.position_s),
                    duration_ms: ms(s.duration_s),
                });
                // Android may end the app while it rests, so where it stopped is kept at once.
                if !s.playing {
                    self.save_in(Duration::from_millis(50));
                }
            }
            (Say::Hide, _) => os::hide(),
            _ => {}
        }
        if let Some(on) = awake {
            os::awake(on);
        }
        self.cover_outside();
    }

    /// Hands the cover over, once it is there.
    pub(super) fn cover_outside(&self) {
        let Some(thumb) = self.outside.notice.borrow().thumb() else { return };
        let picture = self.images.borrow_mut().get(&thumb, COVER).to_rgb8();
        if let Some(picture) = self.outside.notice.borrow_mut().cover(&thumb, picture) {
            os::cover(picture.as_ref().map(|p| (p.as_bytes(), p.width(), p.height())));
        }
    }

    /// A phone's app cannot start itself again.
    pub(super) fn restart(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_closes_what_lies_on_top_and_leaves_only_from_home() {
        use Back::*;
        for (lists, lyrics, player, home, deeper, does) in [
            (true, true, true, false, true, Lists),
            (false, true, true, false, true, Lyrics),
            (false, false, true, true, true, Player),
            (false, false, false, true, true, Away),
            (false, false, false, true, false, Away),
            (false, false, false, false, true, Page),
            (false, false, false, false, false, Home),
        ] {
            assert_eq!(
                back_step(lists, lyrics, player, home, deeper),
                does,
                "{lists} {lyrics} {player} {home} {deeper}"
            );
        }
    }

    #[test]
    fn a_theme_gets_the_measures_of_a_phone_and_no_pixel_art() {
        let t = fit(Theme { pixel_art: true, row_height: 58.0, ..Theme::default() });
        assert_eq!((t.text_size, t.title_size, t.row_height, t.card_size), (15.0, 28.0, 64.0, 148.0));
        assert!(!t.pixel_art && t.drawn().is_none() && t.font.is_empty() && t.title_font.is_empty());
        assert_eq!(fit(Theme { font: "Georgia".into(), ..Theme::default() }).font, "Georgia");
    }

    #[test]
    fn only_themes_that_are_not_drawn_are_offered() {
        let d = tempfile::tempdir().unwrap();
        pack::install(d.path(), "papercut-light", include_bytes!("../../TESTDATA/themes/papercut-light.theme"))
            .unwrap();
        pack::install(d.path(), "papercut", include_bytes!("../../TESTDATA/themes/papercut.theme")).unwrap();
        let takes = |name: &str| offers(d.path(), &crate::theme::load(d.path(), name).0);
        assert!(takes("") && takes("Papercut Light"));
        assert!(!takes("Papercut") && !takes("Firefly Hollow"));
    }
}
