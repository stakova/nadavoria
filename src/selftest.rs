//! `nadavoria --selftest [videoId …]`: does YouTube still answer the way this app expects?

use std::sync::Arc;

use crate::{
    formats::Quality,
    innertube::InnerTube,
    net::{Http, Origins, host},
    resolver::{Resolved, Resolver},
};

/// A music video with Opus, a topic track, and an official video that often has AAC only.
const IDS: [&str; 3] = ["dQw4w9WgXcQ", "5F28ye50-Kc", "BSTsnWoslP4"];

pub fn run(ids: &[String]) -> bool {
    let ids: Vec<&str> = if ids.is_empty() { IDS.to_vec() } else { ids.iter().map(String::as_str).collect() };
    let http = Http::new(None).expect("no proxy, no error");
    let r = Resolver::new(Arc::new(InnerTube::new(http, Origins::default())), Quality::Best);
    let mut ok = true;
    for id in ids {
        match r.resolve(id) {
            Ok(Resolved::File(s)) => println!(
                "{id}: client={} itag={} mime=audio/{} bitrate={} size={} host={} lastbyte=ok",
                s.client,
                s.itag,
                s.container.ext(),
                s.bitrate,
                s.size,
                host(&s.urls[0])
            ),
            Ok(Resolved::Live { .. }) => println!("{id}: live"),
            Err(e) => {
                ok = false;
                println!("{id}: RESOLVE FAILED: {e:?}");
            }
        }
    }
    println!("RESULT: {}", if ok { "ALL PASS" } else { "FAILURES" });
    ok
}
