//! YouTube Music's browse and search answers, read into the model. What is not understood is
//! left out: a new kind of shelf must not take the page down.

use serde_json::{Value, json};

use crate::{
    error::{Error, Result},
    model::*,
};

const SECTIONS: &str = "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer";

fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
    v.pointer(path).unwrap_or(&Value::Null)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn text(v: &Value) -> String {
    match v["runs"].as_array() {
        Some(runs) => runs.iter().filter_map(|r| r["text"].as_str()).collect(),
        None => v["simpleText"].as_str().unwrap_or("").into(),
    }
}

/// Seconds of "3:28" or "1:02:05".
pub fn duration(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.split(':').collect();
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(|p| digits(p)) || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    parts.iter().try_fold(0u32, |n, p| n.checked_mul(60)?.checked_add(p.parse().ok()?))
}

/// Seconds of "2 hr 18 min".
fn spoken_duration(s: &str) -> u32 {
    let words: Vec<&str> = s.split_whitespace().collect();
    words
        .windows(2)
        .filter_map(|w| {
            Some(
                w[0].parse::<u32>().ok()?
                    * match w[1] {
                        "hr" => 3600,
                        "min" => 60,
                        "sec" => 1,
                        _ => return None,
                    },
            )
        })
        .sum()
}

/// Google's image servers cut to size and format on request; `-rj` forces JPEG.
pub fn cover(url: &str) -> String {
    match url.rsplit_once("=w") {
        Some((base, _)) if url.contains("googleusercontent.com/") => format!("{base}=w226-h226-l90-rj"),
        _ => url.into(),
    }
}

fn thumb(v: &Value) -> String {
    let t = if v["thumbnailRenderer"].is_null() { &v["thumbnail"] } else { &v["thumbnailRenderer"] };
    let all = ["musicThumbnailRenderer", "croppedSquareThumbnailRenderer"]
        .iter()
        .map(|k| list(&t[*k]["thumbnail"]["thumbnails"]))
        .find(|l| !l.is_empty())
        .unwrap_or(&[]);
    // The smallest that is not blurry in a card; the last one can be thousands of pixels.
    let big = all.iter().find(|t| t["width"].as_u64().unwrap_or(0) >= 226).or(all.last());
    big.and_then(|t| t["url"].as_str()).map(cover).unwrap_or_default()
}

fn page_type(nav: &Value) -> &str {
    at(nav, "/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .as_str()
        .unwrap_or("")
}

fn browse_id(nav: &Value) -> Option<String> {
    nav["browseEndpoint"]["browseId"].as_str().map(Into::into)
}

/// What the runs under a title say: "Artist • Album • 3:28", names linked to their pages.
#[derive(Default)]
struct Byline {
    artists: Vec<String>,
    artist_id: Option<String>,
    album: String,
    album_id: Option<String>,
    duration_s: u32,
    plays: String,
    plain: Vec<String>,
}

const KINDS: [&str; 8] = ["Song", "Video", "Single", "EP", "Album", "Artist", "Playlist", "Episode"];

impl Byline {
    fn read<'a>(runs: impl Iterator<Item = &'a Value>) -> Byline {
        let mut b = Byline::default();
        for (i, r) in runs.enumerate() {
            let s = r["text"].as_str().unwrap_or("").trim();
            let nav = &r["navigationEndpoint"];
            match page_type(nav) {
                "MUSIC_PAGE_TYPE_ARTIST"
                | "MUSIC_PAGE_TYPE_USER_CHANNEL"
                | "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE" => {
                    b.artists.push(s.into());
                    if page_type(nav) == "MUSIC_PAGE_TYPE_ARTIST" {
                        b.artist_id = b.artist_id.or_else(|| browse_id(nav));
                    }
                    continue;
                }
                "MUSIC_PAGE_TYPE_ALBUM" => {
                    b.album = s.into();
                    b.album_id = browse_id(nav);
                    continue;
                }
                _ => {}
            }
            if matches!(s, "" | "•" | "&" | ",") || (i == 0 && KINDS.contains(&s)) {
                continue;
            }
            if let Some(d) = duration(s) {
                b.duration_s = d;
            } else if [" plays", " play", " views", " view"].iter().any(|e| s.ends_with(e)) {
                b.plays = s.into();
            } else {
                b.plain.push(s.into());
            }
        }
        b
    }

    fn track(self, video_id: &str, title: String, thumb: String, explicit: bool) -> Track {
        let mut plain = self.plain.into_iter();
        let artist = if self.artists.is_empty() { plain.next().unwrap_or_default() } else { self.artists.join(", ") };
        Track {
            video_id: video_id.into(),
            title,
            artist,
            artist_id: self.artist_id,
            album: self.album,
            album_id: self.album_id,
            duration_s: self.duration_s,
            plays: self.plays,
            thumb,
            explicit,
            ..Track::default()
        }
    }
}

fn explicit(v: &Value) -> bool {
    list(&v["badges"])
        .iter()
        .chain(list(&v["subtitleBadges"]))
        .any(|b| at(b, "/musicInlineBadgeRenderer/icon/iconType") == "MUSIC_EXPLICIT_BADGE")
}

fn card(nav: &Value, title: String, subtitle: String, thumb: String) -> Option<Item> {
    let id = browse_id(nav)?;
    let kind = match page_type(nav) {
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => CardKind::Artist,
        "MUSIC_PAGE_TYPE_ALBUM" => CardKind::Album,
        "MUSIC_PAGE_TYPE_PLAYLIST" => CardKind::Playlist,
        "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE" => CardKind::Podcast,
        _ => return None,
    };
    let id = if kind == CardKind::Playlist { id.strip_prefix("VL").unwrap_or(&id).into() } else { id };
    Some(Item::Card(Card { kind, id, title, subtitle, thumb }))
}

/// What the heart beside a song says.
fn like_button(v: &Value) -> Option<bool> {
    v["likeButtonRenderer"]["likeStatus"].as_str().map(|s| s == "LIKE")
}

/// Whether the account likes the video that a `next` answer is about.
pub fn liked(v: &Value) -> Option<bool> {
    match v {
        Value::Object(o) => like_button(v).or_else(|| o.values().find_map(liked)),
        Value::Array(a) => a.iter().find_map(liked),
        _ => None,
    }
}

/// The songs of a radio, as the web player lists what comes next.
pub fn radio(v: &Value) -> Vec<Track> {
    const TABS: &str = "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer/contents";
    let one = |c: &Value| {
        let wrapped = at(c, "/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer");
        let r = if wrapped.is_null() { &c["playlistPanelVideoRenderer"] } else { wrapped };
        let id = r["videoId"].as_str().filter(|_| r["unplayableText"].is_null())?;
        let picture = json!({"thumbnail": {"musicThumbnailRenderer": {"thumbnail": r["thumbnail"]}}});
        let b = Byline::read(list(&r["longBylineText"]["runs"]).iter());
        let duration_s = duration(&text(&r["lengthText"])).unwrap_or(0);
        Some(Track { duration_s, ..b.track(id, text(&r["title"]), thumb(&picture), explicit(r)) })
    };
    list(at(v, TABS)).iter().filter_map(one).collect()
}

/// The playlists that a song can be put in. Liked songs are not among them: that is what the heart is for.
pub fn own_playlists(v: &Value) -> Vec<Card> {
    let all = list(&v["contents"]).iter().flat_map(|c| list(&c["addToPlaylistRenderer"]["playlists"]));
    all.filter_map(|p| {
        let p = &p["playlistAddToOptionRenderer"];
        let id = p["playlistId"].as_str().filter(|id| *id != "LM")?;
        let (title, subtitle) = (text(&p["title"]), text(&p["shortBylineText"]));
        Some(Card { kind: CardKind::Playlist, id: id.into(), title, subtitle, thumb: thumb(p) })
    })
    .collect()
}

/// One entry of a list, shelf, album or search answer, read from its list renderer.
fn list_item(r: &Value) -> Option<Item> {
    let column = |c: &'_ Value| -> Value { at(c, "/musicResponsiveListItemFlexColumnRenderer/text").clone() };
    let columns: Vec<Value> = list(&r["flexColumns"]).iter().map(column).collect();
    let first = columns.first()?;
    let title = text(first);
    if title.is_empty() {
        return None;
    }
    let watch = at(first, "/runs/0/navigationEndpoint/watchEndpoint/videoId").as_str();
    if let Some(id) = r["playlistItemData"]["videoId"].as_str().or(watch) {
        let fixed = list(&r["fixedColumns"])
            .iter()
            .flat_map(|c| list(at(c, "/musicResponsiveListItemFixedColumnRenderer/text/runs")));
        let b = Byline::read(columns[1..].iter().flat_map(|c| list(&c["runs"])).chain(fixed));
        let entry = r["playlistItemData"]["playlistSetVideoId"].as_str().unwrap_or("").into();
        let liked = list(at(r, "/menu/menuRenderer/topLevelButtons")).iter().find_map(like_button);
        return Some(Item::Track(Track { entry, liked, ..b.track(id, title, thumb(r), explicit(r)) }));
    }
    let subtitle = columns.get(1).map(text).unwrap_or_default();
    card(&r["navigationEndpoint"], title, subtitle, thumb(r))
}

/// A card of a carousel or a grid.
fn two_row_item(r: &Value) -> Option<Item> {
    let title = text(&r["title"]);
    let nav = &r["navigationEndpoint"];
    if title.is_empty() {
        return None;
    }
    if let Some(id) = nav["watchEndpoint"]["videoId"].as_str() {
        let b = Byline::read(list(&r["subtitle"]["runs"]).iter());
        return Some(Item::Track(b.track(id, title, thumb(r), explicit(r))));
    }
    card(nav, title, text(&r["subtitle"]), thumb(r))
}

/// An episode of a podcast's page.
fn multi_row_item(r: &Value) -> Option<Item> {
    let id = at(r, "/onTap/watchEndpoint/videoId").as_str()?;
    let length = at(r, "/playbackProgress/musicPlaybackProgressRenderer/durationText");
    Some(Item::Track(Track {
        video_id: id.into(),
        title: text(&r["title"]),
        duration_s: spoken_duration(&text(length)),
        thumb: thumb(r),
        ..Track::default()
    }))
}

fn items(contents: &Value) -> Vec<Item> {
    list(contents)
        .iter()
        .filter_map(|c| {
            list_item(&c["musicResponsiveListItemRenderer"])
                .or_else(|| two_row_item(&c["musicTwoRowItemRenderer"]))
                .or_else(|| multi_row_item(&c["musicMultiRowListItemRenderer"]))
        })
        .collect()
}

fn tracks(contents: &Value) -> Vec<Track> {
    items(contents)
        .into_iter()
        .filter_map(|i| match i {
            Item::Track(t) => Some(t),
            Item::Card(_) => None,
        })
        .collect()
}

fn next_token(v: &Value) -> Option<String> {
    at(v, "/continuations/0/nextContinuationData/continuation").as_str().map(Into::into)
}

/// The token of a list's last item, or of the list itself.
fn more(contents: &Value, holder: &Value) -> Option<String> {
    let end = at(list(contents).last().unwrap_or(&Value::Null), "/continuationItemRenderer/continuationEndpoint");
    let commands = list(at(end, "/commandExecutorCommand/commands"));
    std::iter::once(end)
        .chain(commands)
        .find_map(|c| at(c, "/continuationCommand/token").as_str())
        .map(Into::into)
        .or_else(|| next_token(holder))
}

pub fn search(v: &Value) -> Vec<Item> {
    let sections =
        at(v, "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents");
    list(sections).iter().flat_map(|s| items(&s["musicShelfRenderer"]["contents"])).collect()
}

fn sections(contents: &Value) -> Vec<Shelf> {
    let mut out = vec![];
    for s in list(contents) {
        let inner = &s["itemSectionRenderer"]["contents"];
        if inner.is_array() {
            out.extend(sections(inner));
            continue;
        }
        let carousel = &s["musicCarouselShelfRenderer"];
        let grid = &s["gridRenderer"];
        let shelf = &s["musicShelfRenderer"];
        let (title, contents) = if carousel.is_object() {
            (at(carousel, "/header/musicCarouselShelfBasicHeaderRenderer/title"), &carousel["contents"])
        } else if grid.is_object() {
            (at(grid, "/header/gridHeaderRenderer/title"), &grid["items"])
        } else {
            (&shelf["title"], &shelf["contents"])
        };
        let items = items(contents);
        if !items.is_empty() {
            let header = at(carousel, "/header/musicCarouselShelfBasicHeaderRenderer");
            let more = at(header, "/moreContentButton/buttonRenderer/navigationEndpoint");
            out.push(Shelf {
                title: text(title),
                items,
                covers: contents[0]["musicTwoRowItemRenderer"].is_object(),
                who: text(&header["strapline"]),
                face: thumb(header),
                more: browse_id(more).map(|id| (id, more["browseEndpoint"]["params"].as_str().unwrap_or("").into())),
            });
        }
    }
    out
}

/// The shelves of home or a library list, and the token of those after them.
pub fn shelves(v: &Value) -> (Vec<Shelf>, Option<String>) {
    let mut section_list = at(v, SECTIONS);
    if section_list.is_null() {
        section_list = at(v, "/continuationContents/sectionListContinuation");
    }
    (sections(&section_list["contents"]), next_token(section_list))
}

/// The cards of a library list's page. Its token is the grid's or shelf's, not the page's.
/// Whether YouTube took the request as signed in; `None` when it does not say.
pub fn logged_in(v: &Value) -> Option<bool> {
    v.pointer("/responseContext/serviceTrackingParams")?
        .as_array()?
        .iter()
        .flat_map(|s| s["params"].as_array().into_iter().flatten())
        .find(|p| p["key"] == "logged_in")
        .map(|p| p["value"] == "1")
}

pub fn library(v: &Value) -> (Vec<Card>, Option<String>) {
    let next = &v["continuationContents"];
    let grid = &next["gridContinuation"];
    let shelf = &next["musicShelfContinuation"];
    let (found, more) = if grid.is_object() {
        (items(&grid["items"]), next_token(grid))
    } else if shelf.is_object() {
        (items(&shelf["contents"]), next_token(shelf))
    } else {
        let contents = &at(v, SECTIONS)["contents"];
        let token = list(contents).iter().find_map(|s| {
            let s = if s["itemSectionRenderer"].is_object() { at(s, "/itemSectionRenderer/contents/0") } else { s };
            next_token(&s["gridRenderer"]).or_else(|| next_token(&s["musicShelfRenderer"]))
        });
        (sections(contents).into_iter().flat_map(|s| s.items).collect(), token)
    };
    let cards = found.into_iter().filter_map(|i| match i {
        Item::Card(c) => Some(c),
        Item::Track(_) => None,
    });
    (cards.collect(), more)
}

/// The next tracks of a long playlist.
pub fn tracks_after(v: &Value) -> (Vec<Track>, Option<String>) {
    let new = at(v, "/onResponseReceivedActions/0/appendContinuationItemsAction/continuationItems");
    if new.is_array() {
        return (tracks(new), more(new, &Value::Null));
    }
    let next = &v["continuationContents"];
    let old = if next["musicPlaylistShelfContinuation"].is_object() {
        &next["musicPlaylistShelfContinuation"]
    } else {
        &next["musicShelfContinuation"]
    };
    (tracks(&old["contents"]), more(&old["contents"], old))
}

pub fn page(v: &Value, kind: CardKind, id: &str) -> Result<Page> {
    if kind == CardKind::Artist { artist(v) } else { collection(v, kind, id) }
}

/// The header in `head`, and whether it is of a playlist that the account may change.
fn header(head: &Value) -> (&Value, bool) {
    let own = &head["musicEditablePlaylistDetailHeaderRenderer"];
    let own = (&own["header"]["musicResponsiveHeaderRenderer"], own.is_object());
    if own.1 { own } else { (&head["musicResponsiveHeaderRenderer"], false) }
}

/// Whose it is, what it is, and how long.
fn about(h: &Value) -> String {
    let all = ["straplineTextOne", "subtitle", "secondSubtitle"].map(|k| text(&h[k]));
    all.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" • ")
}

/// What a playlist says about itself after a change.
pub fn new_about(v: &Value) -> Option<String> {
    Some(about(header(&v["newHeader"]).0)).filter(|s| !s.is_empty())
}

fn collection(v: &Value, kind: CardKind, id: &str) -> Result<Page> {
    const COLUMNS: &str = "/contents/twoColumnBrowseResultsRenderer";
    let head = at(at(v, COLUMNS), "/tabs/0/tabRenderer/content/sectionListRenderer/contents/0");
    let (h, own) = header(head);
    if h.is_null() {
        return Err(Error::Parse("no page header"));
    }
    let title = text(&h["title"]);
    let cover = thumb(h);
    let by = Byline::read(list(&h["straplineTextOne"]["runs"]).iter());
    let owner = text(&h["straplineTextOne"]);
    let subtitle = about(h);

    let section = at(at(v, COLUMNS), "/secondaryContents/sectionListRenderer/contents/0");
    let shelf = section.as_object().and_then(|o| o.values().find(|s| s["contents"].is_array())).unwrap_or(&Value::Null);
    let mut tracks = tracks(&shelf["contents"]);
    for t in &mut tracks {
        if t.thumb.is_empty() {
            t.thumb = cover.clone();
        }
        match kind {
            CardKind::Album => {
                t.album = title.clone();
                t.album_id = Some(id.into());
                if t.artist.is_empty() {
                    t.artist = owner.clone();
                    t.artist_id = by.artist_id.clone();
                }
            }
            CardKind::Podcast => t.artist = title.clone(),
            _ => {}
        }
    }
    Ok(Page { title, subtitle, thumb: cover, tracks, shelves: vec![], more: more(&shelf["contents"], shelf), own })
}

fn artist(v: &Value) -> Result<Page> {
    let h = ["musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer", "musicHeaderRenderer"]
        .iter()
        .map(|k| &v["header"][*k])
        .find(|h| h.is_object())
        .ok_or(Error::Parse("no artist header"))?;
    let title = text(&h["title"]);
    let fans = text(at(h, "/subscriptionButton/subscribeButtonRenderer/subscriberCountText"));
    let mut shelves = sections(&at(v, SECTIONS)["contents"]);
    let is_songs = |s: &Shelf| s.items.iter().all(|i| matches!(i, Item::Track(_)));
    let songs = list(&at(v, SECTIONS)["contents"]).iter().any(|s| s["musicShelfRenderer"].is_object());
    let mut top = vec![];
    if songs && shelves.first().is_some_and(is_songs) {
        for i in shelves.remove(0).items {
            if let Item::Track(mut t) = i {
                if t.artist.is_empty() {
                    t.artist = title.clone();
                }
                top.push(t);
            }
        }
    }
    let subtitle = if fans.is_empty() { fans } else { format!("{fans} subscribers") };
    Ok(Page { title, subtitle, thumb: thumb(h), tracks: top, shelves, ..Page::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::fixture;
    use serde_json::json;

    fn load(name: &str) -> Value {
        fixture(name, "https://m.test")
    }
    fn track(i: &Item) -> &Track {
        match i {
            Item::Track(t) => t,
            Item::Card(c) => panic!("{c:?}"),
        }
    }
    fn card(i: &Item) -> &Card {
        match i {
            Item::Card(c) => c,
            Item::Track(t) => panic!("{t:?}"),
        }
    }

    #[test]
    fn songs() {
        let v = search(&load("search-songs"));
        assert_eq!(v.len(), 6);
        let t = track(&v[0]);
        assert_eq!(
            (&*t.video_id, &*t.title, &*t.artist, &*t.album),
            ("vid00000001", "Test Song One", "Artist One", "Album One")
        );
        assert_eq!((t.duration_s, &*t.plays), (208, "21K plays"));
        assert!(
            t.artist_id.as_deref().unwrap().starts_with("UC") && t.album_id.as_deref().unwrap().starts_with("MPRE")
        );
    }

    #[test]
    fn cards() {
        let v = search(&load("search-albums"));
        assert_eq!(v.len(), 6);
        let c = card(&v[0]);
        assert_eq!((c.kind, &*c.id, &*c.title), (CardKind::Album, "MPREbalbum0000000001", "Test Album 1"));
        assert_eq!(c.subtitle, "Album • Artist One • 2026");
        let v = search(&load("search-artists"));
        let c = card(&v[0]);
        assert_eq!((c.kind, &*c.id, &*c.title), (CardKind::Artist, "UCtestartist00000001", "Test Artist 1"));
        let v = search(&load("search-playlists"));
        let c = card(&v[0]);
        assert_eq!((c.kind, &*c.id), (CardKind::Playlist, "PLtestlist000000001"));
        let v = search(&load("search-podcasts"));
        assert_eq!(v.len(), 2);
        let c = card(&v[0]);
        assert_eq!((c.kind, &*c.id), (CardKind::Podcast, "MPSPtestshow00000001"));
    }

    #[test]
    fn episodes_are_tracks_of_their_show() {
        let v = search(&load("search-episodes"));
        assert_eq!(v.len(), 2);
        let t = track(&v[0]);
        assert_eq!((&*t.video_id, &*t.artist), ("ep000000001", "Test Show One"));
    }

    #[test]
    fn album_page() {
        let p = page(&load("album"), CardKind::Album, "MPREb_x").unwrap();
        assert_eq!((&*p.title, p.tracks.len()), ("Test Album Page", 6));
        assert!(p.subtitle.contains("Test Artist") && p.subtitle.contains("2026"), "{}", p.subtitle);
        let t = &p.tracks[0];
        assert_eq!((&*t.video_id, &*t.title, t.duration_s), ("vid00000001", "Track One", 148));
        assert_eq!((&*t.artist, &*t.album, t.album_id.as_deref()), ("Test Artist", "Test Album Page", Some("MPREb_x")));
        assert!(!t.thumb.is_empty());
    }

    #[test]
    fn playlist_page() {
        let p = page(&load("playlist"), CardKind::Playlist, "PLx").unwrap();
        assert_eq!((&*p.title, p.tracks.len()), ("Test Playlist Page", 6));
        // The only continuation in this answer is of the suggestions under the list.
        assert_eq!(p.more, None);
    }

    #[test]
    fn artist_page() {
        let p = page(&load("artist"), CardKind::Artist, "UCx").unwrap();
        assert_eq!((&*p.title, p.tracks.len()), ("Test Artist Page", 5));
        let s: Vec<_> = p.shelves.iter().map(|s| (&*s.title, s.items.len())).collect();
        assert_eq!(s, [("Releases", 1), ("Singles", 6), ("Videos", 4)]);
    }

    #[test]
    fn podcast_page() {
        let p = page(&load("podcast"), CardKind::Podcast, "MPSPx").unwrap();
        assert_eq!((&*p.title, p.tracks.len()), ("Test Podcast Page", 3));
        assert_eq!((&*p.tracks[0].video_id, &*p.tracks[0].artist), ("ep000000001", "Test Podcast Page"));
        assert_eq!(p.tracks[0].duration_s, 2 * 3600 + 18 * 60);
    }

    #[test]
    fn listen_again_keeps_its_order_and_says_whose_it_is() {
        let song = json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "A Song"}]},
            "subtitle": {"runs": [{"text": "Song"}, {"text": " • "}, {"text": "A Singer"}]},
            "navigationEndpoint": {"watchEndpoint": {"videoId": "vid00000001"}}}});
        let list = json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "A List"}]},
            "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPL1", "browseEndpointContextSupportedConfigs":
                {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PLAYLIST"}}}}}});
        let v = json!({"continuationContents": {"sectionListContinuation": {"contents": [{"musicCarouselShelfRenderer": {
            "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Listen again"}]},
                "strapline": {"runs": [{"text": "TEST PERSON"}]},
                "moreContentButton": {"buttonRenderer": {"navigationEndpoint": {"browseEndpoint": {"browseId": "FEall", "params": "p"}}}},
                "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://m.test/face"}]}}}}},
            "contents": [song, list, song]}}]}}});
        let s = &shelves(&v).0[0];
        assert_eq!(
            (&*s.title, &*s.who, &*s.face, s.covers),
            ("Listen again", "TEST PERSON", "https://m.test/face", true)
        );
        assert_eq!(s.more, Some(("FEall".into(), "p".into())));
        assert_eq!((&*track(&s.items[0]).artist, &*card(&s.items[1]).id, s.items.len()), ("A Singer", "PL1", 3));
    }

    #[test]
    fn home_shelves() {
        let (s, more) = shelves(&load("home"));
        let s: Vec<_> = s.iter().map(|s| (&*s.title, s.items.len())).collect();
        assert_eq!(s, [("Fresh picks", 6), ("Community lists", 6)]);
        assert!(more.is_some());
    }

    #[test]
    fn garbage_is_skipped() {
        let mut v = load("home");
        let list = v
            .pointer_mut(
                "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents",
            )
            .unwrap()
            .as_array_mut()
            .unwrap();
        list.insert(0, json!({"musicShelfRenderer": {"contents": [{"x": 1}, null]}}));
        list.insert(1, json!(null));
        assert_eq!(shelves(&v).0.len(), 2);
        assert!(matches!(page(&json!({}), CardKind::Album, "x"), Err(Error::Parse(_))));
        assert!(matches!(page(&json!({}), CardKind::Artist, "x"), Err(Error::Parse(_))));
        assert!(search(&json!({})).is_empty());
    }

    #[test]
    fn both_shapes_of_continuation() {
        let row = json!({"musicResponsiveListItemRenderer": {"playlistItemData": {"videoId": "abcdefghijk"},
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "T"}]}}}]}});
        let new = json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [row,
            {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "N"}}}}]}}]});
        let (t, more) = tracks_after(&new);
        assert_eq!((t.len(), more.as_deref()), (1, Some("N")));
        let old = json!({"continuationContents": {"musicPlaylistShelfContinuation": {"contents": [row],
            "continuations": [{"nextContinuationData": {"continuation": "O"}}]}}});
        let (t, more) = tracks_after(&old);
        assert_eq!((t.len(), more.as_deref()), (1, Some("O")));
    }

    #[test]
    fn durations() {
        assert_eq!(duration("3:28"), Some(208));
        assert_eq!(duration("1:02:05"), Some(3725));
        for bad in ["", "21K plays", "3:2", "a:bc", "2021", ":30"] {
            assert_eq!(duration(bad), None, "{bad}");
        }
    }

    #[test]
    fn covers_are_asked_as_square_jpeg() {
        assert_eq!(
            cover("https://lh3.googleusercontent.com/abc=w60-h60-l90-rj"),
            "https://lh3.googleusercontent.com/abc=w226-h226-l90-rj"
        );
        assert_eq!(cover("https://i.ytimg.com/vi/x/hq.jpg?s=w1-h1"), "https://i.ytimg.com/vi/x/hq.jpg?s=w1-h1");
    }

    #[test]
    fn a_playlist_of_ones_own_can_be_changed() {
        let head = |parts: &str| {
            json!({"musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "Mine"}]},
            "subtitle": {"runs": [{"text": "Playlist"}]}, "secondSubtitle": {"runs": [{"text": parts}]}}})
        };
        let song = |id: &str, like: &str| {
            json!({"musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": id, "playlistSetVideoId": format!("set-{id}")},
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": id}]}}}],
            "menu": {"menuRenderer": {"topLevelButtons": [{"likeButtonRenderer": {"likeStatus": like}}]}}}})
        };
        let page_of = |head: Value| {
            json!({"contents": {"twoColumnBrowseResultsRenderer": {
            "tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [head]}}}}],
            "secondaryContents": {"sectionListRenderer": {"contents": [{"musicPlaylistShelfRenderer": {
                "contents": [song("a", "LIKE"), song("b", "INDIFFERENT")]}}]}}}}})
        };
        let own = json!({"musicEditablePlaylistDetailHeaderRenderer": {"header": head("2 tracks")}});
        let p = page(&page_of(own.clone()), CardKind::Playlist, "PL1").unwrap();
        assert!(p.own && p.subtitle == "Playlist • 2 tracks", "{}", p.subtitle);
        assert_eq!((&*p.tracks[0].entry, p.tracks[0].liked, p.tracks[1].liked), ("set-a", Some(true), Some(false)));
        assert!(!page(&page_of(head("2 tracks")), CardKind::Playlist, "PL1").unwrap().own);
        assert_eq!(new_about(&json!({"newHeader": own})).as_deref(), Some("Playlist • 2 tracks"));
        assert_eq!(new_about(&json!({})), None);
    }

    #[test]
    fn songs_go_into_all_playlists_but_the_liked_ones() {
        let one = |id: &str| {
            json!({"playlistAddToOptionRenderer": {"playlistId": id, "title": {"runs": [{"text": id}]},
            "shortBylineText": {"runs": [{"text": "3 tracks"}]}, "thumbnailRenderer": {"musicThumbnailRenderer":
            {"thumbnail": {"thumbnails": [{"url": "https://m.test/a", "width": 60}]}}}}})
        };
        let v =
            own_playlists(&json!({"contents": [{"addToPlaylistRenderer": {"playlists": [one("LM"), one("PL1")]}}]}));
        assert_eq!(v.len(), 1);
        assert_eq!(
            (&*v[0].id, &*v[0].title, &*v[0].subtitle, &*v[0].thumb),
            ("PL1", "PL1", "3 tracks", "https://m.test/a")
        );
        assert!(own_playlists(&json!({})).is_empty());
    }

    #[test]
    fn a_next_answer_says_whether_it_is_liked() {
        let v = |s: &str| json!({"playerOverlays": [{}, {"x": {"likeButtonRenderer": {"likeStatus": s}}}]});
        assert_eq!((liked(&v("LIKE")), liked(&v("DISLIKE")), liked(&json!({}))), (Some(true), Some(false), None));
    }

    #[test]
    fn a_radio_lists_songs() {
        let link = |s: &str, id: &str, kind: &str| {
            json!({"text": s, "navigationEndpoint": {"browseEndpoint": {"browseId": id,
            "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": kind}}}}})
        };
        let song = json!({"playlistPanelVideoRenderer": {"videoId": "v1", "title": {"runs": [{"text": "One"}]},
            "longBylineText": {"runs": [link("Her", "UC1", "MUSIC_PAGE_TYPE_ARTIST"), {"text": " • "},
                link("Disc", "MPREb_1", "MUSIC_PAGE_TYPE_ALBUM"), {"text": " • "}, {"text": "2022"}]},
            "thumbnail": {"thumbnails": [{"url": "https://m.test/a", "width": 60}]},
            "lengthText": {"runs": [{"text": "2:50"}]}}});
        let mut gone = song.clone();
        gone["playlistPanelVideoRenderer"]["unplayableText"] = json!({"runs": [{"text": "Not here"}]});
        let wrapped = json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": song}});
        let v = json!({"contents": {"singleColumnMusicWatchNextResultsRenderer": {"tabbedRenderer":
            {"watchNextTabbedResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"musicQueueRenderer": {"content":
            {"playlistPanelRenderer": {"contents": [song, gone, wrapped, {"automixPreviewVideoRenderer": {}}]}}}}}}]}}}}});
        let r = radio(&v);
        assert_eq!(r.len(), 2);
        assert_eq!((&*r[0].video_id, &*r[0].title, &*r[0].artist, &*r[0].album), ("v1", "One", "Her", "Disc"));
        assert_eq!((r[0].artist_id.as_deref(), r[0].duration_s, &*r[0].thumb), (Some("UC1"), 170, "https://m.test/a"));
        assert!(radio(&json!({})).is_empty());
    }
}
