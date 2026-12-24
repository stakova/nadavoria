//! A small HTTP server for tests: real sockets, scripted answers, and a record of what was asked.

use std::{
    collections::HashMap,
    io::Write,
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug)]
pub struct Req {
    /// Path and query.
    pub path: String,
    /// Names in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }

    /// The asked byte range, both ends included.
    pub fn range(&self) -> Option<(u64, u64)> {
        let (a, b) = self.headers.get("range")?.strip_prefix("bytes=")?.split_once('-')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    }
}

pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Close the connection without answering, as a lost network does.
    pub hang_up: bool,
}

impl Resp {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Resp {
        Resp { status, headers: vec![], body: body.into(), hang_up: false }
    }
    pub fn json(v: &serde_json::Value) -> Resp {
        Resp::new(200, v.to_string())
    }
    pub fn hang_up() -> Resp {
        Resp { hang_up: true, ..Resp::new(0, "") }
    }
    /// What a media server answers for `req` out of `data`.
    pub fn media(req: &Req, data: &[u8]) -> Resp {
        let Some((a, b)) = req.range() else { return Resp::new(400, "no range") };
        if a >= data.len() as u64 {
            return Resp::new(416, "");
        }
        let b = b.min(data.len() as u64 - 1);
        let mut r = Resp::new(206, &data[a as usize..=b as usize]);
        r.headers.push(("Content-Range".into(), format!("bytes {a}-{b}/{}", data.len())));
        r
    }
}

pub struct TestServer {
    pub base: String,
    pub seen: Arc<Mutex<Vec<Req>>>,
    server: Arc<tiny_http::Server>,
}

impl TestServer {
    pub fn start(handler: impl Fn(&Req) -> Resp + Send + Sync + 'static) -> TestServer {
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handler = Arc::new(handler);
        for _ in 0..8 {
            let (server, seen, handler) = (server.clone(), seen.clone(), handler.clone());
            std::thread::spawn(move || {
                while let Ok(mut rq) = server.recv() {
                    let mut body = vec![];
                    let _ = rq.as_reader().read_to_end(&mut body);
                    let headers = rq
                        .headers()
                        .iter()
                        .map(|h| (h.field.to_string().to_lowercase(), h.value.to_string()))
                        .collect();
                    let req = Req { path: rq.url().to_string(), headers, body };
                    seen.lock().unwrap().push(req.clone());
                    let r = handler(&req);
                    if r.hang_up {
                        // tiny_http keeps the socket open whatever is dropped, and the client would
                        // sit out its timeout; no HTTP at all fails it at once, as a reset does.
                        let mut w = rq.into_writer();
                        let _ = w.write_all(b"gone\r\n\r\n").and_then(|()| w.flush());
                        continue;
                    }
                    let mut out = tiny_http::Response::from_data(r.body).with_status_code(r.status);
                    for (k, v) in r.headers {
                        out.add_header(tiny_http::Header::from_bytes(k, v).unwrap());
                    }
                    let _ = rq.respond(out);
                }
            });
        }
        TestServer { base, seen, server }
    }

    pub fn count(&self, path_part: &str) -> usize {
        self.seen.lock().unwrap().iter().filter(|r| r.path.contains(path_part)).count()
    }

    pub fn requests(&self, path_part: &str) -> Vec<Req> {
        self.seen.lock().unwrap().iter().filter(|r| r.path.contains(path_part)).cloned().collect()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        for _ in 0..8 {
            self.server.unblock();
        }
    }
}

/// A recorded answer from TESTDATA with its placeholders filled in.
pub fn fixture(name: &str, media: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(format!("{}/TESTDATA/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let text = text.replace("{{media}}", media).replace("{{timedtext}}", media).replace("{{expire}}", "4000000000");
    serde_json::from_str(&text).unwrap()
}

/// A stand-in for YouTube that serves `data` as every video's Opus stream. `hook` may answer first.
pub fn youtube(data: Vec<u8>, hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> TestServer {
    TestServer::start(move |r| {
        if let Some(resp) = hook(r) {
            resp
        } else if r.path.contains("visitor_id") {
            Resp::json(&serde_json::json!({"responseContext": {"visitorData": "V"}}))
        } else if r.path.contains("/youtubei/v1/player") {
            Resp::json(&playable(r, data.len(), 251))
        } else if r.path.contains("/videoplayback") {
            Resp::media(r, &data)
        } else {
            Resp::new(404, "")
        }
    })
}

/// A player answer with one stream of `size` bytes and 12 s.
pub fn playable(r: &Req, size: usize, itag: u32) -> serde_json::Value {
    let id = r.json()["videoId"].as_str().unwrap_or("").to_string();
    let mime = if itag == 140 { "audio/mp4; codecs=\"mp4a.40.2\"" } else { "audio/webm; codecs=\"opus\"" };
    serde_json::json!({
        "playabilityStatus": {"status": "OK"},
        "videoDetails": {"videoId": id, "lengthSeconds": "12"},
        "streamingData": {"adaptiveFormats": [{
            "itag": itag, "mimeType": mime, "bitrate": 100000, "contentLength": size.to_string(),
            "approxDurationMs": "12000", "audioChannels": 2,
            "url": format!("http://{}/videoplayback?id={id}&itag={itag}&expire=4000000000", r.headers["host"]),
        }]}
    })
}

/// Bytes that differ everywhere, so a misplaced chunk shows.
pub fn noise(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

pub fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !ok() {
        assert!(start.elapsed().as_secs() < 15, "waited in vain for {what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
