//! Against YouTube itself. Runs only with NADAVORIA_LIVE=1.

use std::sync::Arc;

use nadavoria::{
    cache::Cache,
    catalog::{Catalog, SignedOut},
    decode::Decoder,
    fallback::{self, YtDlp},
    formats::Quality,
    innertube::InnerTube,
    lyrics,
    model::{CardKind, Filter, Item, Track},
    net::{Http, Origins},
    resolver::{Resolved, Resolver},
    romaji::Reader,
    shop,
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
fn a_radio_goes_on() {
    let Some(yt) = live() else { return };
    let c = Catalog::new(yt, Arc::new(SignedOut));
    let first = c.radio("c-ds99A_T-M").unwrap();
    assert!(first.len() >= 20 && first[0].video_id == "c-ds99A_T-M");
    assert!(
        first.iter().all(|t| !t.title.is_empty() && !t.artist.is_empty() && t.duration_s > 0 && !t.thumb.is_empty())
    );
    let second = c.radio(&first.last().unwrap().video_id).unwrap();
    assert!(second.iter().filter(|t| first.iter().all(|f| f.video_id != t.video_id)).count() >= 10);
}

#[test]
fn lyrics_begin_when_the_singer_does() {
    let Some(yt) = live() else { return };
    let c = Catalog::new(yt.clone(), Arc::new(SignedOut));
    // LRCLIB alone has these late, or with several lines in one.
    for (song, from, lines) in [("Feast o,Tuan", 34, 40), ("Dewa 19 Kangen", 14, 30)] {
        let found = c.search(song, Filter::Songs).unwrap();
        let Some(Item::Track(t)) = found.first() else { panic!("no {song}") };
        let l = lyrics::fetch(&yt, t).unwrap().unwrap();
        let first = l.lines.iter().find(|l| !l.text.is_empty()).unwrap().at_ms / 1000;
        assert!(l.synced && first.abs_diff(from) <= 1 && l.lines.len() >= lines, "{song}: {} at {first} s", l.source);
    }
}

#[test]
fn lyrics_of_a_video_wait_for_its_intro() {
    let Some(yt) = live() else { return };
    // The songs begin at 34.3 and 13.3 s; the videos of them 11.7 and 18.2 s later.
    for (id, artist, title, at) in
        [("9sBktY09RpU", "Feast", "o,Tuan", 46_000), ("9II3OGZETo4", "Tulus", "Hati-Hati di Jalan", 31_500)]
    {
        let t = Track { video_id: id.into(), title: title.into(), artist: artist.into(), ..Track::default() };
        let l = lyrics::fetch(&yt, &t).unwrap().unwrap();
        assert!(l.synced && l.lines[0].at_ms.abs_diff(at) < 500, "{title}: {} {:?}", l.source, l.lines[0]);
    }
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
    let Some(_) = live() else { return };
    let Some(ytdlp) = YtDlp::find(None) else {
        eprintln!("skipped: no yt-dlp");
        return;
    };
    // Nothing answers there.
    let dead = Origins { www: "http://127.0.0.1:9".into(), ..Origins::default() };
    let mut r = Resolver::new(Arc::new(InnerTube::new(Http::new(None).unwrap(), dead)), Quality::Best);
    r.ytdlp = ytdlp.into();
    let Resolved::File(s) = r.resolve("dQw4w9WgXcQ").unwrap() else { panic!("live?") };
    assert_eq!((s.client, r.range(&s, 0, 1023).unwrap().len()), ("yt-dlp", 1024));
}

#[test]
fn yt_dlp_can_be_fetched() {
    let Some(_) = live() else { return };
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("yt-dlp.exe");
    fallback::renew(&Http::new(None).unwrap(), &exe).unwrap();
    assert!(std::process::Command::new(&exe).arg("--version").output().unwrap().status.success());
}

#[test]
fn the_shop_answers() {
    let Some(_) = live() else { return };
    let http = Http::new(None).unwrap();
    let offers = shop::offers(&http).unwrap();
    assert_eq!(offers.len(), 12);
    let o = offers.iter().find(|o| o.id == "papercut-light").unwrap();
    let d = tempfile::tempdir().unwrap();
    assert_eq!(shop::fetch(&http, d.path(), o, |_| ()).unwrap().id, o.id);
}

#[test]
fn japanese_is_read() {
    let Some(_) = live() else { return };
    let (d, http) = (tempfile::tempdir().unwrap(), Http::new(None).unwrap());
    let r = Reader::open(&http, &d.path().join("dictionary")).unwrap();
    for (line, want) in [
        ("君の名前は、東京で baby!", "kimi no namae wa, toukyou de baby!"),
        ("スーパーマーケットへ行きましょう！", "suupaamaaketto e ikimashou!"),
        ("今夜、二人っきりで", "kon'ya, futarikkiri de"),
        ("喜びを分け合って", "yorokobi o wakeatte"),
        ("水を飲んだ", "mizu o nonda"),
        ("一人で 二人称", "hitori de nininshou"),
        ("Whatever you say 君を思う", "Whatever you say kimi o omou"),
        ("ほら say \"no\" ba-ba-baby (oh-oh)", "hora say \"no\" ba-ba-baby (oh-oh)"),
        ("don't 泣かないで I'm here", "don't nakanaide I'm here"),
        ("100年 ＬＯＶＥ", "100nen LOVE"),
        ("babyは「Love」を", "baby wa \"Love\" o"),
        ("only words", ""),
    ] {
        assert_eq!(r.read(line), want);
    }
    // As a power cut may leave it.
    drop(r);
    let dir = d.path().join("dictionary");
    for file in ["matrix.mtx", "dict.vals"] {
        drop(Reader::open(&http, &dir).unwrap());
        let long = std::fs::metadata(dir.join(file)).unwrap().len();
        std::fs::write(dir.join(file), vec![0; long as usize]).unwrap();
        assert!(Reader::open(&http, &dir).is_err(), "{file}");
        assert!(!dir.exists(), "the next try gets it anew");
    }
}
