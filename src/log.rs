//! A small log file. Everything written goes through `redact`: media URLs carry the user's IP.

use std::{fs::File, io::Write, path::Path, sync::Mutex};

static FILE: Mutex<Option<File>> = Mutex::new(None);

/// Starts a fresh log at `path`. Without it, `line` writes nothing.
pub fn init(path: &Path) {
    *FILE.lock().unwrap() = File::create(path).ok();
}

pub fn line(text: &str) {
    if let Some(f) = FILE.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{}", redact(text));
    }
}

/// Replaces every http(s) URL with `<host>`.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = match (rest.find("https://"), rest.find("http://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    } {
        out.push_str(&rest[..at]);
        let url = &rest[at..];
        let end = url.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '>' | '`')).unwrap_or(url.len());
        let host = url[..end].split("//").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
        out.push('<');
        out.push_str(host.rsplit('@').next().unwrap_or(""));
        out.push('>');
        rest = &url[end..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_urls() {
        let s = redact("got https://rr1---sn-x.googlevideo.com/videoplayback?ip=1.2.3.4&n=1 itag 251");
        assert_eq!(s, "got <rr1---sn-x.googlevideo.com> itag 251");
    }

    #[test]
    fn redacts_every_url_and_stops_at_quotes() {
        assert_eq!(redact("a \"http://h:80/x?y\" b https://z/q"), "a \"<h:80>\" b <z>");
        assert_eq!(redact("no links"), "no links");
    }
}
