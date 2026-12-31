//! What a month of listening comes to: the sums of its plays, and the few moments worth telling. Nothing is
//! guessed: what the plays do not say is left out.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap, HashSet},
};

use crate::plays::{Heard, Month, Song, moment};

/// The name of the recap, wherever somebody reads it.
pub const NAME: &str = "Afterglow";

/// How many of the songs, artists, albums and genres are named.
pub const NAMED: usize = 5;
/// With less than this a finished month is not offered by itself.
const LEAST_S: u32 = 30 * 60;
const LEAST_PLAYS: usize = 10;
/// The share of the time whose genre must be known before one is called the top one.
const GENRE_KNOWN: f32 = 0.5;
/// So often in one day is worth telling.
const ON_REPEAT: usize = 4;
/// The night, in minutes from midnight; and how much of it an artist needs.
const NIGHT_ENDS: u32 = 5 * 60;
const NIGHT_S: u32 = 20 * 60;
const NIGHT_PLAYS: usize = 4;
/// A new artist counts as found when there were this many plays, on several days, and enough was written down
/// before to know that it is new.
const FOUND_PLAYS: usize = 5;
const FOUND_DAYS: usize = 2;
const KNOWN_DAYS: usize = 10;
/// Loved, then dropped: so many plays, and then so many days without one.
const LOVED_PLAYS: usize = 6;
const DROPPED_DAYS: u32 = 10;

/// One play on the record of the month.
#[derive(Clone, PartialEq, Debug)]
pub struct Light {
    /// From 1.
    pub day: u32,
    /// Minutes since midnight.
    pub minute: u32,
    pub heard: u32,
    /// Of `Recap::songs`.
    pub song: usize,
}

/// A song, an artist or an album, and what of the month was theirs.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Top {
    pub name: String,
    /// Whose it is; empty for an artist.
    pub artist: String,
    /// The song whose cover stands for it, of `Recap::songs`.
    pub cover: usize,
    pub seconds: u32,
    pub plays: usize,
    /// Different ones.
    pub songs: usize,
    /// Which of `Recap::songs` are its own, for the lights.
    pub own: HashSet<usize>,
}

/// Something about the month that somebody may not have noticed.
#[derive(Clone, PartialEq, Debug)]
pub enum Moment {
    /// One song, so often in a day.
    Repeat { song: Top, day: u32, times: usize },
    /// Whom the hours after midnight belonged to.
    Night { artist: Top, seconds: u32 },
    /// An artist who was not heard before.
    Found { artist: Top, day: u32 },
    /// A song that was played much, and then not once.
    Dropped { song: Top, last: u32 },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Recap {
    pub month: Month,
    /// The day of today while the month is not over.
    pub today: Option<u32>,
    /// The day of the first play that was ever written down, if that is in this month and not at its begin.
    pub since: Option<u32>,
    pub songs: Vec<Song>,
    pub lights: Vec<Light>,
    pub seconds: u32,
    /// The time of the month before, if all of that was written down.
    pub before: Option<u32>,
    /// Different songs and artists.
    pub song_count: usize,
    pub artist_count: usize,
    /// Days with music, and the one with the most of it, with its seconds.
    pub days: usize,
    pub best_day: (u32, u32),
    /// The three hours in a row with the most music begin at this one.
    pub best_hour: u32,
    pub tracks: Vec<Top>,
    pub artists: Vec<Top>,
    pub albums: Vec<Top>,
    /// With their share of all the time, the largest first. Empty while too little is known.
    pub genres: Vec<(String, f32, HashSet<usize>)>,
    /// The share of the time whose genre nobody knows.
    pub unknown: f32,
    pub moments: Vec<Moment>,
}

/// What was heard before the month.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Earlier {
    artists: HashSet<String>,
    days: usize,
    /// The time of the month before, if all of that was written down.
    last: Option<u32>,
}

fn same(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Who a song is by: the first of its artists, for YouTube tells the page of that one only.
pub fn artist_key(s: &Song) -> String {
    s.artist_id.clone().filter(|id| !id.is_empty()).unwrap_or_else(|| same(&s.artist))
}

impl Earlier {
    /// `all` holds the months before `month`, the earliest first.
    pub fn of(month: Month, all: &[(Month, Heard)]) -> Earlier {
        let mut e = Earlier::default();
        for (_, h) in all {
            e.artists.extend(h.songs.iter().map(artist_key));
            e.days += h.plays.iter().map(|p| moment(p.at, p.offset).day).collect::<BTreeSet<_>>().len();
        }
        if let Some((m, h)) = all.last().filter(|(m, _)| m.next() == month) {
            let whole = all.len() > 1 || h.plays.first().is_some_and(|p| moment(p.at, p.offset).day <= 2);
            e.last = (whole && *m == month.previous()).then(|| h.plays.iter().map(|p| p.heard).sum());
        }
        e
    }
}

/// Sums up the plays by what `key` says of their song, the longest heard first. `None` leaves a song out.
fn tops(songs: &[Song], lights: &[Light], key: impl Fn(&Song) -> Option<String>) -> Vec<(String, Top)> {
    let keys: Vec<Option<String>> = songs.iter().map(key).collect();
    let mut place: HashMap<&str, usize> = HashMap::new();
    let mut all: Vec<(String, Top)> = vec![];
    let mut of_song: HashMap<usize, u32> = HashMap::new();
    for l in lights {
        let Some(k) = &keys[l.song] else { continue };
        let i = *place.entry(k).or_insert_with(|| {
            all.push((k.clone(), Top { cover: l.song, ..Top::default() }));
            all.len() - 1
        });
        let t = &mut all[i].1;
        t.seconds += l.heard;
        t.plays += 1;
        t.own.insert(l.song);
        let heard = of_song.entry(l.song).or_default();
        *heard += l.heard;
    }
    for (_, t) in &mut all {
        // The cover of what was heard the most; the earliest of equals.
        t.cover = t.own.iter().copied().max_by_key(|s| (of_song[s], Reverse(*s))).unwrap_or(t.cover);
        t.songs = t.own.iter().map(|&s| song_key(&songs[s])).collect::<HashSet<_>>().len();
    }
    // Stable, so of equals the one that was heard first stays first.
    all.sort_by_key(|(_, t)| Reverse(t.seconds));
    all
}

/// The song and its video are one song.
fn song_key(s: &Song) -> String {
    format!("{}\n{}", same(&s.title), same(&s.artist))
}

fn plain(all: Vec<(String, Top)>) -> impl Iterator<Item = Top> {
    all.into_iter().map(|(_, t)| t)
}

/// Whether a finished month is worth offering by itself.
pub fn enough(h: &Heard) -> bool {
    h.plays.len() >= LEAST_PLAYS && h.plays.iter().map(|p| p.heard).sum::<u32>() >= LEAST_S
}

impl Recap {
    /// `None` for a month without a play. `today` is the day while the month is not over, and `genre` tells the
    /// genre of who has that `artist_key`.
    pub fn of(
        month: Month,
        h: Heard,
        earlier: &Earlier,
        today: Option<u32>,
        genre: impl Fn(&str) -> Option<String>,
    ) -> Option<Recap> {
        let light = |p: &crate::plays::Play| {
            let m = moment(p.at, p.offset);
            Light { day: m.day, minute: m.minute, heard: p.heard, song: p.song }
        };
        let lights: Vec<Light> = h.plays.iter().map(light).collect();
        let first = lights.first()?.day;
        let mut songs = h.songs;
        // Without a page of its own, an artist of the same name is the one that has one.
        let pages: HashMap<String, String> =
            songs.iter().filter_map(|s| Some((same(&s.artist), s.artist_id.clone()?))).collect();
        for s in songs.iter_mut().filter(|s| s.artist_id.is_none()) {
            s.artist_id = pages.get(&same(&s.artist)).cloned();
        }
        let seconds: u32 = lights.iter().map(|l| l.heard).sum();

        let mut tracks: Vec<Top> = plain(tops(&songs, &lights, |s| Some(song_key(s)))).collect();
        tracks.sort_by_key(|t| Reverse((t.plays, t.seconds)));
        for t in &mut tracks {
            (t.name, t.artist) = (songs[t.cover].title.clone(), songs[t.cover].artist.clone());
        }
        let by_artist = tops(&songs, &lights, |s| Some(artist_key(s)).filter(|k| !k.is_empty()));
        let artists: Vec<Top> = by_artist.iter().map(|(_, t)| named(&songs, t)).collect();
        // One song is no album, though YouTube calls a single one, too.
        let album = |s: &Song| {
            let name = Some(same(&s.album)).filter(|a| !a.is_empty())?;
            Some(s.album_id.clone().unwrap_or_else(|| format!("{name}\n{}", artist_key(s))))
        };
        let albums = plain(tops(&songs, &lights, album)).filter(|t| t.songs > 1).map(|mut t| {
            t.name = songs[t.cover].album.clone();
            t.artist = named(&songs, &t).name;
            t
        });
        let albums: Vec<Top> = albums.collect();

        let mut by_day = vec![0u32; month.days() as usize + 1];
        // Each second in the hour it was heard, as if nobody had paused.
        let mut by_hour = [0u32; 24];
        for l in &lights {
            by_day[l.day as usize] += l.heard;
            let (mut at, mut left) = (l.minute * 60, l.heard);
            while left > 0 {
                let part = left.min(3600 - at % 3600);
                by_hour[(at / 3600 % 24) as usize] += part;
                (at, left) = (at + part, left - part);
            }
        }
        let day = (1..by_day.len()).max_by_key(|&d| (by_day[d], Reverse(d))).unwrap_or(1);
        let three = |h: usize| (0..3).map(|i| by_hour[(h + i) % 24]).sum::<u32>();
        let best_hour = (0..24).max_by_key(|&h| (three(h), by_hour[(h + 1) % 24], Reverse(h))).unwrap_or(0) as u32;

        let (genres, unknown) = genres(&by_artist, seconds, genre);
        let mut r = Recap {
            month,
            today,
            since: Some(first).filter(|d| *d > 1 && earlier.days == 0),
            seconds,
            before: earlier.last.filter(|_| today.is_none()),
            song_count: tracks.len(),
            artist_count: artists.len(),
            days: by_day.iter().filter(|s| **s > 0).count(),
            best_day: (day as u32, by_day[day]),
            best_hour,
            tracks,
            artists,
            albums,
            genres,
            unknown,
            moments: vec![],
            songs,
            lights,
        };
        r.moments = r.find_moments(&by_artist, earlier);
        Some(r)
    }

    /// The last day that the month has, or has so far.
    pub fn last_day(&self) -> u32 {
        self.today.unwrap_or(self.month.days())
    }

    /// Seconds that one of the songs was heard.
    pub fn heard(&self, song: usize) -> u32 {
        self.lights.iter().filter(|l| l.song == song).map(|l| l.heard).sum()
    }

    fn of_own<'a>(&'a self, t: &'a Top) -> impl Iterator<Item = &'a Light> {
        self.lights.iter().filter(|l| t.own.contains(&l.song))
    }

    fn find_moments(&self, by_artist: &[(String, Top)], earlier: &Earlier) -> Vec<Moment> {
        let mut out = vec![];
        // Of the most played songs only: the others cannot win.
        let on_a_day = self.tracks.iter().filter(|t| t.plays >= ON_REPEAT).flat_map(|t| {
            let mut days: HashMap<u32, usize> = HashMap::new();
            self.of_own(t).for_each(|l| *days.entry(l.day).or_default() += 1);
            days.into_iter().map(move |(day, times)| (times, Reverse(day), t))
        });
        if let Some((times, Reverse(day), t)) = on_a_day.max_by_key(|(n, d, _)| (*n, *d)).filter(|d| d.0 >= ON_REPEAT) {
            out.push(Moment::Repeat { song: t.clone(), day, times });
        }

        let night: Vec<Light> = self.lights.iter().filter(|l| l.minute < NIGHT_ENDS).cloned().collect();
        let nights = tops(&self.songs, &night, |s| Some(artist_key(s)).filter(|k| !k.is_empty()));
        if let Some((_, t)) = nights.first().filter(|(k, t)| {
            // Whom the whole month belonged to is no surprise.
            by_artist.first().is_none_or(|a| a.0 != *k) && t.seconds >= NIGHT_S && t.plays >= NIGHT_PLAYS
        }) {
            out.push(Moment::Night { artist: named(&self.songs, t), seconds: t.seconds });
        }

        if earlier.days >= KNOWN_DAYS {
            let new = by_artist.iter().filter(|(k, _)| !earlier.artists.contains(k)).map(|(_, t)| t);
            let days = |t: &Top| self.of_own(t).map(|l| l.day).collect::<BTreeSet<_>>();
            if let Some(t) = new.filter(|t| t.plays >= FOUND_PLAYS).find(|t| days(t).len() >= FOUND_DAYS) {
                let day = days(t).first().copied().unwrap_or(1);
                out.push(Moment::Found { artist: named(&self.songs, t), day });
            }
        }

        // Somebody who stopped listening at all dropped no song.
        let end = self.lights.last().map_or(0, |l| l.day);
        let told = |t: &&Top| !matches!(out.first(), Some(Moment::Repeat { song, .. }) if song.cover == t.cover);
        let dropped = self.tracks.iter().filter(|t| t.plays >= LOVED_PLAYS).filter(told).find_map(|t| {
            let last = self.of_own(t).last()?.day;
            (last + DROPPED_DAYS <= end).then_some((t, last))
        });
        if let Some((t, last)) = dropped {
            out.push(Moment::Dropped { song: t.clone(), last });
        }
        out
    }
}

/// An artist under the shortest of the names that the songs have: with guests it is longer.
fn named(songs: &[Song], t: &Top) -> Top {
    let names = t.own.iter().map(|&s| &songs[s].artist);
    let name = names.min_by_key(|n| (n.chars().count(), n.to_string())).cloned().unwrap_or_default();
    Top { name, ..t.clone() }
}

type Genres = (Vec<(String, f32, HashSet<usize>)>, f32);

fn genres(by_artist: &[(String, Top)], seconds: u32, genre: impl Fn(&str) -> Option<String>) -> Genres {
    let mut all: Vec<(String, u32, HashSet<usize>)> = vec![];
    for (key, t) in by_artist {
        let Some(name) = genre(key) else { continue };
        match all.iter_mut().find(|g| g.0 == name) {
            Some(g) => {
                g.1 += t.seconds;
                g.2.extend(&t.own);
            }
            None => all.push((name, t.seconds, t.own.clone())),
        }
    }
    all.sort_by_key(|g| Reverse(g.1));
    let whole = seconds.max(1) as f32;
    let known = all.iter().map(|g| g.1).sum::<u32>() as f32 / whole;
    if known < GENRE_KNOWN {
        return (vec![], 1.0 - known);
    }
    (all.into_iter().map(|(n, s, own)| (n, s as f32 / whole, own)).collect(), (1.0 - known).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plays::Play;

    /// 1 December 2026, 00:00 UTC.
    const DECEMBER: u64 = 1_796_083_200;
    const M: Month = Month { year: 2026, month: 12 };

    fn song(title: &str, artist: &str, album: &str) -> Song {
        Song {
            id: format!("{title}{artist}"),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            ..Song::default()
        }
    }

    /// Plays as (song, day, hour, seconds heard).
    fn heard(songs: Vec<Song>, plays: &[(usize, u32, u32, u32)]) -> Heard {
        let at = |day: u32, hour: u32| DECEMBER + u64::from((day - 1) * 86_400 + hour * 3600);
        let mut n = 0;
        let mut plays: Vec<Play> = plays
            .iter()
            .map(|&(song, day, hour, heard)| {
                n += 1;
                Play { song, at: at(day, hour) + n, offset: 0, heard }
            })
            .collect();
        plays.sort_by_key(|p| p.at);
        Heard { songs, plays }
    }

    fn of(h: Heard, earlier: &Earlier) -> Recap {
        Recap::of(M, h, earlier, None, |_| None).unwrap()
    }

    fn names(all: &[Top]) -> Vec<&str> {
        all.iter().map(|t| &*t.name).collect()
    }

    #[test]
    fn nothing_heard_is_no_recap() {
        assert_eq!(Recap::of(M, Heard::default(), &Earlier::default(), None, |_| None), None);
        assert!(!enough(&heard(vec![song("a", "A", "")], &[(0, 1, 1, 9000)])), "one long play");
        assert!(!enough(&heard(vec![song("a", "A", "")], &[(0, 1, 1, 30); 10])));
        assert!(enough(&heard(vec![song("a", "A", "")], &[(0, 1, 1, 200); 10])));
    }

    #[test]
    fn songs_go_by_plays_and_artists_by_time() {
        let songs = vec![song("a", "A", ""), song("b", "B", ""), song("c", "C", "")];
        let r =
            of(heard(songs, &[(0, 1, 9, 100), (0, 2, 9, 100), (1, 3, 9, 900), (2, 3, 9, 950)]), &Earlier::default());
        assert_eq!(names(&r.tracks), ["a", "c", "b"], "of equals, the one that was heard longer");
        assert_eq!(names(&r.artists), ["C", "B", "A"]);
        assert_eq!((r.seconds, r.song_count, r.artist_count, r.days), (2050, 3, 3, 3));
        assert_eq!(r.best_day, (3, 1850));
    }

    #[test]
    fn of_equals_the_first_heard_leads() {
        let songs = vec![song("b", "B", ""), song("a", "A", "")];
        let r = of(heard(songs, &[(1, 1, 9, 100), (0, 2, 9, 100)]), &Earlier::default());
        assert_eq!((names(&r.artists), r.best_day.0), (vec!["A", "B"], 1));
    }

    #[test]
    fn guests_and_videos_do_not_split_an_artist_or_a_song() {
        let by = |mut s: Song, id: Option<&str>| {
            s.artist_id = id.map(Into::into);
            s
        };
        let songs = vec![
            by(song("One", "Hindia & Somebody", ""), Some("UC1")),
            by(song("Two", "Hindia", ""), Some("UC1")),
            by(Song { id: "video".into(), ..song("two", "hindia ", "") }, None),
            by(song("Other", "White Shoes & The Couples Company", ""), None),
        ];
        let r = of(heard(songs, &[(0, 1, 9, 100), (1, 1, 10, 90), (2, 2, 9, 80), (3, 3, 9, 50)]), &Earlier::default());
        assert_eq!(names(&r.artists), ["Hindia", "White Shoes & The Couples Company"]);
        assert_eq!((r.artists[0].plays, r.artists[0].songs), (3, 2));
        assert_eq!((&*r.tracks[0].name, r.tracks[0].plays, r.song_count), ("Two", 2, 3));
    }

    #[test]
    fn an_album_needs_a_name_and_more_than_one_song() {
        let single = song("Single", "A", "Single");
        let songs = vec![single, song("x", "B", "LP"), song("y", "B", "LP"), song("no album", "C", "")];
        let plays = [(0, 1, 9, 9000), (1, 1, 9, 100), (2, 2, 9, 100), (3, 3, 9, 9000)];
        let r = of(heard(songs, &plays), &Earlier::default());
        assert_eq!(names(&r.albums), ["LP"]);
        assert_eq!((&*r.albums[0].artist, r.albums[0].songs), ("B", 2));
    }

    #[test]
    fn genres_are_told_only_where_most_is_known() {
        let songs = || vec![song("a", "A", ""), song("b", "B", ""), song("c", "C", "")];
        let plays = [(0, 1, 9, 600), (1, 1, 9, 300), (2, 1, 9, 100)];
        let by = |known: &'static [(&str, &str)]| {
            let genre = move |k: &str| known.iter().find(|(a, _)| *a == k).map(|(_, g)| g.to_string());
            Recap::of(M, heard(songs(), &plays), &Earlier::default(), None, genre).unwrap()
        };
        let r = by(&[("a", "Jazz"), ("b", "Rock")]);
        let shares: Vec<_> = r.genres.iter().map(|(n, s, _)| (&**n, (s * 100.0).round())).collect();
        assert_eq!(shares, [("Jazz", 60.0), ("Rock", 30.0)]);
        assert!((r.unknown - 0.1).abs() < 0.001);
        assert!(by(&[("b", "Rock"), ("c", "Jazz")]).genres.is_empty(), "less than half is known");
    }

    #[test]
    fn hours_go_round_midnight() {
        let songs = vec![song("a", "A", "")];
        let r = of(heard(songs, &[(0, 1, 23, 7200), (0, 5, 0, 3000), (0, 9, 12, 3000)]), &Earlier::default());
        assert_eq!(r.best_hour, 23, "23 to 2, with the most in the middle");
    }

    #[test]
    fn moments_are_found_and_not_made_up() {
        let songs = || vec![song("loop", "A", ""), song("night", "N", ""), song("new", "F", ""), song("gone", "A", "")];
        let mut plays = vec![(0, 3, 14, 200); 6];
        plays.extend([[(3, 1, 14, 300); 3], [(3, 2, 14, 300); 3]].concat());
        plays.extend([(1, 5, 2, 400), (1, 6, 1, 400), (1, 7, 4, 400), (1, 8, 0, 400)]);
        plays.extend([(2, 9, 12, 100), (2, 10, 12, 100), (2, 20, 12, 100), (2, 21, 12, 100), (2, 22, 12, 100)]);
        let earlier = Earlier { artists: ["a".into(), "n".into()].into(), days: KNOWN_DAYS, last: None };
        let r = of(heard(songs(), &plays), &earlier);
        let [
            Moment::Repeat { day: 3, times: 6, .. },
            Moment::Night { artist, seconds: 1600 },
            Moment::Found { artist: found, day: 9 },
            Moment::Dropped { song, last: 2 },
        ] = &r.moments[..]
        else {
            panic!("{:?}", r.moments)
        };
        assert_eq!((&*artist.name, &*found.name, &*song.name), ("N", "F", "gone"));

        // Whom the month belonged to anyway is no surprise at night, and no song is told twice.
        plays.retain(|p| p.0 != 3);
        let r = of(heard(songs(), &plays), &earlier);
        assert!(matches!(&r.moments[..], [Moment::Repeat { .. }, Moment::Found { .. }]), "{:?}", r.moments);

        // With nothing written down before, nobody knows who is new.
        let r = of(heard(songs(), &plays), &Earlier::default());
        assert!(!r.moments.iter().any(|m| matches!(m, Moment::Found { .. })));
        // Few plays, and a listener who stopped altogether.
        let r = of(heard(songs(), &[(0, 3, 14, 200); 3]), &earlier);
        assert!(r.moments.is_empty(), "{:?}", r.moments);
        let r = of(heard(songs(), &[(0, 3, 14, 200), (0, 4, 14, 200)].repeat(3)), &earlier);
        assert!(!r.moments.iter().any(|m| matches!(m, Moment::Dropped { .. })));
    }

    #[test]
    fn a_month_is_compared_only_with_a_whole_one() {
        let november = Month { year: 2026, month: 11 };
        let at = |day: u64| Heard {
            songs: vec![song("a", "A", "")],
            plays: vec![Play { song: 0, at: DECEMBER - 30 * 86_400 + (day - 1) * 86_400, offset: 0, heard: 700 }],
        };
        assert_eq!(Earlier::of(M, &[(november, at(1))]).last, Some(700));
        assert_eq!(Earlier::of(M, &[(november, at(20))]).last, None, "it was written down from the 20th on");
        assert_eq!(Earlier::of(M, &[(november.previous(), at(1)), (november, at(20))]).last, Some(700));
        assert_eq!(Earlier::of(M, &[(november.previous(), at(1))]).last, None, "of October");
        let r = of(heard(vec![song("a", "A", "")], &[(0, 14, 9, 100)]), &Earlier::default());
        assert_eq!(r.since, Some(14));
        assert_eq!(of(heard(vec![song("a", "A", "")], &[(0, 1, 9, 100)]), &Earlier::default()).since, None);
    }
}
