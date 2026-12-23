//! Against YouTube itself. Runs only with NADAVORIA_LIVE=1.

use std::sync::Arc;

use nadavoria::{
    formats::Quality,
    innertube::InnerTube,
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
