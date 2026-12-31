//! Puts the app together and shows it, on a desktop and on a phone.

use std::{path::PathBuf, sync::Arc};

use crate::{
    account::Account,
    cache::Cache,
    catalog::{Catalog, SignedOut},
    engine::cpal_output,
    error::Result,
    genres::Genres,
    innertube::InnerTube,
    log,
    matching::Matcher,
    model::{Filter, Item},
    net::{Http, Origins, usable_proxy},
    os,
    player::Player,
    plays::Plays,
    resolver::Resolver,
    room::live::Room,
    skips::Skips,
    spotify::Spotify,
    store::{Paths, Settings, read_json},
    ui::{self, App},
    update,
};

/// Runs the app with what it keeps in `paths`, until it ends.
pub fn start(paths: Paths) -> Result<()> {
    std::fs::create_dir_all(&paths.data)?;
    log::init(&paths.data.join("nadavoria.log"));
    update::tidy(&paths.data);
    let settings: Settings = read_json(&paths.settings());
    let (proxy, proxy_note) = usable_proxy(&settings.proxy);
    let http = Arc::new(Http::new(proxy)?);
    let yt = Arc::new(InnerTube::new(Http::new(proxy)?, Origins::default()));
    let account = Arc::new(Account::open(yt.clone(), paths.session.clone(), paths.data.clone()));
    let resolver = Arc::new(Resolver::new(yt.clone(), settings.quality));
    // yt-dlp is a program, and only a desktop runs one.
    #[cfg(windows)]
    {
        use crate::fallback::{self, YtDlp};
        if let Some(found) = YtDlp::find(proxy) {
            let _ = resolver.ytdlp.set(found);
        }
        let (r, h, p) = (resolver.clone(), http.clone(), proxy.map(String::from));
        std::thread::spawn(move || fallback::keep(&h, p.as_deref(), &r.ytdlp));
    }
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
    player.set_blend(settings.blend.then_some(settings.transitions));
    player.set_even_volume(settings.even_volume);
    player.set_skip(settings.skip);
    player.set_equalizer(settings.equalizer);
    if let Some(note) = proxy_note.map(String::from).or(cache_note) {
        player.say(&note);
    }
    let (h, covers) = (http.clone(), paths.covers());
    let colour = Box::new(move |url: &str| ui::images::colour(&h, &covers, url));
    let plays = Arc::new(Plays::open(paths.plays(), settings.recap, colour));
    let _ = player.plays.set(plays.clone());
    let catalog = Catalog::new(yt.clone(), account.clone());
    let ask = Catalog::new(yt.clone(), Arc::new(SignedOut));
    let search = Arc::new(move |q: &str| {
        let song = |i| if let Item::Track(t) = i { Some(t) } else { None };
        Ok(ask.search(q, Filter::Songs)?.into_iter().filter_map(song).collect())
    });
    let find = search.clone();
    let _ = player.skips.set(Skips::open(yt.clone(), paths.data.join("skips.json"), Box::new(move |q| find(q))));
    let matcher = Arc::new(Matcher::open(paths.data.join("matches.json"), Box::new(move |q| search(q))));
    let finder = matcher.clone();
    let _ = player.finder.set(Box::new(move |t| finder.find(t)));
    let spotify = Spotify::open(&paths.data);
    let genres = Genres::open(paths.data.join("genres.json"));
    let settings = settings.into();
    let room = Room::new(http.clone(), player.clone(), Box::new(ui::player_changed));
    os::heard::keep_invites(&paths.data);
    ui::run(Arc::new(App {
        player,
        room,
        catalog,
        cache,
        account,
        spotify,
        matcher,
        plays,
        genres,
        resolver,
        http,
        yt,
        settings,
        paths,
    }))
}

/// Runs on a phone, whose app has the folder `files` for itself.
pub fn phone(files: PathBuf) {
    // Beside it: what Android calls the cache it empties by itself, and downloads must stay.
    let cache = files.with_file_name("songs");
    let session = files.join("session.json");
    if let Err(e) = start(Paths { data: files, cache, session }) {
        log::line(&format!("ended: {e}"));
    }
}
