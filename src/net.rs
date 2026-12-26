//! Blocking HTTP. The only module that opens connections.

use std::{
    collections::HashMap,
    io::Read,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::Value;
use ureq::{
    Agent, Proxy,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

use crate::{
    error::{Error, Result},
    innertube::VISION_AGENT,
};

/// How long a server that did not connect is asked last.
const DOWN_FOR: Duration = Duration::from_secs(600);
pub(crate) const DAMAGED: &str = "The download arrived damaged. Please try again.";
const MAX_JSON: u64 = 16 << 20;

pub struct Origins {
    pub www: String,
    pub music: String,
    pub lrclib: String,
    pub unison: String,
    pub better: String,
}

impl Default for Origins {
    fn default() -> Origins {
        Origins {
            www: "https://www.youtube.com".into(),
            music: "https://music.youtube.com".into(),
            lrclib: "https://lrclib.net".into(),
            unison: "https://unison.betterlyrics.org".into(),
            better: "https://api.betterlyrics.org".into(),
        }
    }
}

impl Origins {
    /// Everything at one address, for tests.
    pub fn all(base: &str) -> Origins {
        let base = || base.to_string();
        Origins { www: base(), music: base(), lrclib: base(), unison: base(), better: base() }
    }
}

pub struct RangeReply {
    pub status: u16,
    /// The whole file's size, as `Content-Range` tells it.
    pub total: Option<u64>,
    pub body: Vec<u8>,
    /// Which of the given URLs answered.
    pub used: usize,
}

/// The proxy to use, and what to tell the user. One that is not valid lets nothing through: going
/// around it would show the address that it is there to hide.
pub fn usable_proxy(typed: &str) -> (Option<&str>, Option<&'static str>) {
    const NOWHERE: &str = "http://127.0.0.1:9";
    match Http::new(Some(typed)) {
        Ok(_) => (Some(typed).filter(|p| !p.trim().is_empty()), None),
        Err(_) => (Some(NOWHERE), Some("The proxy in Settings is not valid. Nothing loads until you change it.")),
    }
}

pub struct Http {
    agent: Agent,
    down: Mutex<HashMap<String, Instant>>,
}

impl Http {
    pub fn new(proxy: Option<&str>) -> Result<Http> {
        let mut config = Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(
                TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build(),
            )
            .timeout_connect(Some(Duration::from_secs(10)));
        if let Some(p) = proxy.map(str::trim).filter(|p| !p.is_empty()) {
            config =
                config.proxy(Some(Proxy::new(p).map_err(|_| Error::Net("this proxy address is not valid".into()))?));
        }
        Ok(Http { agent: config.build().into(), down: Mutex::default() })
    }

    pub fn post_json(&self, url: &str, headers: &[(&str, String)], body: &Value) -> Result<Value> {
        let mut rq = self.agent.post(url).header("Content-Type", "application/json");
        for (k, v) in headers {
            rq = rq.header(*k, v);
        }
        let mut res = rq
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(0) // the headers may hold a session, meant for this host alone
            .max_redirects_will_error(false)
            .build()
            .send(body.to_string())
            .map_err(Error::net)?;
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(Error::Http(status));
        }
        let bytes = res.body_mut().with_config().limit(MAX_JSON).read_to_vec().map_err(Error::net)?;
        serde_json::from_slice(&bytes).map_err(|_| Error::Parse("not JSON"))
    }

    /// The answer's status and body, which fails past `max` bytes.
    pub fn get(&self, url: &str, headers: &[(&str, String)], max: u64) -> Result<(u16, Vec<u8>)> {
        self.get_within(Duration::from_secs(20), url, headers, max)
    }

    pub fn get_within(
        &self,
        time: Duration,
        url: &str,
        headers: &[(&str, String)],
        max: u64,
    ) -> Result<(u16, Vec<u8>)> {
        let mut rq = self.agent.get(url);
        for (k, v) in headers {
            rq = rq.header(*k, v);
        }
        let mut res = rq
            .config()
            .timeout_global(Some(time))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build()
            .call()
            .map_err(Error::net)?;
        let body = res.body_mut().with_config().limit(max).read_to_vec().map_err(Error::net)?;
        Ok((res.status().as_u16(), body))
    }

    /// A whole small file of a media server, which may send on to another.
    pub fn follow(&self, url: &str, max: u64) -> Result<Vec<u8>> {
        let sent = self
            .agent
            .get(url)
            .header("User-Agent", VISION_AGENT)
            .header("Range", "bytes=0-")
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .call();
        let mut res = sent.map_err(Error::net)?;
        match res.status().as_u16() {
            200 | 206 => res.body_mut().with_config().limit(max).read_to_vec().map_err(Error::net),
            status => Err(Error::Http(status)),
        }
    }

    /// A large file of a known size, which may lie on another server. One that is longer is refused.
    /// `progress` goes from 0 to 1.
    pub fn download(&self, url: &str, size: u64, mut progress: impl FnMut(f32)) -> Result<Vec<u8>> {
        let sent = self
            .agent
            .get(url)
            .header("User-Agent", "Nadavoria")
            // The bytes are counted, so they must not come compressed.
            .header("Accept-Encoding", "identity")
            .config()
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(20)))
            .build()
            .call();
        let mut res = sent.map_err(Error::net)?;
        if res.status().as_u16() != 200 {
            return Err(Error::Http(res.status().as_u16()));
        }
        let mut body = res.body_mut().with_config().limit(size + 1).reader();
        // Room for all of it at once: growing would take up to three times as much memory.
        let (mut all, mut some) = (Vec::with_capacity(size.min(64 << 20) as usize), vec![0; 64 << 10]);
        loop {
            match body.read(&mut some).map_err(Error::net)? {
                0 => return Ok(all),
                n => all.extend_from_slice(&some[..n]),
            }
            if all.len() as u64 > size {
                return Err(Error::Refused(DAMAGED.into()));
            }
            progress((all.len() as f32 / size.max(1) as f32).min(1.0));
        }
    }

    /// Bytes `start..=end_incl` of a file that several servers hold. A server that does not
    /// connect hands over to the next; any answer, a refusal too, is final.
    pub fn get_range(&self, urls: &[String], start: u64, end_incl: u64) -> Result<RangeReply> {
        let order = self.order(urls);
        let mut last = Error::Net("no server to ask".into());
        for (n, &i) in order.iter().enumerate() {
            let connect = if n + 1 < order.len() { 3 } else { 10 };
            let sent = self
                .agent
                .get(&urls[i])
                .header("User-Agent", VISION_AGENT)
                .header("Range", format!("bytes={start}-{end_incl}"))
                // The bytes are counted, so they must not come compressed.
                .header("Accept-Encoding", "identity")
                .config()
                .timeout_connect(Some(Duration::from_secs(connect)))
                .timeout_recv_response(Some(Duration::from_secs(15)))
                .timeout_per_read(Some(Duration::from_secs(15)))
                .build()
                .call();
            let mut res = match sent {
                Ok(res) => res,
                Err(e) => {
                    self.down.lock().unwrap().insert(host(&urls[i]).into(), Instant::now());
                    last = Error::net(e);
                    continue;
                }
            };
            self.down.lock().unwrap().remove(host(&urls[i]));
            let status = res.status().as_u16();
            let total =
                res.headers().get("content-range").and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse().ok());
            let limit = end_incl.saturating_sub(start) + 2;
            let body = if status == 206 {
                res.body_mut().with_config().limit(limit).read_to_vec().map_err(Error::net)?
            } else {
                vec![]
            };
            return Ok(RangeReply { status, total, body, used: i });
        }
        Err(last)
    }

    /// Indexes of `urls`, those of servers that lately did not connect last.
    fn order(&self, urls: &[String]) -> Vec<usize> {
        let mut down = self.down.lock().unwrap();
        down.retain(|_, at| at.elapsed() < DOWN_FOR);
        let mut order: Vec<usize> = (0..urls.len()).collect();
        order.sort_by_key(|&i| down.contains_key(host(&urls[i])));
        order
    }
}

pub fn host(url: &str) -> &str {
    url.split("//").nth(1).unwrap_or("").split(['/', '?']).next().unwrap_or("")
}

pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A raw (still encoded) query parameter of `url`.
pub fn query<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    let q = url.split_once('?')?.1.split('#').next()?;
    q.split('&').find_map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (k == name).then_some(v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Resp, TestServer};

    #[test]
    fn range_fails_over_to_next_server() {
        let good = TestServer::start(|r| Resp::media(r, &[7u8; 100]));
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}/a", closed.local_addr().unwrap());
        drop(closed);
        let http = Http::new(None).unwrap();
        let urls = [dead.clone(), format!("{}/a", good.base)];
        let r = http.get_range(&urls, 0, 9).unwrap();
        assert_eq!((r.status, r.body.len(), r.used, r.total), (206, 10, 1, Some(100)));
        assert_eq!(http.order(&urls), vec![1, 0]);
        assert_eq!(http.order(&[dead]), vec![0]);
    }

    #[test]
    fn refusal_is_an_answer_not_a_failover() {
        let refuses = TestServer::start(|_| Resp::new(403, "no"));
        let other = TestServer::start(|r| Resp::media(r, &[7u8; 100]));
        let r = Http::new(None)
            .unwrap()
            .get_range(&[format!("{}/a", refuses.base), format!("{}/a", other.base)], 0, 9)
            .unwrap();
        assert_eq!((r.status, r.used), (403, 0));
        assert_eq!(other.count("/"), 0);
    }

    #[test]
    fn json_errors_carry_the_status_and_no_url() {
        let s = TestServer::start(|_| Resp::new(503, "x"));
        let http = Http::new(None).unwrap();
        assert!(matches!(http.post_json(&s.base, &[], &serde_json::json!({})), Err(Error::Http(503))));
        let e = http.get("http://127.0.0.1:1/secret?ip=1", &[], 10).unwrap_err();
        assert!(!e.to_string().contains("secret"), "{e}");
    }

    #[test]
    fn bodies_are_bounded() {
        let s = TestServer::start(|_| Resp::new(200, vec![0u8; 1000]));
        assert!(Http::new(None).unwrap().get(&s.base, &[], 100).is_err());
    }

    #[test]
    fn a_session_does_not_follow_a_redirect() {
        let other = TestServer::start(|_| Resp::new(200, "{}"));
        let to = other.base.clone();
        let s = TestServer::start(move |_| {
            let mut r = Resp::new(302, "");
            r.headers.push(("Location".into(), to.clone()));
            r
        });
        let http = Http::new(None).unwrap();
        let cookie = [("Cookie", "secret=1".to_string())];
        assert_eq!(http.get(&s.base, &cookie, 100).unwrap().0, 302);
        assert!(http.post_json(&s.base, &cookie, &serde_json::json!({})).is_err());
        assert_eq!(other.count("/"), 0);
    }

    #[test]
    fn a_bad_proxy_is_an_error() {
        assert!(Http::new(Some("nonsense://x y")).is_err());
        assert!(Http::new(Some("socks5://127.0.0.1:1080")).is_ok());
    }

    #[test]
    fn a_broken_proxy_is_told_and_not_gone_around() {
        assert_eq!(usable_proxy(""), (None, None));
        assert_eq!(usable_proxy("http://127.0.0.1:8080"), (Some("http://127.0.0.1:8080"), None));
        let (instead, note) = usable_proxy("not a proxy ://");
        assert!(Http::new(instead).is_ok() && instead.is_some() && note.is_some());
    }
}
