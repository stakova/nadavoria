//! YouTube's InnerTube API: who we say we are, and the anonymous visitor.

use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use crate::{
    error::{Error, Result},
    net::{Http, Origins},
};

pub const VISION_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
pub const WEB_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
const IOS_AGENT: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
/// The Origin header keeps naming the real site when tests move the address.
const WWW: &str = "https://www.youtube.com";
const VISITOR_TTL: u64 = 6 * 3600;

/// The only clients whose audio URLs play as given.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Client {
    Vision,
    Ios,
}

pub const PLAYER_CLIENTS: [Client; 2] = [Client::Vision, Client::Ios];

impl Client {
    pub fn name(self) -> &'static str {
        match self {
            Client::Vision => "VISIONOS",
            Client::Ios => "IOS",
        }
    }

    fn descriptor(self) -> Value {
        match self {
            Client::Vision => json!({
                "clientName": "VISIONOS", "clientVersion": "1.02",
                "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
                "osName": "visionOS", "osVersion": "26.5.23O471", "userAgent": VISION_AGENT,
                "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0,
            }),
            Client::Ios => json!({
                "clientName": "IOS", "clientVersion": "20.10.4",
                "deviceMake": "Apple", "deviceModel": "iPhone16,2",
                "osName": "iPhone", "osVersion": "18.3.2.22D82", "userAgent": IOS_AGENT,
                "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0,
            }),
        }
    }

    pub fn headers(self) -> Vec<(&'static str, String)> {
        let (agent, number, version) = match self {
            Client::Vision => (VISION_AGENT, "101", "1.02"),
            Client::Ios => (IOS_AGENT, "5", "20.10.4"),
        };
        vec![
            ("User-Agent", agent.into()),
            ("Origin", WWW.into()),
            ("X-YouTube-Client-Name", number.into()),
            ("X-YouTube-Client-Version", version.into()),
        ]
    }
}

pub struct PlayerAnswer {
    pub json: Value,
    /// The visitor to drop when what this answer promises is refused.
    pub visitor: String,
}

pub struct InnerTube {
    pub http: Http,
    pub origins: Origins,
    pub clock: Box<dyn Fn() -> u64 + Send + Sync>,
    visitor: Mutex<Option<(String, u64)>>,
}

impl InnerTube {
    pub fn new(http: Http, origins: Origins) -> InnerTube {
        InnerTube { http, origins, clock: Box::new(unix_now), visitor: Mutex::default() }
    }

    /// Unix seconds.
    pub fn now(&self) -> u64 {
        (self.clock)()
    }

    /// Asks for a video's streams: always signed out, with a visitor of its own.
    pub fn player(&self, client: Client, video_id: &str) -> Result<PlayerAnswer> {
        let mut visitor = self.visitor()?;
        let mut headers = client.headers();
        headers.push(("X-Goog-Visitor-Id", visitor.clone()));
        let mut descriptor = client.descriptor();
        descriptor["visitorData"] = json!(visitor);
        let body = json!({
            "context": {"client": descriptor},
            "videoId": video_id,
            "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        let url = format!("{}/youtubei/v1/player?prettyPrint=false", self.origins.www);
        let json = self.http.post_json(&url, &headers, &body)?;
        if let Some(new) = json.pointer("/responseContext/visitorData").and_then(Value::as_str) {
            let mut current = self.visitor.lock().unwrap();
            if let Some((id, _)) = current.as_mut().filter(|(id, _)| *id == visitor) {
                *id = new.into();
                visitor = new.into();
            }
        }
        Ok(PlayerAnswer { json, visitor })
    }

    /// The current visitor. The lock is held while one is fetched, so callers share it.
    pub fn visitor(&self) -> Result<String> {
        let mut current = self.visitor.lock().unwrap();
        if let Some((id, at)) = &*current
            && self.now().saturating_sub(*at) < VISITOR_TTL
        {
            return Ok(id.clone());
        }
        let url = format!("{}/youtubei/v1/visitor_id?prettyPrint=false", self.origins.www);
        let body = json!({"context": {"client": Client::Vision.descriptor()}});
        let answer = self.http.post_json(&url, &Client::Vision.headers(), &body)?;
        let id = answer
            .pointer("/responseContext/visitorData")
            .and_then(Value::as_str)
            .ok_or(Error::Parse("no visitorData"))?
            .to_string();
        *current = Some((id.clone(), self.now()));
        Ok(id)
    }

    /// Forgets the visitor `used`, unless another took its place already.
    pub fn drop_visitor(&self, used: &str) {
        let mut current = self.visitor.lock().unwrap();
        if current.as_ref().is_some_and(|(id, _)| id == used) {
            *current = None;
        }
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// WEB_REMIX's version is a date a few days back; a stale one gets empty shelves.
pub fn web_remix_version(unix_now: u64) -> String {
    // Days to civil date, after Howard Hinnant.
    let z = (unix_now / 86400) as i64 - 3 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("1.{year:04}{month:02}{day:02}.01.00")
}

pub fn valid_video_id(s: &str) -> bool {
    (6..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Req, Resp, TestServer};
    use serde_json::json;
    use std::sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst},
    };

    fn serve(player: Value) -> TestServer {
        let n = AtomicUsize::new(0);
        TestServer::start(move |r: &Req| {
            if r.path.starts_with("/youtubei/v1/visitor_id") {
                std::thread::sleep(std::time::Duration::from_millis(30));
                let id = n.fetch_add(1, SeqCst) + 1;
                Resp::json(&json!({"responseContext": {"visitorData": format!("V{id}")}}))
            } else {
                Resp::json(&player)
            }
        })
    }

    fn tube(s: &TestServer) -> InnerTube {
        InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base))
    }

    #[test]
    fn web_remix_version_is_three_days_back() {
        assert_eq!(web_remix_version(1_798_070_400), "1.20261221.01.00");
        assert_eq!(web_remix_version(1_709_337_600), "1.20240228.01.00");
    }

    #[test]
    fn player_request_matches_contract() {
        let s = serve(json!({}));
        tube(&s).player(Client::Vision, "dQw4w9WgXcQ").unwrap();
        let r = &s.requests("/youtubei/v1/player?prettyPrint=false")[0];
        assert_eq!(r.headers["x-youtube-client-name"], "101");
        assert_eq!(r.headers["x-youtube-client-version"], "1.02");
        assert_eq!(r.headers["x-goog-visitor-id"], "V1");
        assert_eq!(r.headers["origin"], "https://www.youtube.com");
        assert!(!r.headers.contains_key("cookie") && !r.headers.contains_key("authorization"));
        let b = r.json();
        assert_eq!(b["videoId"], "dQw4w9WgXcQ");
        assert_eq!(b["context"]["client"]["deviceModel"], "RealityDevice17,1");
        assert_eq!(b["context"]["client"]["visitorData"], "V1");
        assert_eq!(b["contentCheckOk"], true);
        assert_eq!(b["racyCheckOk"], true);
        assert_eq!(b["playbackContext"]["contentPlaybackContext"]["html5Preference"], "HTML5_PREF_WANTS");
    }

    #[test]
    fn ios_keeps_its_own_identity() {
        let s = serve(json!({}));
        tube(&s).player(Client::Ios, "dQw4w9WgXcQ").unwrap();
        let r = &s.requests("/player")[0];
        assert_eq!(r.headers["x-youtube-client-name"], "5");
        assert_eq!(r.headers["x-youtube-client-version"], "20.10.4");
        assert!(r.headers["user-agent"].starts_with("com.google.ios.youtube/20.10.4"));
        assert_eq!(r.json()["context"]["client"]["clientName"], "IOS");
    }

    #[test]
    fn twenty_parallel_calls_share_one_visitor() {
        let s = serve(json!({}));
        let t = Arc::new(tube(&s));
        let hs: Vec<_> = (0..20)
            .map(|_| {
                let t = t.clone();
                std::thread::spawn(move || t.visitor().unwrap())
            })
            .collect();
        assert!(hs.into_iter().all(|h| h.join().unwrap() == "V1"));
        assert_eq!(s.count("visitor_id"), 1);
    }

    #[test]
    fn visitor_expires_after_six_hours() {
        let s = serve(json!({}));
        let now = Arc::new(AtomicU64::new(1000));
        let mut t = tube(&s);
        let c = now.clone();
        t.clock = Box::new(move || c.load(SeqCst));
        assert_eq!(t.visitor().unwrap(), "V1");
        now.store(1000 + 6 * 3600 - 1, SeqCst);
        assert_eq!(t.visitor().unwrap(), "V1");
        now.store(1000 + 6 * 3600, SeqCst);
        assert_eq!(t.visitor().unwrap(), "V2");
    }

    #[test]
    fn answer_visitor_replaces_current() {
        let s = serve(json!({"responseContext": {"visitorData": "NEW"}}));
        let t = tube(&s);
        t.player(Client::Vision, "dQw4w9WgXcQ").unwrap();
        assert_eq!(t.visitor().unwrap(), "NEW");
    }

    #[test]
    fn only_the_refused_visitor_is_dropped() {
        let s = serve(json!({}));
        let t = tube(&s);
        t.visitor().unwrap();
        t.drop_visitor("an older one");
        assert_eq!(t.visitor().unwrap(), "V1");
        t.drop_visitor("V1");
        assert_eq!(t.visitor().unwrap(), "V2");
    }

    #[test]
    fn video_ids_are_checked() {
        assert!(valid_video_id("dQw4w9WgXcQ"));
        assert!(!valid_video_id("../../etc") && !valid_video_id("a") && !valid_video_id("12345678901234567"));
    }
}
