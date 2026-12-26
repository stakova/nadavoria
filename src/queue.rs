//! What plays next: the queue, its shuffled order and repeat.

use serde::{Deserialize, Serialize};

use crate::model::Track;

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, from = "Saved")]
pub struct Queue {
    items: Vec<Track>,
    /// Indexes of `items` in the order they play.
    order: Vec<usize>,
    /// The current place in `order`.
    pos: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
    #[serde(skip)]
    seed: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Saved {
    items: Vec<Track>,
    order: Vec<usize>,
    pos: Option<usize>,
    shuffle: bool,
    repeat: Repeat,
}

impl From<Saved> for Queue {
    fn from(s: Saved) -> Queue {
        let n = s.items.len();
        let mut seen = s.order.clone();
        seen.sort();
        let good = seen.into_iter().eq(0..n) && s.pos.is_none_or(|p| p < n);
        let (order, pos) = if good { (s.order, s.pos) } else { ((0..n).collect(), None) };
        Queue { items: s.items, order, pos, shuffle: s.shuffle && good, repeat: s.repeat, seed: 0 }
    }
}

impl Queue {
    pub fn items(&self) -> &[Track] {
        &self.items
    }

    pub fn current_index(&self) -> Option<usize> {
        self.pos.map(|p| self.order[p])
    }

    pub fn current(&self) -> Option<&Track> {
        self.current_index().map(|i| &self.items[i])
    }

    /// Replaces the queue; `start` becomes current.
    pub fn set(&mut self, items: Vec<Track>, start: usize) {
        self.pos = (!items.is_empty()).then(|| start.min(items.len() - 1));
        self.order = (0..items.len()).collect();
        self.items = items;
        if self.shuffle {
            self.mix();
        }
    }

    /// Puts a track right after the current one.
    pub fn play_next(&mut self, t: Track) {
        let (i, p) = match (self.current_index(), self.pos) {
            (Some(i), Some(p)) => (i + 1, p + 1),
            _ => (0, 0),
        };
        for o in &mut self.order {
            *o += usize::from(*o >= i);
        }
        self.items.insert(i, t);
        self.order.insert(p, i);
    }

    pub fn append(&mut self, t: Vec<Track>) {
        self.order.extend(self.items.len()..self.items.len() + t.len());
        self.items.extend(t);
    }

    /// Adds the rest of the list the queue was made from, mixed in when shuffled.
    pub fn more(&mut self, t: Vec<Track>) {
        let old = self.items.len();
        self.append(t);
        if self.shuffle {
            let first = self.pos.map_or(0, |p| p + 1);
            for i in (old.max(first)..self.order.len()).rev() {
                self.order.remove(i);
            }
            for i in old..self.items.len() {
                let at = first + self.random() as usize % (self.order.len() - first + 1);
                self.order.insert(at, i);
            }
        }
    }

    /// Takes `items()[i]` out. When it is the current one, what follows it becomes current.
    pub fn remove(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        self.items.remove(i);
        let gone = self.order.iter().position(|o| *o == i).unwrap_or(0);
        self.order.remove(gone);
        for o in &mut self.order {
            *o -= usize::from(*o > i);
        }
        self.pos = match self.pos {
            _ if self.items.is_empty() => None,
            Some(p) if gone < p => Some(p - 1),
            Some(p) => Some(p.min(self.items.len() - 1)),
            None => None,
        };
    }

    pub fn clear(&mut self) {
        self.set(vec![], 0);
    }

    /// Makes `items()[i]` current.
    pub fn jump(&mut self, i: usize) -> Option<&Track> {
        self.pos = Some(self.order.iter().position(|o| *o == i)?);
        self.current()
    }

    fn next_pos(&self, by_user: bool) -> Option<usize> {
        let n = self.order.len();
        match self.pos {
            _ if n == 0 => None,
            None => Some(0),
            Some(p) if self.repeat == Repeat::One && !by_user => Some(p),
            Some(p) if p + 1 < n => Some(p + 1),
            Some(_) if self.repeat != Repeat::Off => Some(0),
            Some(_) => None,
        }
    }

    /// Goes on to the next track: at the end of one, or when the user skips. At the end of the
    /// queue the current track stays.
    pub fn advance(&mut self, by_user: bool) -> Option<&Track> {
        self.pos = Some(self.next_pos(by_user)?);
        self.current()
    }

    /// The track that plays after all others.
    pub fn end(&self) -> Option<&Track> {
        self.order.last().map(|i| &self.items[*i])
    }

    /// What `advance(false)` would give.
    pub fn peek_next(&self) -> Option<&Track> {
        self.next_pos(false).map(|p| &self.items[self.order[p]])
    }

    pub fn back(&mut self) -> Option<&Track> {
        self.pos = self.pos.map(|p| p.saturating_sub(1));
        self.current()
    }

    pub fn set_shuffle(&mut self, on: bool, seed: u64) {
        self.shuffle = on;
        if on {
            self.seed = seed;
            self.mix();
        } else {
            self.pos = self.current_index();
            self.order = (0..self.items.len()).collect();
        }
    }

    /// Shuffles the order, with the current track first.
    fn mix(&mut self) {
        let current = self.current_index();
        self.order = (0..self.items.len()).collect();
        for i in (1..self.order.len()).rev() {
            let r = self.random() as usize % (i + 1);
            self.order.swap(i, r);
        }
        if let Some(c) = current {
            let at = self.order.iter().position(|o| *o == c).unwrap_or(0);
            self.order.swap(0, at);
            self.pos = Some(0);
        }
    }

    /// splitmix64.
    fn random(&mut self) -> u64 {
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str) -> Track {
        Track { video_id: id.into(), ..Track::default() }
    }
    fn q(ids: &str, start: usize) -> Queue {
        let mut q = Queue::default();
        q.set(ids.chars().map(|c| t(&c.to_string())).collect(), start);
        q
    }
    fn id(t: Option<&Track>) -> &str {
        t.map_or("-", |t| &t.video_id)
    }

    #[test]
    fn repeat_modes() {
        let mut a = q("abc", 2);
        assert_eq!(id(a.advance(false)), "-");
        assert_eq!(id(a.current()), "c");
        a.repeat = Repeat::All;
        assert_eq!(id(a.advance(false)), "a");
        a.repeat = Repeat::One;
        assert_eq!(id(a.advance(false)), "a");
        assert_eq!(id(a.advance(true)), "b");
        assert_eq!(id(a.back()), "a");
    }

    #[test]
    fn a_user_can_skip_past_the_end_of_repeat_one() {
        let mut a = q("ab", 1);
        a.repeat = Repeat::One;
        assert_eq!(id(a.advance(true)), "a");
    }

    #[test]
    fn shuffle_plays_each_once_and_unshuffles_in_place() {
        let ids = "abcdefghij";
        let mut a = q(ids, 3);
        a.set_shuffle(true, 42);
        assert_eq!(id(a.current()), "d");
        let mut played = vec![id(a.current()).to_string()];
        while let Some(t) = a.advance(false) {
            played.push(t.video_id.clone());
        }
        assert_ne!(played.concat(), "defghijabc");
        let mut sorted = played.clone();
        sorted.sort();
        assert_eq!(sorted.concat(), ids);
        a.jump(4);
        a.set_shuffle(false, 0);
        assert_eq!(id(a.current()), "e");
        assert_eq!(id(a.advance(false)), "f");
    }

    #[test]
    fn a_new_queue_while_shuffling_starts_where_asked() {
        let mut a = q("ab", 0);
        a.set_shuffle(true, 7);
        a.set("uvwxyz".chars().map(|c| t(&c.to_string())).collect(), 4);
        assert_eq!(id(a.current()), "y");
        assert_eq!(std::iter::from_fn(|| a.advance(false).map(|_| ())).count(), 5);
    }

    #[test]
    fn removing_keeps_the_right_track() {
        let mut a = q("abcd", 2);
        a.remove(0);
        assert_eq!((id(a.current()), a.current_index()), ("c", Some(1)));
        a.remove(2);
        assert_eq!(id(a.current()), "c");
        let mut a = q("abcd", 1);
        a.remove(1);
        assert_eq!(id(a.current()), "c");
        let mut a = q("ab", 1);
        a.remove(1);
        assert_eq!(id(a.current()), "a");
        a.remove(0);
        assert_eq!((id(a.current()), a.current_index()), ("-", None));
        a.remove(9);
    }

    #[test]
    fn adding() {
        let mut a = q("ab", 0);
        a.play_next(t("x"));
        a.append(vec![t("y")]);
        assert_eq!(a.items().iter().map(|t| &*t.video_id).collect::<String>(), "axby");
        assert_eq!(id(a.advance(false)), "x");
        let mut e = Queue::default();
        e.append(vec![t("z")]);
        assert_eq!(id(e.current()), "-");
        assert_eq!(id(e.advance(true)), "z");
    }

    #[test]
    fn peek_is_what_advance_gives() {
        for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
            for shuffle in [false, true] {
                let mut a = q("abcde", 1);
                a.repeat = repeat;
                a.set_shuffle(shuffle, 5);
                for _ in 0..12 {
                    let peek = id(a.peek_next()).to_string();
                    assert_eq!(peek, id(a.advance(false)));
                }
            }
        }
    }

    #[test]
    fn empty_is_quiet() {
        let mut a = Queue::default();
        a.set_shuffle(true, 1);
        a.repeat = Repeat::All;
        assert!(a.advance(true).is_none() && a.back().is_none() && a.peek_next().is_none() && a.jump(0).is_none());
        a.remove(0);
        a.clear();
        a.set(vec![], 3);
        assert!(a.current().is_none());
    }

    #[test]
    fn saved_and_read_back() {
        let mut a = q("abc", 1);
        a.set_shuffle(true, 3);
        a.advance(false);
        let b: Queue = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!((id(b.current()), b.shuffle), (id(a.current()), true));
        for bad in [
            r#"{"items":[{}],"order":[7],"pos":0}"#,
            r#"{"items":[{}],"order":[0],"pos":9}"#,
            r#"{"items":[{},{}],"order":[0,0],"pos":1}"#,
        ] {
            let b: Queue = serde_json::from_str(bad).unwrap();
            assert_eq!(b.current_index(), None);
            assert_eq!(b.order.len(), b.items.len());
        }
    }

    #[test]
    fn the_rest_of_a_shuffled_list_is_shuffled_in() {
        let mut a = q("abcde", 0);
        a.set_shuffle(true, 7);
        a.advance(true);
        let (now, before) = (id(a.current()).to_string(), a.order[..2].to_vec());
        a.more(q("fghijklmnopqrst", 0).items);
        assert_eq!((id(a.current()), &a.order[..2]), (now.as_str(), &before[..]));
        let late = a.order[2..5].iter().any(|i| *i > 4) || a.order[17..].iter().any(|i| *i < 5);
        assert!(late, "{:?}", a.order);
        assert_ne!(a.order[5..], (5..20).collect::<Vec<_>>()[..]);
        let mut all = a.order.clone();
        all.sort();
        assert!(all.into_iter().eq(0..20));
        // In order when not shuffled.
        let mut b = q("ab", 0);
        b.more(q("cd", 0).items);
        assert_eq!(b.order, [0, 1, 2, 3]);
    }
}
