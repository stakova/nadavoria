//! A theme that people install: one file, deflated JSON, with the look and the pictures. It may come from
//! anywhere, so `read` refuses all that the painters could not bear, and they need not look again.

use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use flate2::read::ZlibDecoder;
use serde::{Deserialize, Deserializer, de::Error as _, de::IgnoredAny};
use serde_json::{Map, Value};

use crate::{
    error::{Error, Result},
    store,
    theme::{FOREST, Theme},
    ui::{pixel, scene::Scene},
};

const FORMAT: u32 = 1;
pub(crate) const MAX_FILE: u64 = 4 << 20;
const MAX_JSON: u64 = 16 << 20;
/// So many lists and objects a file may have; the largest of ours has 13 600. An empty shape is three
/// bytes there and most of a kilobyte here.
const MAX_PARTS: usize = 40_000;
/// So deep they may lie in each other; 14 in ours. Each level takes from the stack.
const MAX_DEEP: usize = 32;
const DAMAGED: &str = "This is not a theme, or the file is damaged.";

pub struct Pack {
    pub id: String,
    pub name: String,
    /// Costs more of the processor than others.
    pub heavy: bool,
    pub look: Theme,
    pub art: Art,
}

pub enum Art {
    Drawn(Arc<Scene>),
    Pixel(PixelArt),
}

/// The pictures of a pixel-art theme: each sixteen colours of four bytes, then two pixels to a byte.
#[derive(Deserialize, Default)]
pub struct PixelArt {
    /// 320 x 180, times `fine`.
    #[serde(deserialize_with = "hex")]
    pub scene: Vec<u8>,
    /// 320 wide, or nothing: what goes by, so far from the top.
    #[serde(default, deserialize_with = "hex")]
    pub passing: Vec<u8>,
    #[serde(default)]
    pub passing_y: i32,
    /// 320 x 20, times `fine`: three poses of the walker, the goal, and under them the player's edge.
    #[serde(deserialize_with = "hex")]
    pub sprites: Vec<u8>,
    /// How wide the walker is.
    pub walker: i32,
    pub goal: bool,
    /// Right of all that lies the point of an equalizer's band, 12 x 12.
    #[serde(default)]
    pub knob: bool,
    pub fine: i32,
    #[serde(default)]
    pub lights: Vec<(i32, i32)>,
}

impl PixelArt {
    /// Whether the interface can cut the pictures as it does.
    fn sound(&self) -> bool {
        let size = |rows: i32| 64 + (160 * rows * self.fine * self.fine) as usize;
        let passing = self.passing.len().saturating_sub(64);
        (1..=4).contains(&self.fine)
            && self.scene.len() == size(180)
            && self.sprites.len() == size(20)
            && (1..=(320 - if self.knob { 24 } else { 12 }) / 3).contains(&self.walker)
            && (self.passing.is_empty() || passing > 0 && passing.is_multiple_of(160))
            && (0..=180).contains(&self.passing_y)
            && self.passing_y as usize + passing / 160 <= 180
            && self.lights.len() <= 100
            && self.lights.iter().all(|(x, y)| (0..320).contains(x) && (0..180).contains(y))
    }
}

fn hex<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<u8>, D::Error> {
    let digit = |b: &u8| (*b as char).to_digit(16).map(|n| n as u8);
    let pair = |p: &[u8]| Some(digit(p.first()?)? << 4 | digit(p.get(1)?)?);
    let all = String::deserialize(d)?.as_bytes().chunks(2).map(pair).collect::<Option<_>>();
    all.ok_or_else(|| D::Error::custom("no hexadecimal numbers"))
}

/// All of a theme but its art.
#[derive(Clone)]
pub(crate) struct Cover {
    pub id: String,
    pub name: String,
    pub heavy: bool,
    look: Theme,
}

/// A name for a file, and nothing else.
pub fn is_id(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// A name to show.
pub(crate) fn is_name(s: &str) -> bool {
    s.trim() == s && (1..=60).contains(&s.chars().count()) && !s.contains(char::is_control)
}

fn refused<T>(why: &str) -> Result<T> {
    Err(Error::Refused(why.into()))
}

/// Whether the lists and objects are few enough and not too deep in each other.
fn bearable(json: &[u8]) -> bool {
    let (mut parts, mut deep, mut text, mut escaped) = (0, 0_usize, false, false);
    json.iter().all(|b| {
        match b {
            _ if escaped => escaped = false,
            b'\\' if text => escaped = true,
            b'"' => text = !text,
            b'{' | b'[' if !text => (parts, deep) = (parts + 1, deep + 1),
            b'}' | b']' if !text => deep = deep.saturating_sub(1),
            _ => {}
        }
        parts <= MAX_PARTS && deep <= MAX_DEEP
    })
}

/// What the theme is called and how it looks, and the JSON that holds its art.
fn cover(bytes: &[u8]) -> Result<(Cover, Vec<u8>)> {
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }
    #[derive(Deserialize)]
    struct Head {
        id: String,
        name: String,
        heavy: bool,
        look: Map<String, Value>,
        drawn: Option<IgnoredAny>,
        pixel: Option<IgnoredAny>,
    }
    let mut json = vec![];
    let read = ZlibDecoder::new(bytes).take(MAX_JSON + 1).read_to_end(&mut json);
    if bytes.len() as u64 > MAX_FILE || json.len() as u64 > MAX_JSON {
        return refused("The file is too big for a theme.");
    }
    if read.is_err() || !bearable(&json) {
        return refused(DAMAGED);
    }
    // First, for the rest may be written otherwise there.
    match serde_json::from_slice::<Format>(&json) {
        Ok(f) if f.format == FORMAT => {}
        Ok(f) if f.format > FORMAT => return refused("This theme needs a newer Nadavoria."),
        _ => return refused(DAMAGED),
    }
    let Ok(h) = serde_json::from_slice::<Head>(&json) else { return refused(DAMAGED) };
    if !is_id(&h.id) || h.id == FOREST || !is_name(&h.name) {
        return refused("The theme has no proper name.");
    }
    if h.drawn.is_some() == h.pixel.is_some() {
        return refused(DAMAGED);
    }
    let look = Theme { pixel_art: h.pixel.is_some(), scene: h.id.clone(), ..Theme::read(&h.look).0 };
    Ok((Cover { id: h.id, name: h.name, heavy: h.heavy, look }, json))
}

/// Reads a theme's file, and refuses one that is not wholly sound.
pub fn read(bytes: &[u8]) -> Result<Pack> {
    #[derive(Deserialize)]
    struct Body {
        drawn: Option<Scene>,
        pixel: Option<PixelArt>,
    }
    let (Cover { id, name, heavy, look }, json) = cover(bytes)?;
    let art = match serde_json::from_slice(&json) {
        Ok(Body { drawn: Some(s), .. }) if s.sound() => Art::Drawn(Arc::new(s)),
        Ok(Body { pixel: Some(p), .. }) if p.sound() => Art::Pixel(p),
        _ => return refused("The pictures of this theme are damaged."),
    };
    Ok(Pack { id, name, heavy, look, art })
}

fn folder(themes: &Path) -> PathBuf {
    themes.join("installed")
}

pub(crate) fn file(themes: &Path, id: &str) -> Result<PathBuf> {
    if !is_id(id) {
        return refused("The theme has no proper name.");
    }
    Ok(folder(themes).join(format!("{id}.theme")))
}

/// A bigger file is read only so far that `cover` can tell.
pub(crate) fn bytes(p: &Path) -> Result<Vec<u8>> {
    let mut all = vec![];
    fs::File::open(p)?.take(MAX_FILE + 1).read_to_end(&mut all)?;
    Ok(all)
}

pub fn is_installed(themes: &Path, id: &str) -> bool {
    file(themes, id).is_ok_and(|p| p.is_file())
}

pub(crate) fn size(themes: &Path, id: &str) -> u64 {
    file(themes, id).and_then(|p| Ok(fs::metadata(p)?.len())).unwrap_or(0)
}

pub fn open(themes: &Path, id: &str) -> Result<Pack> {
    let p = read(&bytes(&file(themes, id)?)?)?;
    if p.id == id { Ok(p) } else { refused("The file holds another theme.") }
}

/// The art that a look names by its `scene`: that of an installed theme, or the forest.
pub fn art(themes: &Path, scene: &str) -> Result<Art> {
    if scene == FOREST { Ok(Art::Pixel(pixel::forest())) } else { open(themes, scene).map(|p| p.art) }
}

/// The installed themes by name. What does not read is left out.
pub(crate) fn covers(themes: &Path) -> Vec<Cover> {
    type Known = HashMap<PathBuf, ((SystemTime, u64), Option<Cover>)>;
    // The names are asked for again and again, and to read twelve large files takes too long for that.
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap();
    let known = known.get_or_insert_default();
    let files = fs::read_dir(folder(themes)).into_iter().flatten().flatten();
    let mut all: Vec<Cover> = files
        .filter_map(|f| {
            let p = f.path();
            let id = p.file_name()?.to_str()?.strip_suffix(".theme")?;
            let is = f.metadata().and_then(|m| Ok((m.modified()?, m.len()))).ok()?;
            if known.get(&p).is_none_or(|k| k.0 != is) {
                let cover = bytes(&p).and_then(|b| cover(&b)).ok().map(|c| c.0);
                known.insert(p.clone(), (is, cover.filter(|c| c.id == id)));
            }
            known[&p].1.clone()
        })
        .collect();
    all.sort_by_cached_key(|c| (c.name.to_lowercase(), c.name.clone(), c.id.clone()));
    all
}

/// The id and the name of each installed theme, by name.
pub fn installed(themes: &Path) -> Vec<(String, String)> {
    covers(themes).into_iter().map(|c| (c.id, c.name)).collect()
}

/// How the installed theme of that name looks.
pub fn look(themes: &Path, name: &str) -> Option<Theme> {
    covers(themes).into_iter().find(|c| c.name == name).map(|c| c.look)
}

/// Whether the art of the installed theme of that id is pixel art.
pub fn is_pixel(themes: &Path, id: &str) -> Option<bool> {
    covers(themes).into_iter().find(|c| c.id == id).map(|c| c.look.pixel_art)
}

/// Keeps the theme, in place of an older one. What is wrong changes nothing.
pub fn install(themes: &Path, id: &str, bytes: &[u8]) -> Result<Pack> {
    let p = read(bytes)?;
    if p.id != id {
        return refused("The file holds another theme.");
    }
    store::write(&file(themes, id)?, bytes)?;
    Ok(p)
}

pub fn remove(themes: &Path, id: &str) -> Result<()> {
    Ok(fs::remove_file(file(themes, id)?)?)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use serde_json::{Value, json};

    use super::*;

    const PAPERCUT: &[u8] = include_bytes!("../TESTDATA/themes/papercut.theme");
    const LIGHT: &[u8] = include_bytes!("../TESTDATA/themes/papercut-light.theme");
    const WAYANG: &[u8] = include_bytes!("../TESTDATA/themes/wayang.theme");

    fn deflated(b: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(b).unwrap();
        z.finish().unwrap()
    }

    /// The file with one thing in it changed.
    pub(crate) fn with(file: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut v = serde_json::from_reader(flate2::read::ZlibDecoder::new(file)).unwrap();
        change(&mut v);
        deflated(v.to_string().as_bytes())
    }

    /// A theme whose scene is that shape.
    fn shape(node: Value) -> Vec<u8> {
        with(LIGHT, |v| {
            v["drawn"] = json!({"scene": node, "bar": {}, "panel": null, "clips": [[{"d": "M0 0H9V9Z"}]],
                "gradients": [{"at": [0, 0, 1], "m": [1, 0, 0, 1, 0, 0], "stops": [[0, "#fff"]]}]})
        })
    }

    #[test]
    fn a_theme_file_is_read() {
        let p = read(PAPERCUT).unwrap();
        assert_eq!((&*p.id, &*p.name, p.heavy), ("papercut", "Papercut", true));
        assert_eq!(p.look.accent, [0xa5, 0x32, 0x1f, 255]);
        assert_eq!(p.look.drawn(), Some("papercut"));
        assert!(matches!(p.art, Art::Drawn(_)));
        let p = read(LIGHT).unwrap();
        assert_eq!((&*p.id, p.heavy, p.look.drawn()), ("papercut-light", false, Some("papercut-light")));
        let p = read(WAYANG).unwrap();
        assert!(matches!(p.art, Art::Pixel(PixelArt { fine: 2, walker: 12, goal: true, .. })));
        // Whatever the look says of it, the art is the theme's own; what is wrong there does no harm.
        let own = with(WAYANG, |v| v["look"] = json!({"scene": "../x", "pixel_art": false, "row_height": 9000}));
        let look = read(&own).unwrap().look;
        assert_eq!(look, Theme { scene: "wayang".into(), pixel_art: true, ..Theme::default() });
    }

    #[test]
    fn what_is_wrong_is_refused() {
        let refused = |what: &str, file: &[u8]| match read(file) {
            Err(Error::Refused(why)) => assert!(why.ends_with('.'), "{what}: {why}"),
            Err(e) => panic!("{what}: {e:?}"),
            Ok(_) => panic!("{what} is taken"),
        };
        refused("nothing", b"");
        refused("a half", &PAPERCUT[..PAPERCUT.len() / 2]);
        refused("all but the end", &PAPERCUT[..PAPERCUT.len() - 1]);
        refused("no JSON", &deflated(b"hello"));
        refused("17 MB", &deflated(&vec![b' '; 17 << 20]));
        refused("a big file", &vec![0; 5 << 20]);
        refused("deep", &deflated(&[b'['; 100_000]));
        for (key, bad) in [
            ("format", json!(2)),
            ("id", json!("../x")),
            ("id", json!("")),
            ("id", json!("A b")),
            ("id", json!("a".repeat(41))),
            ("id", json!("forest")),
            ("name", json!(" ")),
            ("name", json!("a\nb")),
            ("look", json!([])),
            ("drawn", Value::Null),
            ("pixel", json!({})),
        ] {
            refused(&format!("{key} {bad}"), &with(PAPERCUT, |v| v[key] = bad));
        }
        for (key, bad) in [
            ("fine", json!(0)),
            ("fine", json!(9)),
            ("walker", json!(-1)),
            ("walker", json!(0)),
            ("walker", json!(103)),
            ("passing", json!("00")),
            ("sprites", json!("zz")),
            ("sprites", json!("0é")),
            ("lights", json!([[320, 0]])),
        ] {
            refused(&format!("{key} {bad}"), &with(WAYANG, |v| v["pixel"][key] = bad));
        }
        let short = with(WAYANG, |v| {
            let s = v["pixel"]["scene"].as_str().unwrap();
            v["pixel"]["scene"] = s[2..].into();
        });
        refused("one byte short", &short);
    }

    #[test]
    fn a_scene_that_could_stop_the_painter_is_refused() {
        assert!(read(&shape(json!({"d": "M0 0H9V9Z", "f": 0, "c": 0}))).is_ok());
        // Brackets in a text do not count.
        let deep = |n| (0..n).fold(json!({}), |n, _| json!({"cap": "\\\"]}]}", "k": [n]}));
        assert!(read(&shape(deep(12))).is_ok());
        for bad in [
            json!({"d": "M0 0H9V9Z", "f": 1}),
            json!({"cap": "square", "d": "M0 0Z", "m": [21230842388_u64, 0, 0, 1, 0, 0], "s": "#fff"}),
            json!({"c": 1}),
            json!({"k": [{"s": {"t": [0, 9], "v": ["#fff", 7]}}]}),
            json!({"o": 1e300}),
            json!({"w": -1}),
            json!({"w": 1e30}),
            json!({"d": "M0 0L1e30 9"}),
            json!({"d": "M0 0A9 9 0 0 0 1e70 0"}),
            json!({"d": "M0 0A99999999 9 0 0 0 9 0"}),
            json!({"m": [1, 0, 0, 1, 1e30, 0]}),
            json!({"m": [9000, 0, 0, 1, 0, 0], "k": [{"m": [9000, 0, 0, 1, 0, 0], "d": "M0 0H9"}]}),
            json!({"dash": [0, 1e-9]}),
            json!({"o": {"t": [], "v": []}}),
            json!({"o": {"t": [0], "v": [1, 0]}}),
            json!({"o": {"t": [5, 5], "v": [1, 0]}}),
            json!({"o": {"t": [9, 5], "v": [1, 0]}}),
            json!({"k": vec![json!({}); 50_000]}),
            deep(16),
        ] {
            let what: String = bad.to_string().chars().take(80).collect();
            assert!(matches!(read(&shape(bad.clone())), Err(Error::Refused(_))), "{what}");
            // Nor in what a light theme has instead.
            for key in ["ground", "float"] {
                let file = with(&shape(json!({})), |v| v["drawn"][key] = bad.clone());
                assert!(matches!(read(&file), Err(Error::Refused(_))), "{key}: {what}");
            }
        }
        // What the window waits for is less work than the rest may be: many shapes that cover all of it, one
        // with long edges, thick lines, or a large clip for each part. Many small ones do not matter.
        let many = |key: &str, node: Value| read(&with(&shape(json!({})), |v| v["drawn"][key] = node));
        let all = json!({"d": "M0 -30H2600V600H0Z", "f": "#ffffff80"});
        let line = format!("M0 0{}", "L2000 500L9 -20".repeat(9000));
        for node in [
            json!({"k": vec![all; 90]}),
            json!({"m": [99, 0, 0, 99, 0, 0], "k": vec![json!({"d": "M0 0V9H30Z", "s": 0, "w": 9}); 50]}),
            json!({"d": line, "f": "#fff"}),
            json!({"d": line, "s": "#fff"}),
        ] {
            assert!(many("ground", node.clone()).is_ok());
            assert!(["bar", "panel", "float"].iter().all(|key| many(key, node.clone()).is_err()));
        }
        let small = json!({"c": 0, "k": vec![json!({"c": 0, "d": "M9 9h9v9Z", "f": "#fff"}); 9]});
        assert!(many("bar", small.clone()).is_ok());
        let clipped = |v: &mut Value| (v["drawn"]["bar"], v["drawn"]["clips"][0][0]["d"]) = (small, line.into());
        assert!(read(&with(&shape(json!({})), clipped)).is_err());
        // Nor may lines be cut into endlessly many pieces, or a pattern be longer than what it cuts.
        let dashed = |d: &str, dash: Vec<f32>| json!({"d": d, "s": "#fff", "w": 3, "dash": dash});
        let long = format!("M0 0{}", "H9000H0".repeat(4));
        let (fine, dust) = (dashed("M0 0H1000", vec![1.0, 1.0]), dashed(&long, vec![0.5, 0.5]));
        for key in ["bar", "panel", "float", "ground", "scene"] {
            assert!(many(key, fine.clone()).is_ok(), "{key}");
            for bad in [dust.clone(), dashed("M0 0H9Z", vec![1.0; 90_000]), json!({"k": vec![fine.clone(); 40]})] {
                assert!(many(key, bad).is_err(), "{key}");
            }
        }
        // An outline on its way is worked out point by point, seen or not.
        let zigzag = |n: usize| format!("M0 0{}", "L9 9L0 9".repeat(n / 2));
        let moving = json!({"d": {"t": [0, 9], "v": [zigzag(90_000), zigzag(90_000)]}});
        assert!(many("bar", json!({"d": zigzag(90_000)})).is_ok() && many("bar", moving).is_err());
        // One line's edges are all in the memory at once, in a clip, too.
        for key in ["bar", "ground", "scene"] {
            assert!(many(key, json!({"d": zigzag(120_000)})).is_err(), "{key}");
        }
        let clip = |v: &mut Value| v["drawn"]["clips"][0][0]["d"] = zigzag(120_000).into();
        assert!(read(&with(&shape(json!({})), clip)).is_err());
        // Each part of a group with a clip takes a copy of that, however small it is.
        let parts = vec![json!({"d": "M9 9h2v2Z", "f": "#fff"}); 13_000];
        assert!(many("float", json!({"k": parts})).is_ok() && many("float", json!({"c": 0, "k": parts})).is_err());
        // What a worker paints may take longer, but not minutes.
        let covers = |n: usize| json!({"k": vec![json!({"d": "M0 0H3840V2160H0Z", "f": "#ffffff80"}); n]});
        for key in ["ground", "scene"] {
            assert!(many(key, covers(90)).is_ok() && many(key, covers(12_000)).is_err(), "{key}");
        }
        // Each pixel looks through the colours of a gradient.
        let stops =
            |n: usize| with(&shape(json!({})), |v| v["drawn"]["gradients"][0]["stops"] = json!(vec![(0, "#fff"); n]));
        assert!(read(&stops(9)).is_ok() && read(&stops(900)).is_err());
        // A clip goes where the shape does that it is for.
        let clipped = |clip: &str, m: Value| {
            with(&shape(json!({"c": 0, "d": "M0 0Z", "m": m, "s": "#fff"})), |v| {
                v["drawn"]["clips"][0][0]["d"] = clip.into()
            })
        };
        assert!(read(&clipped("M0 0L0 -9999Q0 0 -9999 9999", json!([1, 0, 0, 1, 0, 0]))).is_ok());
        assert!(read(&clipped("M0 0L0 -9999Q0 0 -9999 9999", json!([0, 1, 9999, 0, 0, 0]))).is_err());
        assert!(read(&clipped("M0 0L0 -99999Q0 0 -99999 99999", json!([0, 1, 99999, 0, 0, 0]))).is_err());
    }

    #[test]
    fn installing_replaces_and_removing_removes() {
        let d = tempfile::tempdir().unwrap();
        let themes = d.path().join("themes");
        assert!(installed(&themes).is_empty());
        install(&themes, "papercut", PAPERCUT).unwrap();
        install(&themes, "papercut", PAPERCUT).unwrap();
        install(&themes, "wayang", WAYANG).unwrap();
        assert!(install(&themes, "papercut", &PAPERCUT[..9000]).is_err());
        assert!(install(&themes, "papercut", WAYANG).is_err(), "another theme");
        let folder = themes.join("installed");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        assert_eq!(fs::read(folder.join("papercut.theme")).unwrap(), PAPERCUT);
        // Neither a damaged one nor one under a false name is listed or opens.
        fs::write(folder.join("half.theme"), &PAPERCUT[..9000]).unwrap();
        fs::write(folder.join("other.theme"), WAYANG).unwrap();
        let name = |s: &str| s.to_string();
        let both = [(name("papercut"), name("Papercut")), (name("wayang"), name("Wayang"))];
        assert_eq!(installed(&themes), both);
        assert_eq!(open(&themes, "papercut").unwrap().name, "Papercut");
        assert!(open(&themes, "half").is_err() && open(&themes, "other").is_err() && open(&themes, "gone").is_err());
        // Changed since it was listed last.
        fs::write(folder.join("wayang.theme"), with(WAYANG, |v| v["name"] = json!("Shadows"))).unwrap();
        assert_eq!(installed(&themes)[1].1, "Shadows");
        // By a copy that kept the time, too.
        let wayang = folder.join("wayang.theme");
        let when = fs::metadata(&wayang).unwrap().modified().unwrap();
        fs::write(&wayang, WAYANG).unwrap();
        fs::File::options().write(true).open(&wayang).unwrap().set_modified(when).unwrap();
        assert_eq!(installed(&themes)[1].1, "Wayang");

        fs::write(d.path().join("settings.theme"), PAPERCUT).unwrap();
        fs::write(themes.join("settings.theme"), PAPERCUT).unwrap();
        for out in ["../settings", "..\\settings", "../../settings", "C:settings", ""] {
            assert!(remove(&themes, out).is_err() && open(&themes, out).is_err(), "{out}");
        }
        assert!(themes.join("settings.theme").exists() && d.path().join("settings.theme").exists());
        remove(&themes, "papercut").unwrap();
        assert!(!folder.join("papercut.theme").exists());
    }

    /// `cargo test --release listing -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn listing() {
        let d = tempfile::tempdir().unwrap();
        let big = include_bytes!("../TESTDATA/themes/terrarium.theme");
        for i in 0..12 {
            let id = format!("t{i}");
            install(d.path(), &id, &with(big, |v| (v["id"], v["name"]) = (json!(id), json!(id)))).unwrap();
        }
        for what in ["first", "again"] {
            let began = std::time::Instant::now();
            assert_eq!(installed(d.path()).len(), 12);
            println!("{what}: {:?}", began.elapsed());
        }
        let began = std::time::Instant::now();
        read(big).unwrap();
        println!("one read: {:?}", began.elapsed());
    }
}
