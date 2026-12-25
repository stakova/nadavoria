//! Moves lyrics that were timed to a song to where its words are heard in a video: videos have
//! intros, and scenes in between.

use std::ops::Range;

use serde_json::Value;

use super::Line;

/// A word, when it is heard, and whether that time is its own: of a caption only the first word has one.
pub struct Heard {
    word: String,
    at_ms: u32,
    first: bool,
}

/// Fewer lines than this that are heard may be chance.
const ENOUGH: usize = 5;
/// The heard lines around a line that tell where it belongs.
const AROUND: usize = 7;

/// The words of a text for comparing. Scripts without spaces are taken by character.
fn words(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’')) {
        if !c.is_alphanumeric() {
            out.push(String::new());
        } else if c >= '\u{2e80}' {
            out.extend([c.to_string(), String::new()]);
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

/// The words of captions in YouTube's json3.
pub fn heard(captions: &Value) -> Vec<Heard> {
    let mut out = vec![];
    for e in captions["events"].as_array().into_iter().flatten() {
        let from = e["tStartMs"].as_u64().unwrap_or(0);
        for s in e["segs"].as_array().into_iter().flatten() {
            let at_ms = (from + s["tOffsetMs"].as_u64().unwrap_or(0)).min(u32::MAX.into()) as u32;
            let words = words(s["utf8"].as_str().unwrap_or_default());
            out.extend(words.into_iter().enumerate().map(|(i, word)| Heard { word, at_ms, first: i == 0 }));
        }
    }
    out
}

/// Pairs of equal words in the same order: the longest run there is, then those on both sides of it.
fn pairs(a: &[&str], b: &[&str], i: Range<usize>, j: Range<usize>, out: &mut Vec<(usize, usize)>) {
    let (mut long, mut end) = (0, (0, 0));
    // How long the run is that ends at the last word of `a` and each word of `b`.
    let mut runs = vec![0; j.len() + 1];
    for x in i.clone() {
        for y in j.clone().rev() {
            let k = y - j.start;
            runs[k + 1] = if a[x] == b[y] { runs[k] + 1 } else { 0 };
            if runs[k + 1] > long {
                (long, end) = (runs[k + 1], (x + 1, y + 1));
            }
        }
    }
    if long == 0 {
        return;
    }
    let (x, y) = (end.0 - long, end.1 - long);
    pairs(a, b, i.start..x, j.start..y, out);
    out.extend((x..end.0).zip(y..end.1));
    pairs(a, b, end.0..i.end, end.1..j.end, out);
}

/// The lines where they are heard, or None when too few of them are.
pub fn fit(lines: &[Line], heard: &[Heard]) -> Option<Vec<Line>> {
    let sung: Vec<(usize, bool, String)> = lines
        .iter()
        .enumerate()
        .flat_map(|(n, l)| words(&l.text).into_iter().enumerate().map(move |(i, w)| (n, i == 0, w)))
        .collect();
    let a: Vec<&str> = sung.iter().map(|w| &*w.2).collect();
    let b: Vec<&str> = heard.iter().map(|w| &*w.word).collect();
    let mut same = vec![];
    pairs(&a, &b, 0..a.len(), 0..b.len(), &mut same);
    // By how much each line that is heard from its first word on comes later.
    let late: Vec<(usize, i64)> = same
        .into_iter()
        .filter(|(x, y)| sung[*x].1 && heard[*y].first)
        .map(|(x, y)| (sung[x].0, i64::from(heard[y].at_ms) - i64::from(lines[sung[x].0].at_ms)))
        .collect();
    let all = lines.iter().filter(|l| !words(&l.text).is_empty()).count();
    if late.len() < ENOUGH || late.len() * 4 < all {
        return None;
    }
    let mut by = 0;
    let mut out: Vec<Line> = vec![];
    for (n, l) in lines.iter().enumerate() {
        // A break begins when the line before it is over, and so moves with that one.
        if !l.text.is_empty() || n == 0 {
            // Some are misheard, but not most of those around.
            let next = late.partition_point(|(m, _)| *m < n);
            let from = next.saturating_sub(AROUND / 2).min(late.len().saturating_sub(AROUND));
            let mut near: Vec<i64> = late[from..].iter().take(AROUND).map(|(_, by)| *by).collect();
            near.sort();
            by = near[near.len() / 2];
        }
        let at_ms = (i64::from(l.at_ms) + by).clamp(0, u32::MAX.into()) as u32;
        out.push(Line { at_ms, text: l.text.clone() });
    }
    out.sort_by_key(|l| l.at_ms);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SONG: [&str; 12] = [
        "Oh I know",
        "flowers fade",
        "grass dries up",
        "leaves turn",
        "you know",
        "time is not",
        "a curse",
        "a threat",
        "one by one",
        "people leave",
        "me behind",
        "good night",
    ];
    /// A line every 4 s, from 10 s on.
    fn song() -> Vec<Line> {
        SONG.iter().zip(0..).map(|(l, i)| Line { at_ms: 10_000 + i * 4_000, text: l.to_string() }).collect()
    }
    /// What is heard when line `i` comes `late(i)` ms later.
    fn captions(late: impl Fn(u32) -> u32) -> Vec<Heard> {
        let mut events = vec![json!({"tStartMs": 0}), json!({"tStartMs": 1, "segs": [{"utf8": "[Musik]"}]})];
        for (l, i) in SONG.iter().zip(0..) {
            let seg = |(k, w): (usize, &str)| json!({"utf8": format!("{w} "), "tOffsetMs": 100 + k * 300});
            let segs: Vec<Value> = l.split(' ').enumerate().map(seg).collect();
            events.push(json!({"tStartMs": 9_900 + i * 4_000 + late(i), "segs": segs}));
        }
        heard(&json!({"events": events}))
    }
    fn times(l: &[Line]) -> Vec<u32> {
        l.iter().map(|l| l.at_ms).collect()
    }

    #[test]
    fn an_intro_moves_every_line() {
        let mut lines = song();
        lines.insert(4, Line { at_ms: 24_500, text: String::new() });
        let l = fit(&lines, &captions(|_| 12_000)).unwrap();
        let want: Vec<u32> = lines.iter().map(|l| l.at_ms + 12_000).collect();
        assert_eq!(times(&l), want, "the break as well");
    }

    #[test]
    fn a_misheard_line_goes_along_and_a_scene_moves_the_rest() {
        let l = fit(&song(), &captions(|i| if i == 2 { 3_900 } else { 2_000 })).unwrap();
        assert_eq!(times(&l), times(&song()).iter().map(|t| t + 2_000).collect::<Vec<_>>());
        let l = fit(&song(), &captions(|i| if i < 6 { 2_000 } else { 30_000 })).unwrap();
        assert_eq!((l[0].at_ms, l[5].at_ms, l[6].at_ms, l[11].at_ms), (12_000, 32_000, 64_000, 84_000));
    }

    #[test]
    fn other_words_say_nothing() {
        let other = heard(&json!({"events": [{"tStartMs": 5, "segs": [{"utf8": "you know flowers"}]}]}));
        assert!(fit(&song(), &other).is_none() && fit(&song(), &[]).is_none() && fit(&[], &captions(|_| 0)).is_none());
        assert!(heard(&json!({})).is_empty());
    }

    #[test]
    fn words_of_any_script() {
        assert_eq!(words("Don’t, (stop)  É!"), ["dont", "stop", "é"]);
        assert_eq!(words("無敵の abc歌"), ["無", "敵", "の", "abc", "歌"]);
    }
}
