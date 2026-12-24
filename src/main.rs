#![windows_subsystem = "windows"]

use std::{sync::Arc, time::Duration};

use nadavoria::{
    account::Account,
    cache::Cache,
    catalog::Catalog,
    engine::{Cmd, Engine, Event, Sound, cpal_output},
    error::{Error, Result},
    fallback::YtDlp,
    formats::Quality,
    innertube::InnerTube,
    log,
    model::Track,
    net::{Http, Origins, usable_proxy},
    player::Player,
    resolver::Resolver,
    selftest, signin,
    store::{Paths, Settings, read_json},
    ui::{self, App, shell},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(process: u32) -> i32;
}

/// A windows-subsystem program has no console of its own; borrow the terminal's.
fn attach_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Plays one video id to the end, printing where it is.
fn play(id: &str, volume: f32) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let run = || -> Result<()> {
        let yt = Arc::new(InnerTube::new(Http::new(None)?, Origins::default()));
        let resolver = Arc::new(Resolver::new(yt, Quality::Best));
        let cache = Cache::open(&Paths::from_env().cache, 2 << 30)?;
        let track = cache.track(&Track { video_id: id.into(), ..Track::default() }, &resolver)?;
        let engine = Engine::spawn(cpal_output(), Box::new(move |e| drop(tx.send(e))));
        engine.send(Cmd::Volume(volume));
        engine.send(Cmd::Load { generation: 1, track: Sound::File(track), at: Duration::ZERO, play: true });
        for e in rx {
            println!("{e:?}");
            match e {
                Event::Ended { .. } => break,
                Event::Failed { why, .. } => return Err(Error::Unplayable(why)),
                _ => {}
            }
        }
        Ok(())
    };
    run().inspect_err(|e| println!("{e}")).is_ok()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--selftest") {
        attach_console();
        std::process::exit(if selftest::run(&args[1..]) { 0 } else { 1 });
    }
    if args.first().map(String::as_str) == Some("--play") {
        let volume = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1.0);
        attach_console();
        std::process::exit(if args.get(1).is_some_and(|id| play(id, volume)) { 0 } else { 1 });
    }
    if args.first().map(String::as_str) == Some("--sign-in") {
        std::process::exit(if signin::window().is_ok() { 0 } else { 1 });
    }
    if let [flag, process] = &args[..]
        && flag == "--after"
        && let Ok(process) = process.parse()
    {
        shell::wait_for(process);
    }
    if let Err(e) = window() {
        log::line(&format!("ended: {e}"));
        std::process::exit(1);
    }
}

fn window() -> Result<()> {
    // A copy with a folder of its own runs beside the usual one.
    if std::env::var_os("NADA_DATA").is_none() && !shell::first_instance(ui::show_window) {
        return Ok(());
    }
    let paths = Paths::from_env();
    std::fs::create_dir_all(&paths.data)?;
    log::init(&paths.data.join("nadavoria.log"));
    let settings: Settings = read_json(&paths.settings());
    let (proxy, proxy_note) = usable_proxy(&settings.proxy);
    let http = Arc::new(Http::new(proxy)?);
    let yt = Arc::new(InnerTube::new(Http::new(proxy)?, Origins::default()));
    let account = Arc::new(Account::open(yt.clone(), paths.session.clone()));
    let mut resolver = Resolver::new(yt.clone(), settings.quality);
    resolver.ytdlp = YtDlp::find(proxy);
    let resolver = Arc::new(resolver);
    let limit = u64::from(settings.cache_limit_mb) << 20;
    let (cache, cache_note) = Cache::open_or(settings.cache_dir.as_deref(), &paths.cache, limit)?;
    let player = Player::new(
        cache.clone(),
        resolver.clone(),
        account.clone(),
        cpal_output(),
        read_json(&paths.state()),
        Box::new(ui::player_changed),
    );
    if let Some(note) = proxy_note.map(String::from).or(cache_note) {
        player.say(&note);
    }
    let catalog = Catalog::new(yt.clone(), account.clone());
    let settings = settings.into();
    ui::run(Arc::new(App { player, catalog, cache, account, resolver, http, yt, settings, paths }))
}
