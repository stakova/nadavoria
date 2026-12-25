//! Reads the timed lyrics of others: TTML, as Apple and Unison have it, and QQ's QRC.

use super::{BREAK_MS, Line};

struct Sung {
    from: u32,
    to: Option<u32>,
    text: String,
}

/// Milliseconds of "1:02:03.456", "2:03.45" or "3.5".
fn ms(t: &str) -> Option<u32> {
    let mut whole = 0.0;
    for (i, part) in t.trim().split(':').enumerate() {
        let n: f64 = part.parse().ok().filter(|n| (0.0..if i == 0 { 1e6 } else { 60.0 }).contains(n))?;
        whole = whole * 60.0 + n;
    }
    Some((whole * 1000.0).round() as u32)
}

/// The value of `name` in an opening tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(i, _)| {
        let value = tag[i + name.len()..].strip_prefix("=\"")?;
        tag[..i].ends_with(char::is_whitespace).then(|| value.split('"').next())?
    })
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('&') {
        out += before;
        let name = after.split(';').next().filter(|n| n.len() < after.len());
        let c = name.and_then(|n| match n {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                let n = n.strip_prefix('#')?;
                let code = n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                char::from_u32(code?)
            }
        });
        out.push(c.unwrap_or('&'));
        rest = if c.is_some() { &after[name.unwrap().len() + 1..] } else { after };
    }
    out + rest
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words between tags, without translations and transcriptions.
fn words(inner: &str) -> String {
    let mut out = String::new();
    // For each span that is open, whether its words are left out.
    let mut open = vec![];
    for piece in inner.split_inclusive('>') {
        let (text, tag) = piece.rsplit_once('<').unwrap_or((piece, ""));
        if open.last() != Some(&true) {
            out += text;
        }
        if tag.starts_with("/span") {
            open.pop();
        } else if tag.starts_with("span") && !tag.ends_with("/>") {
            let aside = matches!(attribute(tag, "ttm:role"), Some("x-translation" | "x-roman"));
            open.push(aside || open.last() == Some(&true));
        } else if tag.starts_with("br") {
            out.push(' ');
        }
    }
    tidy(&unescape(&out))
}

/// Lines in the order they are sung. Where one ends long before the next, an empty line says so.
fn lines_of(mut sung: Vec<Sung>) -> Vec<Line> {
    sung.retain(|s| !s.text.is_empty());
    sung.sort_by_key(|s| s.from);
    let mut out: Vec<Line> = vec![];
    // When all lines so far are over, if that is known.
    let mut over = Some(0);
    for s in sung {
        if let Some(at_ms) = over.filter(|o| !out.is_empty() && s.from.saturating_sub(*o) >= BREAK_MS) {
            out.push(Line { at_ms, text: String::new() });
        }
        over = s.to.map(|to| to.max(over.unwrap_or(0)));
        out.push(Line { at_ms: s.from, text: s.text });
    }
    if let Some(at_ms) = over.filter(|o| out.last().is_some_and(|l| *o > l.at_ms)) {
        out.push(Line { at_ms, text: String::new() });
    }
    out
}

pub fn lines(ttml: &str) -> Vec<Line> {
    let sung = ttml.split("<p").skip(1).filter_map(|p| {
        let (tag, rest) = p.split_once('>')?;
        if !tag.starts_with(char::is_whitespace) || tag.ends_with('/') {
            return None;
        }
        let from = ms(attribute(tag, "begin")?)?;
        let to = attribute(tag, "end").and_then(ms);
        Some(Sung { from, to, text: words(rest.split_once("</p>")?.0) })
    });
    lines_of(sung.collect())
}

/// How long the recording is that the lines were timed to.
pub fn length(ttml: &str) -> Option<u32> {
    ms(attribute(ttml.split_once("<body")?.1.split_once('>')?.0, "dur")?)
}

/// Lines of QQ's `[start,length]words(start,length)…`, or none when they are of another song or version.
pub fn qrc(xml: &str, title: &str) -> Vec<Line> {
    let Some(body) = xml.split_once("LyricContent=\"").and_then(|(_, b)| b.split("\"/>").next()) else {
        return vec![];
    };
    let body = unescape(body);
    let of = body.lines().find_map(|l| l.trim().strip_prefix("[ti:")?.strip_suffix(']'));
    if !of.is_some_and(|of| same_song(of, title)) {
        return vec![];
    }
    let sung = body.lines().filter_map(|l| {
        let (head, rest) = l.trim().strip_prefix('[')?.split_once(']')?;
        let (from, long) = pair(head)?;
        Some(Sung { from, to: Some(from.saturating_add(long)), text: lyric(&tidy(&untimed(rest)))?.into() })
    });
    let mut sung: Vec<Sung> = sung.collect();
    // The first says which song it is.
    if sung.first().is_some_and(|s| s.text.contains(" - ") && s.text.to_lowercase().starts_with(&title.to_lowercase()))
    {
        sung.remove(0);
    }
    lines_of(sung)
}

fn pair(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// A line without its `(start,length)`; other brackets are sung.
fn untimed(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('(') {
        out += before;
        rest = match after.split_once(')') {
            Some((times, next)) if pair(times).is_some() => next,
            _ => {
                out.push('(');
                after
            }
        };
    }
    out + rest
}

/// What is sung of a line: no credits, and not who sings it.
fn lyric(line: &str) -> Option<&str> {
    const CREDITS: [&str; 10] = ["词", "曲", "詞", "作词", "作曲", "作詞", "编曲", "編曲", "制作人", "製作人"];
    let Some((who, sung)) = line.split_once('：') else { return Some(line) };
    let who = who.trim().to_lowercase();
    (!who.ends_with(" by") && !CREDITS.contains(&&*who)).then(|| sung.trim())
}

/// "Idol (偶像)" is the song "Idol"; "Yellow (live at Lowlands)" is not "Yellow".
pub fn same_song(found: &str, wanted: &str) -> bool {
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (name, note) = found.split_once(['(', '（']).unwrap_or((found, ""));
    plain(found) == plain(wanted) || plain(name) == plain(wanted) && !note.contains(|c: char| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(l: &[Line]) -> Vec<(u32, &str)> {
        l.iter().map(|l| (l.at_ms, &*l.text)).collect()
    }

    #[test]
    fn times() {
        assert_eq!(["3.5", "2:03.45", "1:02:03.456", "61"].map(ms), [3_500, 123_450, 3_723_456, 61_000].map(Some));
        assert_eq!(["", "x", "-1", "1:60", "1:-2", "nan", "inf", "1:", "9e99"].map(ms), [None; 9]);
    }

    #[test]
    fn lines_and_the_breaks_between_them() {
        let t = r#"<tt><head><p>no</p></head><body dur="0:40.5"><div begin="1.0">
            <p end="0:12.000" begin="0:10.000" ttm:agent="v1"><span begin="10.0" end="11.0">Hel</span><span begin="11.0" end="11.5">lo</span> <span begin="11.5" end="12.0">Tom &amp; &#39;Al&#x27; &c</span></p>
            <p begin="13.0" end="15.0">two <span ttm:role="x-bg"><span begin="14.0" end="15.0">(ooh)</span></span></p>
            <p begin="8.0" end="9.0">first</p><p begin="1.0"/><p begin="2.0"> </p><p>untimed</p>
            <p begin="20.0" end="22.0">어<span ttm:role="x-translation" xml:lang="en"><span>oh</span></span><span ttm:role="x-roman">eo</span>!</p></div></body></tt>"#;
        assert_eq!(
            shown(&lines(t)),
            [
                (8_000, "first"),
                (10_000, "Hello Tom & 'Al' &c"),
                (13_000, "two (ooh)"),
                (15_000, ""),
                (20_000, "어!"),
                (22_000, "")
            ]
        );
        assert_eq!(length(t), Some(40_500));
        assert_eq!(length("<body><p dur=\"1\">"), None);
        let endless = "<p begin=\"1\">a</p><p begin=\"9\">b</p>";
        assert_eq!(shown(&lines(endless)), [(1_000, "a"), (9_000, "b")], "no break where no end is told");
    }

    #[test]
    fn what_is_broken_is_no_lyrics() {
        for junk in [
            "",
            "<",
            "<p",
            "<p begin=\"1\">",
            "<p begin=\"x\">a</p>",
            "<p begin=\"",
            "&",
            "<body dur=\"",
            "é<p é>é</p>",
        ] {
            assert_eq!(lines(junk), [], "{junk}");
            assert_eq!(length(junk), None);
            assert_eq!(qrc(junk, "a"), []);
        }
        assert_eq!(shown(&lines("<p begin=\"1\">a < b</span></p>")), [(1_000, "a < b")]);
        assert_eq!(qrc("LyricContent=\"[ti:a]\n[1,\n[1,2](\n[99999999999,1]x\n[,]\"/>", "a").len(), 2);
    }

    fn sheet(ti: &str, body: &str) -> String {
        format!(
            "<QrcInfos><QrcHeadInfo SaveTime=\"1445918152\"/><Lyric_1 LyricContent=\"[ti:{ti}]\n[offset:0]\n{body}\"/></QrcInfos>"
        )
    }

    #[test]
    fn qrc_lines_without_the_credits() {
        let s = sheet(
            "Song One",
            "[0,900]Song (0,400)One - Artist(400,500)\r\n[900,900]Lyrics by：(900,100)Some One(1000,800)\n[1800,100]作词：A(1800,100)\n\
             [5000,2000]Say &quot;hi&quot; (5000,900)(ooh)(5900,1100)\r\n[7000,1000]Ann：(7000,1)you(7001,999)\n[20000,1000]end(20000,1000)",
        );
        assert_eq!(
            shown(&qrc(&s, "song one")),
            [(5_000, "Say \"hi\" (ooh)"), (7_000, "you"), (8_000, ""), (20_000, "end"), (21_000, "")]
        );
    }

    #[test]
    fn qrc_of_another_version_is_not_taken() {
        let taken = |ti, title| !qrc(&sheet(ti, "[1,2]a(1,2)"), title).is_empty();
        assert!(taken("アイドル (偶像)", "アイドル") && taken("o,Tuan", "o, tuan") && taken("A (Live)", "a (live)"));
        assert!(!taken("Yellow (live at Lowlands 2000)", "Yellow") && !taken("Other", "Yellow"));
        assert_eq!(qrc("[00:01.00]words", "words"), [], "without a name nobody knows whose they are");
    }
}
