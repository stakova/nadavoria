//! Songs in place of their music videos, in all lists but those that somebody made. What is not known yet is
//! looked for while its page shows, one at a time and slowly: YouTube refuses all searches of whoever sends many.

use std::{rc::Rc, time::Duration};

use slint::Timer;

use super::{Ui, spawn, views};
use crate::{
    log,
    model::{CardKind, Filter, Track},
    ui::views::{Items, Place, View},
};

/// Between two searches.
const PACE: Duration = Duration::from_secs(6);
/// shortcut: only the first songs of a page are looked for, the others when they play; by what is in sight if that is missed.
const FIRST: usize = 40;

/// Whether a page shows songs for videos. In a playlist somebody chose the videos, and takes them out again there.
fn swaps(v: &View) -> bool {
    match &v.place {
        Place::Home | Place::History | Place::Section(_) => true,
        Place::Search => v.filter != Filter::Videos,
        Place::Page(CardKind::Playlist, id) => !v.own && id != "LM",
        Place::Page(..) => true,
        // In the queue, the player puts the song there when its turn comes.
        Place::Queue | Place::Library | Place::NowPlaying | Place::Settings | Place::Recaps => false,
    }
}

impl Ui {
    /// Puts the songs that are known in the page that shows; `true` when that changed it.
    pub(super) fn put_songs(self: &Rc<Self>) -> bool {
        let Some(skips) = self.app.player.skips() else { return false };
        // A download is there because somebody wants that one.
        let known = |t: &Track| skips.known_song(t).flatten().filter(|_| !self.app.cache.is_pinned(&t.video_id));
        let mut views = self.views.borrow_mut();
        let v = views.now_mut();
        swaps(v) && views::put_songs(&mut v.blocks, &known)
    }

    /// Looks for the songs of the videos in the page that shows, one after the other.
    pub(super) fn look_for_songs(self: &Rc<Self>) {
        let Some(skips) = self.app.player.skips() else { return };
        if self.looking.get() || !self.offline.online() || self.offline.metered() {
            return;
        }
        let next = {
            let views = self.views.borrow();
            let v = views.now();
            let unknown = |t: &&Track| skips.known_song(t).is_none();
            let items = v.blocks.iter().flat_map(|b| match &b.items {
                Items::Strip(s) => s.tracks_in().collect::<Vec<_>>(),
                _ => b.tracks().iter().collect(),
            });
            items.take(FIRST).find(unknown).filter(|_| swaps(v)).cloned()
        };
        let Some(t) = next else { return };
        self.looking.set(true);
        let app = self.app.clone();
        spawn(
            move || {
                app.player.skips().map(|s| {
                    let song = s.song(&t);
                    s.keep();
                    song
                })
            },
            |ui, r| {
                match r {
                    Some(Ok(song)) => {
                        if song.is_some() && ui.put_songs() {
                            ui.lay_out();
                        }
                        let ui = ui.clone();
                        return Timer::single_shot(PACE, move || {
                            ui.looking.set(false);
                            ui.look_for_songs();
                        });
                    }
                    Some(Err(e)) => log::line(&format!("songs of videos not looked for: {e}")),
                    None => {}
                }
                // The next page that opens tries again, and is told when it is too soon.
                ui.looking.set(false);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::views::Views;

    #[test]
    fn what_somebody_put_together_keeps_its_videos() {
        let at = |place: Place| {
            let mut v = Views::default();
            v.go(place);
            v
        };
        let list = |id: &str| Place::Page(CardKind::Playlist, id.into());
        assert!(swaps(at(Place::Home).now()) && swaps(at(list("RDx")).now()));
        assert!(!swaps(at(list("LM")).now()) && !swaps(at(Place::Queue).now()));
        let mut own = at(list("PL1"));
        own.now_mut().own = true;
        assert!(!swaps(own.now()));
        let mut search = at(Place::Search);
        assert!(swaps(search.now()));
        search.now_mut().filter = Filter::Videos;
        assert!(!swaps(search.now()), "somebody looks for videos");
    }
}
