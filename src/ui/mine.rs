//! What the account calls its own: liked songs and playlists, changed from the window.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use slint::{Global, Model, ModelRc, VecModel};

use super::{
    Ui, spawn,
    views::{Block, Items, Place},
};
use crate::{
    Choice, Lists, Now,
    account::Change,
    catalog::LibraryList,
    log,
    model::{Card, CardKind, Item, Track},
};

/// Which songs the account likes, as far as was heard.
#[derive(Default)]
pub struct Likes {
    known: HashMap<String, bool>,
    /// Songs and places in playlists that are being changed. Until that is done nothing else is believed of them.
    changing: HashSet<String>,
    /// The song that was asked about last.
    asked: String,
}

impl Likes {
    pub fn has(&self, id: &str) -> bool {
        self.known.get(id) == Some(&true)
    }

    fn learn(&mut self, id: &str, liked: bool) {
        if !self.changing.contains(id) {
            self.known.insert(id.into(), liked);
        }
    }

    pub fn learn_from<'a>(&mut self, tracks: impl Iterator<Item = &'a Track>) {
        for t in tracks {
            if let Some(liked) = t.liked {
                self.learn(&t.video_id, liked);
            }
        }
    }

    /// Whether the song that plays has to be asked about.
    fn wants(&mut self, id: &str) -> bool {
        let new = !id.is_empty() && self.asked != id;
        if new {
            self.asked = id.into();
        }
        new && !self.known.contains_key(id)
    }

    /// Takes a change for done. What was known before, or `None` while another is on its way.
    fn begin(&mut self, id: &str, on: bool) -> Option<Option<bool>> {
        self.changing.insert(id.into()).then(|| self.known.insert(id.into(), on))
    }

    /// `before`: it did not work, and that is how it was.
    fn end(&mut self, id: &str, before: Option<Option<bool>>) {
        self.changing.remove(id);
        match before {
            Some(Some(was)) => drop(self.known.insert(id.into(), was)),
            Some(None) => drop(self.known.remove(id)),
            None => {}
        }
    }
}

/// Puts a track at the start or the end of a page's list, which may not be there yet.
fn put(blocks: &mut Vec<Block>, t: Track, first: bool) {
    if let Some(Block { items: Items::Tracks(all), .. }) = blocks.first_mut() {
        all.insert(if first { 0 } else { all.len() }, t);
    } else {
        blocks.insert(0, Block { title: String::new(), items: Items::Tracks(vec![t]), more: None });
    }
}

fn drop_from(blocks: &mut [Block], gone: impl Fn(&Track) -> bool) {
    if let Some(Block { items: Items::Tracks(all), .. }) = blocks.first_mut() {
        all.retain(|t| !gone(t));
    }
}

fn playlist(id: &str) -> Place {
    Place::Page(CardKind::Playlist, id.into())
}

impl Ui {
    /// `true` when somebody is signed in; if not, it leads to where that is done.
    fn has_account(self: &Rc<Self>) -> bool {
        let there = self.app.account.signed_in();
        if !there {
            self.go(Place::Settings);
            self.tell("Sign in to keep liked songs and playlists.");
        }
        there
    }

    /// Reads the newest liked songs, for the hearts of a search, whose answers do not tell.
    // shortcut: only the newest 100 or so; an older one shows an empty heart until it plays. Read all if that is missed.
    pub(super) fn learn_likes(self: &Rc<Self>) {
        if !self.app.account.signed_in() {
            return;
        }
        let (app, who) = (self.app.clone(), self.app.account.profile());
        spawn(
            move || app.catalog.open(CardKind::Playlist, "LM"),
            move |ui, r| match r {
                Ok(page) if ui.app.account.profile() == who => {
                    ui.likes.borrow_mut().learn_from(page.tracks.iter());
                    page.tracks.iter().for_each(|t| ui.show_like(&t.video_id));
                }
                Ok(_) => {}
                Err(e) => log::line(&format!("liked songs not read: {e}")),
            },
        );
    }

    /// Shows whether the song that plays is liked, and finds out when nobody knows.
    pub(super) fn show_heart(self: &Rc<Self>, id: &str) {
        let account = &self.app.account;
        Now::get(&self.window).set_heart(account.signed_in() && self.likes.borrow().has(id));
        if !account.signed_in() || !self.likes.borrow_mut().wants(id) {
            return;
        }
        let (app, who, id) = (self.app.clone(), account.profile(), id.to_string());
        let asked = id.clone();
        spawn(
            move || app.account.is_liked(&asked),
            move |ui, r| match r {
                Ok(liked) if ui.app.account.profile() == who => {
                    ui.likes.borrow_mut().learn(&id, liked);
                    ui.show_like(&id);
                }
                Ok(_) => {}
                Err(e) => log::line(&format!("{id}: not known whether it is liked: {e}")),
            },
        );
    }

    /// Shows in the player and the rows in sight whether a song is liked.
    fn show_like(&self, id: &str) {
        let on = self.likes.borrow().has(id);
        if self.app.player.snapshot().track.is_some_and(|t| t.video_id == id) {
            Now::get(&self.window).set_heart(on);
        }
        for (i, mut row) in self.rows.iter().enumerate() {
            if row.id == id && row.heart != on {
                row.heart = on;
                self.rows.set_row_data(i, row);
            } else {
                for (n, mut card) in row.cards.iter().enumerate() {
                    if card.id == id && card.heart != on {
                        card.heart = on;
                        row.cards.set_row_data(n, card);
                    }
                }
            }
        }
    }

    /// Likes what plays, or takes that back.
    pub(super) fn heart(self: &Rc<Self>) {
        if let Some(t) = self.app.player.snapshot().track {
            let on = !self.likes.borrow().has(&t.video_id);
            self.like(t, on);
        }
    }

    /// Shows at once what was asked for, and takes it back if YouTube refuses. `true` when it was asked for.
    pub(super) fn like(self: &Rc<Self>, t: Track, on: bool) -> bool {
        if !self.has_account() {
            return false;
        }
        let Some(before) = self.likes.borrow_mut().begin(&t.video_id, on) else { return false };
        self.liked(&t, on);
        let (app, who, id) = (self.app.clone(), self.app.account.profile(), t.video_id.clone());
        spawn(
            move || app.account.like(&id, on),
            move |ui, r| {
                // The songs of another account are not these.
                if ui.app.account.profile() != who {
                    return;
                }
                ui.likes.borrow_mut().end(&t.video_id, r.is_err().then_some(before));
                if let Err(e) = r {
                    if before != Some(on) {
                        ui.liked(&t, !on);
                    }
                    ui.app.player.say(&format!("Your liked songs were not changed: {e}"));
                }
            },
        );
        true
    }

    /// Shows a like everywhere, the open list of liked songs included.
    fn liked(self: &Rc<Self>, t: &Track, on: bool) {
        self.show_like(&t.video_id);
        let changed = {
            let mut views = self.views.borrow_mut();
            let place = playlist("LM");
            let shows = views.now().place == place;
            views.find(&place).filter(|v| v.loaded_at.is_some()).map(|v| {
                // In sight it stays with an empty heart, for who pressed it by mistake.
                if shows && v.blocks.iter().any(|b| b.tracks().iter().any(|other| other.video_id == t.video_id)) {
                    return false;
                }
                drop_from(&mut v.blocks, |other| other.video_id == t.video_id);
                if on {
                    put(&mut v.blocks, t.clone(), true);
                }
                shows
            })
        };
        if changed == Some(true) {
            self.show_page();
        }
    }

    /// Lets somebody choose the playlist for a song.
    pub(super) fn choose_list(self: &Rc<Self>, t: Track) {
        if !self.has_account() {
            return;
        }
        // What was told before would lie over it.
        self.app.player.dismiss();
        let l = Lists::get(&self.window);
        l.set_song(if t.artist.is_empty() { t.title.clone() } else { format!("{} · {}", t.title, t.artist) }.into());
        l.set_changing(false);
        *self.putting.borrow_mut() = Some(t);
        l.set_open(true);
        self.ask_lists();
    }

    pub(super) fn ask_lists(self: &Rc<Self>) {
        let Some(id) = self.putting.borrow().as_ref().map(|t| t.video_id.clone()) else { return };
        let l = Lists::get(&self.window);
        l.set_all(ModelRc::default());
        l.set_note("".into());
        l.set_can_retry(false);
        l.set_asking(true);
        let (app, asked) = (self.app.clone(), id.clone());
        spawn(
            move || app.account.playlists(&asked),
            move |ui, r| {
                if !ui.puts(&id) {
                    return;
                }
                let l = Lists::get(&ui.window);
                l.set_asking(false);
                match r {
                    Ok(all) => {
                        let choice = |c: &Card| Choice {
                            id: c.id.as_str().into(),
                            title: c.title.as_str().into(),
                            about: c.subtitle.as_str().into(),
                            thumb: c.thumb.as_str().into(),
                        };
                        l.set_all(ModelRc::new(VecModel::from_iter(all.iter().map(choice))));
                    }
                    Err(e) => {
                        l.set_note(e.to_string().into());
                        l.set_can_retry(e.retryable());
                    }
                }
            },
        );
    }

    /// Whether that song is the one a playlist is being chosen for.
    fn puts(&self, id: &str) -> bool {
        self.putting.borrow().as_ref().is_some_and(|t| t.video_id == id)
    }

    pub(super) fn close_lists(&self) {
        if self.putting.borrow_mut().take().is_some() {
            Lists::get(&self.window).set_open(false);
            self.window.invoke_take_keys();
        }
    }

    /// Puts the song into the playlist that was chosen, or into a new one of that name.
    pub(super) fn put_in(self: &Rc<Self>, list: Option<String>, name: String) {
        let Some(t) = self.putting.borrow().clone() else { return };
        let l = Lists::get(&self.window);
        let name = name.trim().to_string();
        if name.is_empty() || l.get_changing() {
            return;
        }
        l.set_note("".into());
        l.set_can_retry(false);
        l.set_changing(true);
        let (app, who) = (self.app.clone(), self.app.account.profile());
        let (id, into, title) = (t.video_id.clone(), list.clone(), name.clone());
        spawn(
            move || match into {
                Some(list) => app.account.add(&list, &id).map(Some),
                None => app.account.new_playlist(&title, &id).map(|_| None),
            },
            move |ui, r| {
                if ui.app.account.profile() != who {
                    return;
                }
                let waits = ui.puts(&t.video_id);
                let l = Lists::get(&ui.window);
                if waits {
                    l.set_changing(false);
                }
                match r {
                    Ok(change) => {
                        if waits {
                            ui.close_lists();
                        }
                        ui.tell(&match &change {
                            Some(_) => format!("“{}” is in “{name}” now.", t.title),
                            None => format!("“{name}” is a new playlist, with “{}” in it.", t.title),
                        });
                        if let (Some(list), Some(change)) = (list, change) {
                            ui.changed(&list, change, Some(t));
                        }
                        ui.refresh_lists();
                    }
                    Err(e) if waits => l.set_note(e.to_string().into()),
                    Err(e) => ui.app.player.say(&format!("“{}” is not in “{name}”: {e}", t.title)),
                }
            },
        );
    }

    /// Takes a song out of the playlist that shows.
    pub(super) fn take_out(self: &Rc<Self>, t: Track) {
        let list = match &self.views.borrow().now().place {
            Place::Page(CardKind::Playlist, id) if !t.entry.is_empty() => id.clone(),
            _ => return,
        };
        if !self.likes.borrow_mut().changing.insert(t.entry.clone()) {
            return;
        }
        let (app, who) = (self.app.clone(), self.app.account.profile());
        let (from, id, entry) = (list.clone(), t.video_id.clone(), t.entry.clone());
        spawn(
            move || app.account.take_out(&from, &id, &entry),
            move |ui, r| {
                ui.likes.borrow_mut().changing.remove(&t.entry);
                if ui.app.account.profile() != who {
                    return;
                }
                match r {
                    Ok(change) => {
                        ui.changed(&list, change, None);
                        ui.tell(&format!("“{}” is out of the playlist.", t.title));
                        ui.refresh_lists();
                    }
                    Err(e) => ui.app.player.say(&format!("“{}” is still in the playlist: {e}", t.title)),
                }
            },
        );
    }

    /// Brings the open page of a playlist up to date: `new` is in it now, or the entry is not any more.
    fn changed(self: &Rc<Self>, list: &str, change: Change, new: Option<Track>) {
        let shows = {
            let mut views = self.views.borrow_mut();
            let place = playlist(list);
            let shows = views.now().place == place;
            let Some(v) = views.find(&place).filter(|v| v.loaded_at.is_some()) else { return };
            match new {
                // Those that are still to come have it at their end.
                Some(_) if v.more.is_some() => {}
                Some(t) => put(&mut v.blocks, Track { entry: change.entry, ..t }, false),
                None => drop_from(&mut v.blocks, |t| t.entry == change.entry),
            }
            if let Some(about) = change.about {
                v.subtitle = about;
            }
            shows
        };
        if shows {
            self.show_page();
        }
    }

    /// Asks for the account's playlists again, where Home and Library show them.
    fn refresh_lists(self: &Rc<Self>) {
        let (app, who) = (self.app.clone(), self.app.account.profile());
        spawn(
            move || app.catalog.library(LibraryList::Playlists),
            move |ui, r| {
                let cards = match r {
                    Ok(cards) if ui.app.account.profile() == who => cards,
                    Ok(_) => return,
                    Err(e) => return log::line(&format!("playlists not read again: {e}")),
                };
                let shows = {
                    let mut views = ui.views.borrow_mut();
                    for place in [Place::Home, Place::Library] {
                        if let Some(v) = views.find(&place) {
                            renew_lists(&mut v.blocks, &cards);
                        }
                    }
                    matches!(views.now().place, Place::Home | Place::Library)
                };
                if shows {
                    ui.show_page();
                }
            },
        );
    }
}

/// Replaces the playlists in Library's block and Home's strip. Liked songs stay in front.
fn renew_lists(blocks: &mut [Block], cards: &[Card]) {
    let renew = |items: &mut Vec<Item>| {
        items.retain(|i| matches!(i, Item::Card(c) if c.id == "LM"));
        items.extend(cards.iter().cloned().map(Item::Card));
    };
    for b in blocks {
        match &mut b.items {
            Items::Cards(c) if b.title == "Playlists" => {
                c.retain(|c| c.id == "LM");
                c.extend(cards.iter().cloned());
            }
            Items::Strip(s) if b.title == "Your playlists" => {
                renew(&mut s.items);
                if let Some(m) = &mut b.more {
                    renew(&mut m.items);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::Shelf,
        ui::views::{home, library_sections},
    };

    fn t(id: &str) -> Track {
        Track { video_id: id.into(), ..Track::default() }
    }

    #[test]
    fn a_refused_like_is_taken_back() {
        let mut l = Likes::default();
        assert!(l.wants("a") && !l.wants("a") && !l.wants(""));
        let before = l.begin("a", true).unwrap();
        assert!(l.has("a") && l.begin("a", false).is_none(), "one change at a time");
        l.learn("a", false);
        assert!(l.has("a"), "an answer from before the change is old");
        l.end("a", Some(before));
        assert!(!l.has("a") && l.known.is_empty(), "nobody knew, and still nobody does");
        l.learn("a", true);
        let before = l.begin("a", false).unwrap();
        l.end("a", Some(before));
        assert!(l.has("a"));
        l.begin("a", false).unwrap();
        l.end("a", None);
        assert!(!l.has("a") && l.begin("a", true).is_some());
    }

    #[test]
    fn pages_tell_what_is_liked() {
        let mut l = Likes::default();
        let of = |id: &str, liked| Track { liked, ..t(id) };
        l.learn_from([of("a", Some(true)), of("b", Some(false)), of("c", None)].iter());
        assert_eq!((l.has("a"), l.has("b"), l.known.contains_key("c")), (true, false, false));
        assert!(!l.wants("a") && l.wants("c"), "only what nobody knows is asked for");
    }

    #[test]
    fn songs_come_into_a_list_and_go() {
        let ids = |b: &[Block]| b[0].tracks().iter().map(|t| t.video_id.clone()).collect::<String>();
        let mut b = vec![];
        put(&mut b, t("a"), false);
        put(&mut b, t("b"), false);
        put(&mut b, t("c"), true);
        assert_eq!(ids(&b), "cab");
        drop_from(&mut b, |t| t.video_id == "a");
        assert_eq!(ids(&b), "cb");
    }

    #[test]
    fn a_new_playlist_shows_on_home_and_in_the_library() {
        let card = |id: &str| Card {
            kind: CardKind::Playlist,
            id: id.into(),
            title: id.into(),
            subtitle: String::new(),
            thumb: String::new(),
        };
        let other =
            Shelf { title: "Mixes".into(), items: vec![Item::Card(card("M"))], covers: true, ..Shelf::default() };
        let mut h = home(vec![other], Some(vec![card("P1")]));
        renew_lists(&mut h, &[card("P2"), card("P1")]);
        let ids = |items: &[Item]| {
            items.iter().map(|i| if let Item::Card(c) = i { c.id.clone() } else { String::new() }).collect::<Vec<_>>()
        };
        let strip = |b: &Block| if let Items::Strip(s) = &b.items { ids(&s.items) } else { vec![] };
        assert_eq!((strip(&h[0]), strip(&h[1])), (vec!["LM".into(), "P2".into(), "P1".into()], vec!["M".to_string()]));
        assert_eq!(ids(&h[0].more.as_ref().unwrap().items).len(), 3);
        let mut l = library_sections(true, &[], &[]);
        renew_lists(&mut l, &[card("P2")]);
        let Items::Cards(c) = &l[1].items else { panic!() };
        assert_eq!(c.iter().map(|c| &*c.id).collect::<Vec<_>>(), ["LM", "P2"]);
    }
}
