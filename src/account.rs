//! The optional YouTube Music session: the user's own browser cookies, used to sign catalog calls
//! and to report plays. It never touches the audio route. Cookie values stay in the session file.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    catalog::{MUSIC, Signer, call},
    error::{Error, Result},
    innertube::{InnerTube, WEB_AGENT, web_remix_version},
    net::host,
    parse::text,
    store::{read_json, write_json},
};

/// The cookies that sign a request, and the scheme of each.
const SIGNING: [(&str, &str); 3] =
    [("SAPISID", "SAPISIDHASH"), ("__Secure-1PAPISID", "SAPISID1PHASH"), ("__Secure-3PAPISID", "SAPISID3PHASH")];
const HISTORY_OFF: &str = "Turn on your YouTube watch history";

/// The session file, with the keys the Python prototype wrote. No `Debug`: it holds secrets.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Session {
    cookies: BTreeMap<String, String>,
    name: String,
    handle: String,
    auth_user: u32,
    saved_at: u64,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Profile {
    /// Which Google account of the browser session: `X-Goog-AuthUser`.
    pub index: u32,
    pub name: String,
    pub handle: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub session_valid: bool,
    pub watch_history: bool,
}

pub struct Account {
    yt: Arc<InnerTube>,
    file: PathBuf,
    session: Mutex<Session>,
}

impl Signer for Account {
    fn headers(&self) -> Vec<(&'static str, String)> {
        let s = self.session.lock().unwrap();
        signed_headers(&s, self.yt.now())
    }
}

fn signed_headers(s: &Session, now: u64) -> Vec<(&'static str, String)> {
    if !can_sign(&s.cookies) {
        return vec![];
    }
    let cookies: Vec<String> = s.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect();
    vec![
        ("Cookie", cookies.join("; ")),
        ("Authorization", authorization(&s.cookies, now)),
        ("X-Goog-AuthUser", s.auth_user.to_string()),
        ("X-Origin", MUSIC.into()),
    ]
}

fn can_sign(cookies: &BTreeMap<String, String>) -> bool {
    SIGNING.iter().any(|(name, _)| cookies.get(*name).is_some_and(|v| !v.is_empty()))
}

/// Reads a `Cookie:` header, a bare `a=b; c=d` line, or a Netscape cookies.txt.
pub fn parse_cookies(pasted: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in pasted.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if line.contains('\t') {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 7 && (f[0].contains("youtube") || f[0].contains("google")) {
                out.insert(f[5].into(), f[6].into());
            }
            continue;
        }
        let line = match line.get(..7) {
            Some(p) if p.eq_ignore_ascii_case("cookie:") => &line[7..],
            _ => line,
        };
        for (k, v) in line.split(';').filter_map(|p| p.split_once('=')) {
            if !k.trim().is_empty() {
                out.insert(k.trim().into(), v.trim().into());
            }
        }
    }
    out
}

pub fn authorization(cookies: &BTreeMap<String, String>, unix_now: u64) -> String {
    let parts = SIGNING.iter().filter_map(|(name, scheme)| {
        let value = cookies.get(*name).filter(|v| !v.is_empty())?;
        let sha = sha1_smol::Sha1::from(format!("{unix_now} {value} {MUSIC}")).digest();
        Some(format!("{scheme} {unix_now}_{sha}"))
    });
    parts.collect::<Vec<_>>().join(" ")
}

fn is_youtube(url: &str) -> bool {
    let h = host(url);
    url.starts_with("https://") && !h.contains('@') && (h == "youtube.com" || h.ends_with(".youtube.com"))
}

/// Whether YouTube took the request as signed in; `None` when it does not say.
fn logged_in(v: &Value) -> Option<bool> {
    v.pointer("/responseContext/serviceTrackingParams")?
        .as_array()?
        .iter()
        .flat_map(|s| s["params"].as_array().into_iter().flatten())
        .find(|p| p["key"] == "logged_in")
        .map(|p| p["value"] == "1")
}

/// A client playback nonce: 16 URL-safe characters.
fn nonce() -> String {
    const SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b.iter().map(|b| SAFE[(b & 63) as usize] as char).collect()
}

impl Account {
    pub fn open(yt: Arc<InnerTube>, file: PathBuf) -> Account {
        let session = Mutex::new(read_json(&file));
        Account { yt, file, session }
    }

    pub fn signed_in(&self) -> bool {
        can_sign(&self.session.lock().unwrap().cookies)
    }

    /// Who is signed in, as of the last check.
    pub fn profile(&self) -> Option<Profile> {
        let s = self.session.lock().unwrap();
        can_sign(&s.cookies).then(|| Profile { index: s.auth_user, name: s.name.clone(), handle: s.handle.clone() })
    }

    /// The account `s` acts as. A session YouTube does not take is `SessionRejected`.
    fn who(&self, s: &Session) -> Result<Profile> {
        let answer = call(&self.yt, signed_headers(s, self.yt.now()), "account/account_menu", json!({"user": {}}));
        let v = match answer {
            Err(Error::Http(401 | 403)) => return Err(Error::SessionRejected),
            other => other?,
        };
        let h = v
            .pointer("/actions/0/openPopupAction/popup/multiPageMenuRenderer/header/activeAccountHeaderRenderer")
            .unwrap_or(&Value::Null);
        let name = text(&h["accountName"]);
        if name.is_empty() || logged_in(&v) == Some(false) {
            return Err(Error::SessionRejected);
        }
        Ok(Profile { index: s.auth_user, name, handle: text(&h["channelHandle"]) })
    }

    fn keep(&self, mut s: Session, p: &Profile) -> Result<()> {
        s.name = p.name.clone();
        s.handle = p.handle.clone();
        s.auth_user = p.index;
        s.saved_at = self.yt.now();
        write_json(&self.file, &s)?;
        *self.session.lock().unwrap() = s;
        Ok(())
    }

    /// Takes pasted cookies once YouTube accepted them; until then the old session stays.
    pub fn sign_in(&self, pasted: &str) -> Result<Profile> {
        let s = Session { cookies: parse_cookies(pasted), ..Session::default() };
        if !can_sign(&s.cookies) {
            return Err(Error::Refused(
                "No SAPISID cookie found. Paste the full Cookie value copied from a signed-in music.youtube.com tab."
                    .into(),
            ));
        }
        let p = self.who(&s)?;
        self.keep(s, &p)?;
        Ok(p)
    }

    pub fn sign_out(&self) -> Result<()> {
        write_json(&self.file, &Session::default())?;
        *self.session.lock().unwrap() = Session::default();
        Ok(())
    }

    fn signed(&self) -> Result<Session> {
        let s = self.session.lock().unwrap().clone();
        if can_sign(&s.cookies) { Ok(s) } else { Err(Error::SignedOut) }
    }

    /// The Google accounts of the session.
    pub fn accounts(&self) -> Result<Vec<Profile>> {
        let s = self.signed()?;
        let mut found = vec![];
        for index in 0..5 {
            match self.who(&Session { auth_user: index, ..s.clone() }) {
                Ok(p) => found.push(p),
                Err(Error::SessionRejected) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(found)
    }

    pub fn switch(&self, index: u32) -> Result<Profile> {
        let s = Session { auth_user: index, ..self.signed()? };
        let p = self.who(&s)?;
        self.keep(s, &p)?;
        Ok(p)
    }

    fn history(&self) -> Result<Value> {
        self.signed()?;
        call(&self.yt, self.headers(), "browse", json!({"browseId": "FEmusic_history"}))
    }

    pub fn status(&self) -> Result<Status> {
        match self.history() {
            Ok(v) => Ok(Status {
                session_valid: logged_in(&v) != Some(false),
                watch_history: !v["contents"].to_string().contains(HISTORY_OFF),
            }),
            Err(Error::Http(401 | 403)) => Ok(Status { session_valid: false, watch_history: true }),
            Err(e) => Err(e),
        }
    }

    /// Video ids of the account's history, newest first.
    pub fn recent_history(&self) -> Result<Vec<String>> {
        fn walk(v: &Value, out: &mut Vec<String>) {
            if let Some(id) = v.pointer("/musicResponsiveListItemRenderer/playlistItemData/videoId")
                && let Some(id) = id.as_str()
                && !out.iter().any(|o| o == id)
            {
                out.push(id.into());
            }
            match v {
                Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
                Value::Object(o) => o.values().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let mut out = vec![];
        walk(&self.history()?["contents"], &mut out);
        Ok(out)
    }

    /// Tells YouTube Music the account played a track, as its web player does.
    pub fn report_play(&self, video_id: &str) -> Result<()> {
        self.signed()?;
        let body = json!({
            "user": {},
            "videoId": video_id,
            "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": self.yt.now() / 86400 - 3}},
        });
        let v = call(&self.yt, self.headers(), "player", body)?;
        let base = v.pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl").and_then(Value::as_str);
        let base = base.ok_or(Error::Parse("no playback tracking"))?;
        if !is_youtube(base) && !base.starts_with(&format!("{}/", self.yt.origins.music)) {
            return Err(Error::Parse("playback tracking outside YouTube"));
        }
        let version = web_remix_version(self.yt.now());
        let sep = if base.contains('?') { '&' } else { '?' };
        let url = format!("{base}{sep}ver=2&c=WEB_REMIX&cver={version}&cpn={}", nonce());
        let mut headers = self.headers();
        headers.push(("User-Agent", WEB_AGENT.into()));
        headers.push(("Origin", MUSIC.into()));
        headers.push(("Referer", format!("{MUSIC}/")));
        match self.yt.http.get(&url, &headers, 1 << 20)?.0 {
            200..=299 => Ok(()),
            code => Err(Error::Http(code)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer, fixture},
    };

    fn account(s: &TestServer, dir: &tempfile::TempDir) -> Account {
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        Account::open(Arc::new(yt), dir.path().join("session.json"))
    }
    fn accepts(who: &'static str) -> impl Fn(&Req) -> Resp {
        move |r| {
            let ok = r.headers.get("cookie").is_some_and(|c| c.contains(who));
            Resp::json(&if ok { fixture("account-menu-premium", "") } else { json!({}) })
        }
    }

    #[test]
    fn signature_matches_the_formula() {
        let one = BTreeMap::from([("SAPISID".into(), "abc123".into())]);
        // printf '1700000000 abc123 https://music.youtube.com' | sha1sum
        assert_eq!(
            authorization(&one, 1_700_000_000),
            "SAPISIDHASH 1700000000_597a8411c1c01f9c14cea84b6ec377b76d93be6e"
        );
        let all = parse_cookies("__Secure-3PAPISID=c; SAPISID=a; __Secure-1PAPISID=b");
        let h = authorization(&all, 1);
        let schemes: Vec<&str> = h.split(' ').step_by(2).collect();
        assert_eq!(schemes, ["SAPISIDHASH", "SAPISID1PHASH", "SAPISID3PHASH"]);
    }

    #[test]
    fn cookies_in_every_form() {
        let c = parse_cookies("Cookie: SAPISID=x1; PREF=hl=en&tz=UTC");
        assert_eq!((&*c["SAPISID"], &*c["PREF"]), ("x1", "hl=en&tz=UTC"));
        assert_eq!(parse_cookies("a=b; c=d").len(), 2);
        let n = parse_cookies(
            "# Netscape\n.youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tx1\n.evil.com\tTRUE\t/\tTRUE\t0\tz\t1\n",
        );
        assert_eq!((n.len(), &*n["SAPISID"]), (1, "x1"));
    }

    #[test]
    fn signs_in_and_stays_signed_in() {
        let (s, d) = (TestServer::start(accepts("SAPISID=good")), tempfile::tempdir().unwrap());
        let a = account(&s, &d);
        assert!(!a.signed_in() && a.headers().is_empty());
        let p = a.sign_in("SAPISID=good; X=1").unwrap();
        assert_eq!((&*p.name, &*p.handle), ("Test Account", "@testaccount"));
        let r = &s.requests("/account/account_menu")[0];
        assert!(r.headers["authorization"].starts_with("SAPISIDHASH "));
        assert_eq!((&*r.headers["x-goog-authuser"], &*r.headers["x-origin"]), ("0", "https://music.youtube.com"));
        let again = account(&s, &d);
        assert!(again.signed_in());
        again.sign_out().unwrap();
        assert!(!account(&s, &d).signed_in());
        let left = std::fs::read_to_string(d.path().join("session.json")).unwrap_or_default();
        assert!(!left.contains("good"));
    }

    #[test]
    fn failed_sign_in_keeps_previous_session() {
        let (s, d) = (TestServer::start(accepts("SAPISID=good")), tempfile::tempdir().unwrap());
        let a = account(&s, &d);
        a.sign_in("SAPISID=good").unwrap();
        assert!(matches!(a.sign_in("SAPISID=stale"), Err(Error::SessionRejected)));
        assert!(a.headers().iter().any(|(_, v)| v.contains("SAPISID=good")));
        assert!(std::fs::read_to_string(d.path().join("session.json")).unwrap().contains("good"));
    }

    #[test]
    fn a_paste_without_the_signing_cookie_is_explained() {
        let (s, d) = (TestServer::start(|_| Resp::new(500, "")), tempfile::tempdir().unwrap());
        let e = account(&s, &d).sign_in("PREF=secretvalue").unwrap_err().to_string();
        assert!(e.contains("SAPISID") && !e.contains("secretvalue"), "{e}");
        assert_eq!(s.count("/"), 0);
    }

    #[test]
    fn a_network_failure_is_not_a_rejection() {
        let (s, d) = (TestServer::start(|_| Resp::new(503, "")), tempfile::tempdir().unwrap());
        assert!(matches!(account(&s, &d).sign_in("SAPISID=good"), Err(Error::Http(503))));
    }

    #[test]
    fn accounts_and_switching() {
        let s = TestServer::start(|r| {
            let i: u32 = r.headers["x-goog-authuser"].parse().unwrap();
            if i > 1 {
                Resp::json(&json!({}))
            } else {
                Resp::json(&json!({"actions": [{"openPopupAction": {"popup": {"multiPageMenuRenderer": {"header": {
                    "activeAccountHeaderRenderer": {"accountName": {"simpleText": format!("N{i}")}}}}}}}]}))
            }
        });
        let d = tempfile::tempdir().unwrap();
        let a = account(&s, &d);
        a.sign_in("SAPISID=good").unwrap();
        let l = a.accounts().unwrap();
        assert_eq!(l.iter().map(|p| (p.index, &*p.name)).collect::<Vec<_>>(), [(0, "N0"), (1, "N1")]);
        assert_eq!(a.switch(1).unwrap().name, "N1");
        assert!(a.headers().contains(&("X-Goog-AuthUser", "1".into())));
        assert!(a.switch(4).is_err());
        assert_eq!(account(&s, &d).profile().unwrap().index, 1);
    }

    #[test]
    fn a_play_is_reported_as_the_web_player_does() {
        let s = TestServer::start(|r| {
            if r.path.contains("/youtubei/v1/player") {
                Resp::json(&json!({"playabilityStatus": {"status": "OK"}, "playbackTracking": {"videostatsPlaybackUrl":
                    {"baseUrl": format!("http://{}/api/stats/playback?docid=x&el=detailpage", r.headers["host"])}}}))
            } else if r.path.contains("/api/stats") {
                Resp::new(204, "")
            } else {
                accepts("good")(r)
            }
        });
        let d = tempfile::tempdir().unwrap();
        let a = account(&s, &d);
        assert!(matches!(a.report_play("dQw4w9WgXcQ"), Err(Error::SignedOut)));
        a.sign_in("SAPISID=good").unwrap();
        a.report_play("dQw4w9WgXcQ").unwrap();
        let body = s.requests("/youtubei/v1/player")[0].json();
        let day = crate::innertube::unix_now() / 86400;
        assert_eq!(body["playbackContext"]["contentPlaybackContext"]["signatureTimestamp"], day - 3);
        assert_eq!(body["context"]["client"]["clientName"], "WEB_REMIX");
        let ping = &s.requests("/api/stats/playback")[0];
        assert!(ping.path.contains("docid=x&el=detailpage&ver=2&c=WEB_REMIX&"), "{}", ping.path);
        let cpn = crate::net::query(&ping.path, "cpn").unwrap();
        assert!(cpn.len() == 16 && cpn.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "{cpn}");
        assert!(ping.headers.contains_key("cookie"));
    }

    #[test]
    fn plays_are_reported_to_youtube_only() {
        for bad in [
            "https://evil.test/x",
            "https://notyoutube.com/x",
            "http://s.youtube.com/x",
            "https://youtube.com.evil.io/",
            "https://a@evil.io/.youtube.com",
        ] {
            assert!(!is_youtube(bad), "{bad}");
        }
        assert!(is_youtube("https://s.youtube.com/api/stats/playback?x=1") && is_youtube("https://youtube.com/a"));
    }

    #[test]
    fn status_and_history() {
        let row = json!({"musicResponsiveListItemRenderer": {"playlistItemData": {"videoId": "vid1"}}});
        let answers = [
            (json!({"contents": [row, row]}), (true, true)),
            (json!({"contents": {"t": "Turn on your YouTube watch history to keep"}}), (true, false)),
            (
                json!({"responseContext": {"serviceTrackingParams": [{"params": [{"key": "logged_in", "value": "0"}]}]}}),
                (false, true),
            ),
        ];
        for (page, want) in answers {
            let s = TestServer::start(
                move |r| if r.path.contains("/browse") { Resp::json(&page) } else { accepts("good")(r) },
            );
            let d = tempfile::tempdir().unwrap();
            let a = account(&s, &d);
            a.sign_in("SAPISID=good").unwrap();
            let st = a.status().unwrap();
            assert_eq!((st.session_valid, st.watch_history), want);
            assert_eq!(s.requests("/browse")[0].json()["browseId"], "FEmusic_history");
            if want == (true, true) {
                assert_eq!(a.recent_history().unwrap(), ["vid1"]);
            }
        }
    }
}
