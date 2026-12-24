//! Against YouTube itself. Runs only with NADAVORIA_LIVE=1.

use std::sync::Arc;

use nadavoria::{
    cache::Cache,
    catalog::{Catalog, SignedOut},
    decode::Decoder,
    fallback::YtDlp,
    formats::Quality,
    innertube::InnerTube,
    model::Track,
    model::{CardKind, Filter},
    net::{Http, Origins},
    resolver::{Resolved, Resolver},
};

fn live() -> Option<Arc<InnerTube>> {
    if std::env::var("NADAVORIA_LIVE").as_deref() != Ok("1") {
        eprintln!("skipped: set NADAVORIA_LIVE=1");
        return None;
    }
    Some(Arc::new(InnerTube::new(Http::new(None).unwrap(), Origins::default())))
}

#[test]
fn resolves_and_serves_ranges() {
    let Some(yt) = live() else { return };
    let r = Resolver::new(yt, Quality::Best);
    let Resolved::File(s) = r.resolve("dQw4w9WgXcQ").unwrap() else { panic!("live?") };
    assert_eq!(s.itag, 251);
    assert_eq!(r.range(&s, 0, 1023).unwrap().len(), 1024);
}

#[test]
fn searches_and_opens_an_album() {
    let Some(yt) = live() else { return };
    let c = Catalog::new(yt, Arc::new(SignedOut));
    assert!(c.search("Tulus", Filter::Songs).unwrap().len() >= 10);
    let album = c.open(CardKind::Album, "MPREb_FhFNL0RYk0k").unwrap();
    assert!(!album.title.is_empty() && album.tracks.iter().all(|t| !t.title.is_empty() && t.duration_s > 0));
    assert!(!c.home().unwrap().is_empty());
}

#[test]
fn seeks_in_a_real_file_land_on_target() {
    let Some(yt) = live() else { return };
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::open(dir.path(), 1 << 30).unwrap();
    let resolver = Arc::new(Resolver::new(yt, Quality::Best));
    let t = Track { video_id: "dQw4w9WgXcQ".into(), ..Track::default() };
    let f = cache.track(&t, &resolver).unwrap();
    let g = f.clone();
    let mut d = Decoder::open(Box::new(move || Box::new(g.reader(Arc::default()))), f.container()).unwrap();
    let to = std::time::Duration::from_secs(100);
    assert!(to - d.seek(to).unwrap() < std::time::Duration::from_millis(30));
    let (mut buf, mut n) = (vec![], 0);
    while d.next(&mut buf).unwrap() {
        n += buf.len() / 2;
    }
    let left = n as f64 / d.rate() as f64;
    let want = f.duration_ms() as f64 / 1000.0 - 100.0;
    assert!((left - want).abs() < 0.1, "{left} s left, not {want}");
}

#[test]
fn yt_dlp_finds_what_the_player_api_does_not_give() {
    let Some(yt) = live() else { return };
    let Some(ytdlp) = YtDlp::find(None) else {
        eprintln!("skipped: no yt-dlp");
        return;
    };
    // Nothing answers there.
    let dead = Origins { www: "http://127.0.0.1:9".into(), ..Origins::default() };
    let mut r = Resolver::new(Arc::new(InnerTube::new(Http::new(None).unwrap(), dead)), Quality::Best);
    r.ytdlp = Some(ytdlp);
    let Resolved::File(s) = r.resolve("dQw4w9WgXcQ").unwrap() else { panic!("live?") };
    assert_eq!((s.client, r.range(&s, 0, 1023).unwrap().len()), ("yt-dlp", 1024));
    // A children's video.
    let mut r = Resolver::new(yt, Quality::Best);
    r.ytdlp = YtDlp::find(None);
    let Resolved::File(s) = r.resolve("XqZsoesa55w").unwrap() else { panic!("live?") };
    assert_eq!(r.range(&s, s.size - 100, s.size - 1).unwrap().len(), 100);
}
