//! The optional themes: finds them in the newest release of their repository, and fetches one.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use serde::Deserialize;
use serde_json::Value;

use crate::{
    error::{Error, Result},
    net::{DAMAGED, Http},
    pack::{self, Pack},
    theme::FOREST,
    update::{self, FILES},
};

/// By the repository's number, as in update.rs; the number is filled in once the repository exists.
const SHOP: &str = "https://api.github.com/repositories/0/releases/latest";
const INDEX: &str = "index.json";
const MAX_LIST: u64 = 1 << 20;
const MAX_OFFERS: usize = 100;
/// So many characters of what a theme says of itself.
const MAX_ABOUT: usize = 200;
const UNREAD: &str = "The list of themes could not be read.";

/// A theme that can be had.
#[derive(Clone, Debug)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Costs more of the processor than others.
    pub heavy: bool,
    pub size: u64,
    /// The address of a picture of it, or nothing.
    pub picture: String,
    url: String,
    sha256: String,
}

/// A file of the release.
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn offers(http: &Http) -> Result<Vec<Offer>> {
    let assets = match http.get(SHOP, &update::headers(), MAX_LIST)? {
        (200, body) => assets(&body)?,
        (status, _) => return Err(told(Error::Http(status))),
    };
    let index = assets.get(INDEX).filter(|i| i.size <= MAX_LIST).ok_or_else(|| refused(UNREAD))?;
    let body = http.download(&index.browser_download_url, index.size, |_| ()).map_err(told)?;
    if body.len() as u64 != index.size {
        return Err(refused(DAMAGED));
    }
    list(&body, &assets)
}

fn refused(why: &str) -> Error {
    Error::Refused(why.into())
}

/// `Error::Http` would say that YouTube answered.
fn told(e: Error) -> Error {
    match e {
        Error::Http(status) => Error::Refused(format!("GitHub answered HTTP {status}. Please try again later.")),
        e => e,
    }
}

/// The release's files by name, without those that lie elsewhere than on GitHub.
fn assets(release: &[u8]) -> Result<HashMap<String, Asset>> {
    #[derive(Deserialize)]
    struct Release {
        assets: Vec<Asset>,
    }
    let r: Release = serde_json::from_slice(release).map_err(|_| refused(UNREAD))?;
    let ours = r.assets.into_iter().filter(|a| a.browser_download_url.starts_with(FILES));
    Ok(ours.map(|a| (a.name.clone(), a)).collect())
}

/// What `index.json` offers of them. An entry that is wrong is left out.
fn list(index: &[u8], assets: &HashMap<String, Asset>) -> Result<Vec<Offer>> {
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }
    #[derive(Deserialize)]
    struct Index {
        themes: Vec<Value>,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        name: String,
        about: String,
        heavy: bool,
        file: String,
        size: u64,
        sha256: String,
        #[serde(default)]
        picture: String,
    }
    // First, for the rest may be written otherwise there.
    match serde_json::from_slice::<Format>(index) {
        Ok(f) if f.format == 1 => {}
        Ok(f) if f.format > 1 => return Err(refused("Please update Nadavoria to see the themes.")),
        _ => return Err(refused(UNREAD)),
    }
    let index: Index = serde_json::from_slice(index).map_err(|_| refused(UNREAD))?;
    let address = |file: &str| assets.get(file).map(|a| a.browser_download_url.clone());
    let mut seen = HashSet::new();
    let offers = index.themes.into_iter().filter_map(|v| {
        let e: Entry = serde_json::from_value(v).ok()?;
        let url = address(&e.file)?;
        let fine = pack::is_id(&e.id) && e.id != FOREST && pack::is_name(&e.name) && e.size <= pack::MAX_FILE;
        (fine && seen.insert(e.id.clone())).then(|| Offer {
            picture: address(&e.picture).unwrap_or_default(),
            sha256: e.sha256.to_lowercase(),
            id: e.id,
            name: e.name,
            about: e.about.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_ABOUT).collect(),
            heavy: e.heavy,
            size: e.size,
            url,
        })
    });
    Ok(offers.take(MAX_OFFERS).collect())
}

/// Downloads the theme and installs it. What is wrong changes nothing.
pub fn fetch(http: &Http, themes: &Path, o: &Offer, progress: impl FnMut(f32)) -> Result<Pack> {
    let bytes = http.download(&o.url, o.size.min(pack::MAX_FILE), progress).map_err(told)?;
    if bytes.len() as u64 != o.size || update::sha256(&bytes)? != o.sha256 {
        return Err(refused(DAMAGED));
    }
    pack::install(themes, &o.id, &bytes)
}

/// Whether the theme is installed, with other bytes than the offered ones.
pub fn stale(themes: &Path, o: &Offer) -> bool {
    // A file that cannot be read now is left alone: fetching it again would not surely help.
    let have = pack::file(themes, &o.id).and_then(|p| pack::bytes(&p)).and_then(|b| update::sha256(&b));
    have.is_ok_and(|sum| sum != o.sha256)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;
    use crate::testserver::{Resp, TestServer};

    const LIGHT: &[u8] = include_bytes!("../TESTDATA/themes/papercut-light.theme");
    const WAYANG: &[u8] = include_bytes!("../TESTDATA/themes/wayang.theme");

    pub(crate) fn offer(url: &str, file: &[u8]) -> Offer {
        Offer {
            id: "papercut-light".into(),
            name: "Papercut Light".into(),
            about: String::new(),
            heavy: false,
            size: file.len() as u64,
            picture: String::new(),
            url: url.into(),
            sha256: update::sha256(file).unwrap(),
        }
    }

    #[test]
    fn the_list_names_what_can_be_had() {
        let asset = |name: &str, url: &str| json!({"name": name, "browser_download_url": url, "size": 5});
        let here = |name: &str| asset(name, &format!("{FILES}{name}"));
        let release = json!({"assets": [
            here("index.json"), here("a.theme"), here("a.jpg"), here("b.theme"), here("Bad.theme"),
            here("big.theme"), here("again.theme"),
            asset("far.theme", "https://github.com.evil.example/far.theme"),
            asset("b.jpg", "http://github.com/b.jpg"),
        ]});
        let files = assets(release.to_string().as_bytes()).unwrap();
        assert!(files.contains_key("index.json") && !files.contains_key("far.theme"));

        let entry = |id: &str, file: &str, size: u64, picture: &str| {
            json!({"id": id, "name": id, "about": "x", "heavy": true, "file": file, "size": size, "sha256": "AB",
                "picture": picture})
        };
        let named = |id: &str, name: &str| {
            let mut e = entry(id, "a.theme", 5, "");
            e["name"] = name.into();
            e
        };
        let index = json!({"format": 1, "themes": [
            entry("a", "a.theme", 5, "a.jpg"),
            entry("gone", "gone.theme", 5, "a.jpg"),
            entry("Bad", "Bad.theme", 5, "a.jpg"),
            entry("big", "big.theme", (4 << 20) + 1, "a.jpg"),
            entry("far", "far.theme", 5, "a.jpg"),
            json!({"id": "half"}),
            7,
            entry("b", "b.theme", 4 << 20, "b.jpg"),
            entry("a", "again.theme", 5, ""),
            entry("forest", "a.theme", 5, ""),
            named("nameless", " "),
            named("lines", "a\nb"),
            named("long", &"é".repeat(61)),
            json!({"id": "c", "name": 7}),
            entry("c", "gone.theme", 5, ""),
            named("c", "C"),
        ]});
        let all = list(index.to_string().as_bytes(), &files).unwrap();
        assert_eq!(all.iter().map(|o| &*o.id).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(all[2].name, "C", "the wrong ones before it do not count");
        let a = &all[0];
        assert_eq!(
            (&*a.url, &*a.picture, &*a.sha256),
            ("https://github.com/a.theme", "https://github.com/a.jpg", "ab")
        );
        assert!(a.heavy && a.size == 5 && a.about == "x");
        assert_eq!(all[1].picture, "");

        let mut much = entry("a", "a.theme", 5, "");
        much["about"] = format!("One\n\u{7}two {}", "é".repeat(500)).into();
        let about = &list(json!({"format": 1, "themes": [much]}).to_string().as_bytes(), &files).unwrap()[0].about;
        assert!(about.starts_with("One  two é") && about.chars().count() == MAX_ABOUT, "{about}");
        let many: Vec<_> = (0..500).map(|i| entry(&format!("t{i}"), "a.theme", 5, "")).collect();
        let many = list(json!({"format": 1, "themes": many}).to_string().as_bytes(), &files).unwrap();
        assert_eq!(many.len(), MAX_OFFERS);

        let newer = list(br#"{"format": 2, "themes": {}}"#, &files).unwrap_err();
        assert!(newer.to_string().contains("update Nadavoria"), "{newer}");
        for bad in ["", "[]", "{}", r#"{"format": 1}"#, r#"{"format": 0, "themes": []}"#] {
            assert!(list(bad.as_bytes(), &files).is_err(), "{bad}");
            assert!(assets(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_damaged_download_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let installed = d.path().join("installed/papercut-light.theme");
        let server = TestServer::start(|r| match &*r.path {
            "/light" => Resp::new(200, LIGHT),
            "/wayang" => Resp::new(200, WAYANG),
            _ => Resp::new(404, ""),
        });
        let (http, at) = (Http::new(None).unwrap(), |path: &str| format!("{}{path}", server.base));
        let get = |o: &Offer| fetch(&http, d.path(), o, |_| ());

        let mut told = 0.0;
        let p = fetch(&http, d.path(), &offer(&at("/light"), LIGHT), |x| told = x).unwrap();
        assert_eq!((&*p.id, told), ("papercut-light", 1.0));

        // The same theme with another name, so that a wrong write would show.
        fs::write(&installed, "old").unwrap();
        let wrong_sum = Offer { sha256: "0".repeat(64), ..offer(&at("/light"), LIGHT) };
        let too_short = Offer { size: LIGHT.len() as u64 + 1, ..offer(&at("/light"), LIGHT) };
        let too_long = Offer { size: 9, ..offer(&at("/light"), LIGHT) };
        let other_pack = offer(&at("/wayang"), WAYANG);
        let gone = offer(&at("/gone"), LIGHT);
        let longer = Offer { size: LIGHT.len() as u64 - 1, ..offer(&at("/light"), LIGHT) };
        for bad in [&wrong_sum, &too_short, &too_long, &longer] {
            assert_eq!(get(bad).err().unwrap().to_string(), DAMAGED, "{bad:?}");
        }
        for bad in [wrong_sum, too_short, too_long, other_pack, gone] {
            assert!(get(&bad).is_err(), "{bad:?}");
            assert_eq!(fs::read(&installed).unwrap(), b"old");
        }
        assert_eq!(fs::read_dir(d.path().join("installed")).unwrap().count(), 1);
        assert!(server.requests("/light")[0].headers["user-agent"] == "Nadavoria");
    }

    #[test]
    fn an_older_file_is_stale() {
        let d = tempfile::tempdir().unwrap();
        let o = offer("", LIGHT);
        assert!(!stale(d.path(), &o), "not installed");
        pack::install(d.path(), &o.id, LIGHT).unwrap();
        assert!(!stale(d.path(), &o));
        fs::write(d.path().join("installed/papercut-light.theme"), "older").unwrap();
        assert!(stale(d.path(), &o));
    }
}
