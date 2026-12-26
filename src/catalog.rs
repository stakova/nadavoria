//! YouTube Music's catalog, asked as its web client: signed when there is a session.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::{
    error::{Error, Result},
    innertube::{InnerTube, WEB_AGENT, web_remix_version},
    model::*,
    parse,
};

/// The Origin that signed requests are signed for.
pub const MUSIC: &str = "https://music.youtube.com";
const HOME_PAGES: usize = 3;
/// Some 500 playlists, albums or artists.
const LIBRARY_PAGES: usize = 20;

/// Adds an account's headers to catalog requests; none when signed out.
pub trait Signer: Send + Sync {
    fn headers(&self) -> Vec<(&'static str, String)>;
}

pub struct SignedOut;

impl Signer for SignedOut {
    fn headers(&self) -> Vec<(&'static str, String)> {
        vec![]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LibraryList {
    Playlists,
    Albums,
    Artists,
}

pub struct Catalog {
    yt: Arc<InnerTube>,
    signer: Arc<dyn Signer>,
}

/// One call to music.youtube.com as WEB_REMIX.
pub fn call(yt: &InnerTube, signed: Vec<(&'static str, String)>, endpoint: &str, mut body: Value) -> Result<Value> {
    let version = web_remix_version(yt.now());
    let mut headers = vec![
        ("User-Agent", WEB_AGENT.into()),
        ("Origin", MUSIC.into()),
        ("Referer", format!("{MUSIC}/")),
        ("X-YouTube-Client-Name", "67".into()),
        ("X-YouTube-Client-Version", version.clone()),
    ];
    headers.extend(signed);
    body["context"] = json!({"client": {"clientName": "WEB_REMIX", "clientVersion": version, "hl": "en", "gl": "US"}});
    yt.http.post_json(&format!("{}/youtubei/v1/{endpoint}?prettyPrint=false", yt.origins.music), &headers, &body)
}

impl Catalog {
    pub fn new(yt: Arc<InnerTube>, signer: Arc<dyn Signer>) -> Catalog {
        Catalog { yt, signer }
    }

    fn browse(&self, body: Value) -> Result<Value> {
        call(&self.yt, self.signer.headers(), "browse", body)
    }

    pub fn search(&self, q: &str, f: Filter) -> Result<Vec<Item>> {
        let body = json!({"query": q, "params": f.params()});
        Ok(parse::search(&call(&self.yt, self.signer.headers(), "search", body)?))
    }

    pub fn home(&self) -> Result<Vec<Shelf>> {
        Ok(self.shelves(&self.browse(json!({"browseId": "FEmusic_home"}))?))
    }

    /// What the account played on any device, newest first: a shelf for each day or so.
    pub fn history(&self) -> Result<Vec<Shelf>> {
        Ok(self.shelves(&self.theirs("FEmusic_history")?))
    }

    /// All of a shelf of home, by its `more`.
    pub fn all_of(&self, (id, params): &(String, String)) -> Result<Vec<Shelf>> {
        let mut body = json!({"browseId": id});
        if !params.is_empty() {
            body["params"] = params.as_str().into();
        }
        Ok(self.shelves(&self.browse(body)?))
    }

    /// The shelves of an answer, and of some that follow it.
    fn shelves(&self, first: &Value) -> Vec<Shelf> {
        let (mut shelves, mut more) = parse::shelves(first);
        for _ in 0..HOME_PAGES {
            let Some(token) = more else { break };
            let Ok(next) = self.browse(json!({"continuation": token})) else { break };
            let (s, m) = parse::shelves(&next);
            shelves.extend(s);
            more = m;
        }
        shelves
    }

    /// A page that only an account has.
    fn theirs(&self, id: &str) -> Result<Value> {
        let page = match self.browse(json!({"browseId": id})) {
            Err(Error::Http(401 | 403)) => return Err(Error::SessionRejected),
            r => r?,
        };
        // An old session gets an empty library instead of an error.
        if parse::logged_in(&page) == Some(false) {
            return Err(Error::SessionRejected);
        }
        Ok(page)
    }

    pub fn open(&self, kind: CardKind, id: &str) -> Result<Page> {
        let browse = if kind == CardKind::Playlist { format!("VL{id}") } else { id.into() };
        parse::page(&self.browse(json!({"browseId": browse}))?, kind, id)
    }

    /// The tracks after a page's, by its `more`.
    pub fn more(&self, token: &str) -> Result<(Vec<Track>, Option<String>)> {
        Ok(parse::tracks_after(&self.browse(json!({"continuation": token}))?))
    }

    /// Songs like this one, itself the first. Asked as nobody: what somebody plays is not told for it.
    pub fn radio(&self, video_id: &str) -> Result<Vec<Track>> {
        let body = json!({"videoId": video_id, "playlistId": format!("RDAMVM{video_id}"), "isAudioOnly": true});
        Ok(parse::radio(&call(&self.yt, vec![], "next", body)?))
    }

    pub fn library(&self, which: LibraryList) -> Result<Vec<Card>> {
        let id = match which {
            LibraryList::Playlists => "FEmusic_liked_playlists",
            LibraryList::Albums => "FEmusic_liked_albums",
            LibraryList::Artists => "FEmusic_library_corpus_artists",
        };
        let (mut cards, mut more) = parse::library(&self.theirs(id)?);
        for _ in 0..LIBRARY_PAGES {
            let Some(token) = more else { break };
            let Ok(next) = self.browse(json!({"continuation": token})) else { break };
            let (c, m) = parse::library(&next);
            cards.extend(c);
            more = m;
        }
        // Liked songs are listed separately, so leave them out of the playlists.
        cards.retain(|c| c.id != "LM");
        Ok(cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        net::{Http, Origins},
        testserver::{Resp, TestServer, fixture},
    };

    struct Signed;
    impl Signer for Signed {
        fn headers(&self) -> Vec<(&'static str, String)> {
            vec![("X-Goog-AuthUser", "1".into())]
        }
    }

    fn catalog(s: &TestServer, signer: Arc<dyn Signer>) -> Catalog {
        Catalog::new(Arc::new(InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base))), signer)
    }

    #[test]
    fn search_asks_as_the_web_client_with_each_filter() {
        let s = TestServer::start(|_| Resp::json(&fixture("search-songs", "")));
        let c = catalog(&s, Arc::new(SignedOut));
        for f in Filter::ALL {
            assert_eq!(c.search("a b", f).unwrap().len(), 6);
        }
        let seen = s.requests("/youtubei/v1/search?prettyPrint=false");
        let params: Vec<String> = seen.iter().map(|r| r.json()["params"].as_str().unwrap().into()).collect();
        assert_eq!(
            params,
            [
                "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",
                "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D",
                "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D",
                "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D",
                "EgeKAQQoAEABagoQCRAKEAUQAxAE",
                "EgWKAQJQAWoKEAkQBRAKEAMQBA%3D%3D",
                "EgWKAQJIAWoKEAkQBRAKEAMQBA%3D%3D"
            ]
        );
        let r = &seen[0];
        assert_eq!((&*r.headers["x-youtube-client-name"], r.json()["query"].as_str()), ("67", Some("a b")));
        assert_eq!(r.headers["origin"], "https://music.youtube.com");
        assert_eq!(r.json()["context"]["client"]["clientName"], "WEB_REMIX");
        assert!(!r.headers.contains_key("x-goog-authuser"));
        assert!(!r.headers.contains_key("x-goog-visitor-id"));
    }

    #[test]
    fn signed_headers_are_sent() {
        let s = TestServer::start(|_| Resp::json(&fixture("search-songs", "")));
        catalog(&s, Arc::new(Signed)).search("a", Filter::Songs).unwrap();
        assert_eq!(s.requests("/search")[0].headers["x-goog-authuser"], "1");
    }

    #[test]
    fn home_stops_after_three_continuations() {
        let s = TestServer::start(|r| {
            if r.json().get("continuation").is_some() {
                Resp::json(&json!({"continuationContents": {"sectionListContinuation": {
                    "contents": fixture("home", "").pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"),
                    "continuations": [{"nextContinuationData": {"continuation": "again"}}]}}}))
            } else {
                Resp::json(&fixture("home", ""))
            }
        });
        assert_eq!(catalog(&s, Arc::new(SignedOut)).home().unwrap().len(), 8);
        assert_eq!(s.count("/browse"), 4);
        assert_eq!(s.requests("/browse")[0].json()["browseId"], "FEmusic_home");
    }

    #[test]
    fn a_failed_continuation_keeps_what_was_read() {
        let s = TestServer::start(|r| {
            if r.json().get("continuation").is_some() { Resp::new(500, "") } else { Resp::json(&fixture("home", "")) }
        });
        assert_eq!(catalog(&s, Arc::new(SignedOut)).home().unwrap().len(), 2);
    }

    #[test]
    fn pages_browse_their_ids() {
        let s = TestServer::start(|_| Resp::json(&fixture("playlist", "")));
        let c = catalog(&s, Arc::new(SignedOut));
        c.open(CardKind::Playlist, "PLabc").unwrap();
        c.open(CardKind::Podcast, "MPSPabc").unwrap();
        let ids: Vec<_> = s.requests("/browse").iter().map(|r| r.json()["browseId"].clone()).collect();
        assert_eq!(ids, ["VLPLabc", "MPSPabc"]);
    }

    #[test]
    fn library_lists_leave_liked_songs_out() {
        let row = |id: &str| {
            json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": id}]}, "navigationEndpoint": {"browseEndpoint": {
            "browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PLAYLIST"}}}}}})
        };
        let first = json!({"contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {
            "contents": [{"gridRenderer": {"items": [row("VLLM"), row("VLPL1")],
            "continuations": [{"nextContinuationData": {"continuation": "c"}}]}}]}}}}]}}});
        let next = json!({"continuationContents": {"gridContinuation": {"items": [row("VLPL2")]}}});
        let s =
            TestServer::start(move |r| Resp::json(if r.json().get("continuation").is_some() { &next } else { &first }));
        let v = catalog(&s, Arc::new(Signed)).library(LibraryList::Playlists).unwrap();
        assert_eq!(v.iter().map(|c| &*c.id).collect::<Vec<_>>(), ["PL1", "PL2"]);
        assert_eq!(s.requests("/browse")[0].json()["browseId"], "FEmusic_liked_playlists");
    }

    #[test]
    fn history_comes_by_day_without_its_notices() {
        let song = |id: &str| {
            json!({"musicResponsiveListItemRenderer": {"playlistItemData": {"videoId": id}, "flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": id}]}}}]}})
        };
        let day = |title: &str, songs: Vec<Value>| json!({"musicShelfRenderer": {"title": {"runs": [{"text": title}]}, "contents": songs}});
        let page = json!({"contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {
            "contents": [{"itemSectionRenderer": {"contents": [{"musicNotifierShelfRenderer": {}}]}},
                day("Today", vec![song("vid00000001"), song("vid00000002")]), day("Yesterday", vec![song("vid00000001")])]}}}}]}}});
        let s = TestServer::start(move |_| Resp::json(&page));
        let v = catalog(&s, Arc::new(Signed)).history().unwrap();
        let days: Vec<_> = v.iter().map(|s| (&*s.title, s.items.len(), s.covers)).collect();
        assert_eq!(days, [("Today", 2, false), ("Yesterday", 1, false)]);
        let r = &s.requests("/browse")[0];
        assert_eq!((r.json()["browseId"].as_str(), &*r.headers["x-goog-authuser"]), (Some("FEmusic_history"), "1"));
    }

    #[test]
    fn a_library_seen_as_a_stranger_is_a_refused_session() {
        let stranger = json!({"responseContext": {"serviceTrackingParams": [
            {"service": "GUIDED_HELP", "params": [{"key": "logged_in", "value": "0"}]}]}, "contents": {}});
        let s = TestServer::start(move |_| Resp::json(&stranger));
        let r = catalog(&s, Arc::new(Signed)).library(LibraryList::Albums);
        assert!(matches!(r, Err(Error::SessionRejected)));
        assert!(matches!(catalog(&s, Arc::new(Signed)).history(), Err(Error::SessionRejected)));
        let s = TestServer::start(|_| Resp { status: 401, ..Resp::json(&json!({})) });
        let r = catalog(&s, Arc::new(Signed)).library(LibraryList::Albums);
        assert!(matches!(r, Err(Error::SessionRejected)));
    }
}
