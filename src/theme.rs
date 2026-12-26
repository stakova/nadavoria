//! The look of the app: a JSON file that says as much or as little as its author wants. What it
//! leaves out, or gets wrong, stays as built in.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

use crate::{
    error::{Error, Result},
    pack,
};

pub const BUILT_IN: &str = "Nadavoria";
/// More themes that come with the app, written like anybody's.
const BUNDLED: [(&str, &str); 1] = [("Firefly Hollow", include_str!("../assets/pixel/Firefly Hollow.json"))];
/// Those that came with it up to 0.1.5 and are optional now.
pub const LEFT: [&str; 7] =
    ["Last Train", "Wayang", "Batik Tulis", "Papercut", "Blueprint", "Night Atlas", "Terrarium"];
/// The pixel art that is always there. Any other `scene` is the id of an installed theme.
pub const FOREST: &str = "forest";
const MAX_FILE: u64 = 64 << 10;
/// Characters of a text such as a font's name.
const MAX_TEXT: usize = 100;

/// Red, green, blue, opacity.
pub type Rgba = [u8; 4];

macro_rules! theme {
    ($($(#[$doc:meta])* $field:ident: $kind:ident = $default:expr;)*) => {
        #[derive(Clone, PartialEq, Debug)]
        pub struct Theme { $($(#[$doc])* pub $field: theme!(@type $kind),)* }

        impl Default for Theme {
            fn default() -> Theme { Theme { $($field: theme!(@default $kind $default),)* } }
        }

        impl Theme {
            /// Takes one value of the file; `Err` says what belongs there.
            fn set(&mut self, key: &str, v: &Value) -> std::result::Result<(), String> {
                match key {
                    $(stringify!($field) => self.$field = theme!(@read $kind v $default),)*
                    _ => return Err("is not a setting of themes".into()),
                }
                Ok(())
            }

            /// Every setting with its value, for people to change.
            pub fn to_json(&self) -> String {
                let lines: Vec<String> =
                    vec![$(format!("  \"{}\": {}", stringify!($field), theme!(@write $kind self.$field)),)*];
                format!("{{\n{}\n}}\n", lines.join(",\n"))
            }
        }
    };
    (@type color) => { Rgba };
    (@type text) => { String };
    (@type scene) => { String };
    (@type switch) => { bool };
    (@type number) => { f32 };
    (@default color $d:expr) => { color($d).expect("a built-in colour") };
    (@default text $d:expr) => { $d.into() };
    (@default scene $d:expr) => { $d.into() };
    (@default switch $d:expr) => { $d };
    (@default number $d:expr) => { $d.0 };
    (@read color $v:ident $d:expr) => {
        $v.as_str().and_then(color).ok_or("needs a colour such as \"#ffb454\"")?
    };
    (@read text $v:ident $d:expr) => {
        $v.as_str()
            .map(str::trim)
            .filter(|s| s.chars().count() <= MAX_TEXT)
            .ok_or_else(|| format!("needs a text in quotes, of at most {MAX_TEXT} characters"))?
            .into()
    };
    (@read scene $v:ident $d:expr) => {
        $v.as_str()
            .filter(|s| pack::is_id(s))
            .ok_or("needs \"forest\" or the id of a theme, such as \"papercut\"")?
            .into()
    };
    (@read switch $v:ident $d:expr) => { $v.as_bool().ok_or("needs true or false")? };
    (@read number $v:ident $d:expr) => {{
        let (_, from, to) = $d;
        let n = $v.as_f64().map(|n| n as f32).filter(|n| (from..=to).contains(n));
        n.ok_or_else(|| format!("needs a number from {from} to {to}"))?
    }};
    (@write color $v:expr) => { format!("\"{}\"", hex($v)) };
    (@write text $v:expr) => { Value::from($v.as_str()) };
    (@write scene $v:expr) => { Value::from($v.as_str()) };
    (@write switch $v:expr) => { $v };
    (@write number $v:expr) => { $v };
}

// Numbers: the value, the least and the most.
theme! {
    background: color = "#34203c";
    /// The ground runs from `background` at the top left to this.
    background_end: color = "#170d1c";
    surface: color = "#432b4c";
    raised: color = "#553a5f";
    text: color = "#f8f0f5";
    dim: color = "#c9b2cc";
    accent: color = "#f0b3c4";
    on_accent: color = "#2b0f1c";
    error: color = "#ffb3a1";
    /// Under covers, the player and messages; its opacity is the last two digits.
    shadow: color = "#0000006b";
    /// How much of the cover's colour the window takes on; 0 keeps the colours above.
    cover_tint: number = (1.0, 0.0, 1.0);
    font: text = "Segoe UI Variable Text";
    title_font: text = "Segoe UI Variable Display";
    icon_font: text = "Segoe Fluent Icons";
    text_size: number = (14.0, 11.0, 20.0);
    title_size: number = (34.0, 18.0, 56.0);
    title_weight: number = (700.0, 100.0, 900.0);
    corner_radius: number = (18.0, 0.0, 30.0);
    cover_radius: number = (16.0, 0.0, 30.0);
    row_height: number = (58.0, 44.0, 96.0);
    card_size: number = (168.0, 120.0, 260.0);
    sidebar_width: number = (76.0, 60.0, 260.0);
    /// How soft the lyrics are that are not sung now; 0 keeps them sharp.
    lyrics_blur: number = (1.0, 0.0, 2.0);
    /// 0 stops all motion, 2 takes twice as long.
    motion: number = (1.0, 0.0, 3.0);
    /// A scene behind everything, blocky edges, and somebody who walks along the song.
    pixel_art: switch = false;
    /// Which one: `FOREST`, or the id of the theme that has it.
    scene: scene = FOREST;
}

impl Theme {
    /// The theme whose drawn art it has, if any.
    pub fn drawn(&self) -> Option<&str> {
        Some(&*self.scene).filter(|s| !self.pixel_art && *s != FOREST)
    }

    /// Takes the settings, and says which of them could not be used.
    pub fn read(all: &Map<String, Value>) -> (Theme, Vec<String>) {
        let mut t = Theme::default();
        let notes = all.iter().filter_map(|(k, v)| t.set(k, v).err().map(|why| format!("“{k}” {why}.")));
        let notes = notes.collect();
        (t, notes)
    }

    pub fn colors(&mut self) -> [&mut Rgba; 10] {
        let t = self;
        [
            &mut t.background,
            &mut t.background_end,
            &mut t.surface,
            &mut t.raised,
            &mut t.text,
            &mut t.dim,
            &mut t.accent,
            &mut t.on_accent,
            &mut t.error,
            &mut t.shadow,
        ]
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn color(s: &str) -> Option<Rgba> {
    let h = s.trim().strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        3 => Some([(n >> 8) as u8 * 17, (n >> 4 & 15) as u8 * 17, (n & 15) as u8 * 17, 255]),
        6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255]),
        8 => Some(n.to_be_bytes()),
        _ => None,
    }
}

pub fn hex([r, g, b, a]: Rgba) -> String {
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// Reads a theme, and says what in it could not be used.
pub fn parse(json: &str) -> (Theme, Vec<String>) {
    // Notepad may begin a file with a mark.
    match serde_json::from_str::<Value>(json.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(all)) => Theme::read(&all),
        Ok(_) => (Theme::default(), vec!["The file must begin with { and end with }.".into()]),
        Err(e) => (Theme::default(), vec![format!("Line {}: {e}", e.line())]),
    }
}

fn comes_along(name: &str) -> bool {
    name.is_empty() || name == BUILT_IN || BUNDLED.iter().any(|b| b.0 == name)
}

/// Whether the theme is a file of its own, which can be edited.
pub fn is_file(folder: &Path, name: &str) -> bool {
    !comes_along(name) && pack::installed(folder).iter().all(|p| p.1 != name)
}

/// Whether there is no such theme here: neither in the app, nor installed, nor in the folder.
pub fn missing(name: &str, themes: &Path) -> bool {
    is_file(themes, name) && !file(themes, name).exists()
}

pub fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.json"))
}

/// The themes that come with the app, then the installed ones, then those in the folder, by file name.
pub fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
    let themes = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")));
    let mut names: Vec<String> = themes.filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect();
    let mut installed: Vec<String> = pack::installed(folder).into_iter().map(|p| p.1).collect();
    installed.dedup();
    installed.retain(|n| !comes_along(n));
    names.retain(|n| !comes_along(n) && !installed.contains(n));
    names.sort_by_key(|n| n.to_lowercase());
    BUNDLED.iter().map(|b| b.0.to_string()).chain(installed).chain(names).collect()
}

pub fn load(folder: &Path, name: &str) -> (Theme, Vec<String>) {
    if let Some((_, json)) = BUNDLED.iter().find(|b| b.0 == name) {
        return parse(json);
    }
    if comes_along(name) {
        return (Theme::default(), vec![]);
    }
    if let Some(look) = pack::look(folder, name) {
        return (look, vec![]);
    }
    // A name is a file of this folder, not a way out of it.
    if name.contains(['/', '\\', ':']) {
        return (Theme::default(), vec![]);
    }
    let p = file(folder, name);
    match fs::metadata(&p) {
        Ok(m) if m.len() > MAX_FILE => (Theme::default(), vec!["The file is too big for a theme.".into()]),
        _ => match fs::read_to_string(&p) {
            Ok(json) => {
                let (t, mut notes) = parse(&json);
                if t.scene != FOREST && !pack::is_installed(folder, &t.scene) {
                    notes.push(format!("“scene” needs the theme “{}”. Get it under More themes.", t.scene));
                } else if let Some(pixel) = pack::is_pixel(folder, &t.scene).filter(|p| *p != t.pixel_art) {
                    notes.push(format!("“scene” is “{}”, and that needs “pixel_art” to be {pixel}.", t.scene));
                }
                (t, notes)
            }
            Err(e) => (Theme::default(), vec![format!("The file does not open: {e}")]),
        },
    }
}

/// Writes a new theme that looks like `t`, and gives its name. No file is overwritten.
pub fn create(folder: &Path, t: &Theme) -> Result<String> {
    fs::create_dir_all(folder)?;
    for i in 1..1000 {
        let name = if i == 1 { "My theme".to_string() } else { format!("My theme {i}") };
        match fs::File::create_new(file(folder, &name)) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, t.to_json().as_bytes())?;
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Refused("There are too many themes called “My theme”.".into()))
}

/// When the theme's file changed last.
pub fn changed(folder: &Path, name: &str) -> Option<std::time::SystemTime> {
    fs::metadata(file(folder, name)).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPERCUT: &[u8] = include_bytes!("../TESTDATA/themes/papercut.theme");
    const LIGHT: &[u8] = include_bytes!("../TESTDATA/themes/papercut-light.theme");
    const COME: [&str; 1] = ["Firefly Hollow"];

    #[test]
    fn a_theme_says_only_what_it_changes() {
        let (t, notes) = parse("\u{feff}{\"accent\": \"#0af\", \"row_height\": 72, \"font\": \"Georgia\"}");
        assert_eq!(notes, Vec::<String>::new());
        assert_eq!((t.accent, t.row_height, &*t.font), ([0, 170, 255, 255], 72.0, "Georgia"));
        assert_eq!(t.background, Theme::default().background);
    }

    #[test]
    fn mistakes_are_named_and_the_rest_counts() {
        let (t, notes) = parse(r##"{"accent":"red","row_height":9000,"motion":0,"acent":"#fff","text":"#12345678"}"##);
        assert_eq!((t.accent, t.row_height), (Theme::default().accent, Theme::default().row_height));
        assert_eq!((t.motion, t.text), (0.0, [0x12, 0x34, 0x56, 0x78]));
        for key in ["accent", "row_height", "acent"] {
            assert_eq!(notes.iter().filter(|n| n.contains(&format!("“{key}”"))).count(), 1, "{key}: {notes:?}");
        }
        assert_eq!(notes.len(), 3);
        let (t, notes) = parse(&format!(r#"{{"font": "{}", "title_font": "{}"}}"#, "é".repeat(100), "é".repeat(101)));
        assert_eq!((t.font.chars().count(), &t.title_font), (100, &Theme::default().title_font));
        assert_eq!(notes, ["“title_font” needs a text in quotes, of at most 100 characters."]);
        assert!(parse("{\n\"accent\": }").1[0].starts_with("Line 2"));
        assert_eq!(parse("[]").1.len(), 1);
    }

    #[test]
    fn themes_that_come_with_the_app_have_no_mistakes() {
        for (name, _) in BUNDLED {
            let (t, notes) = load(Path::new("nowhere"), name);
            assert_eq!(notes, Vec::<String>::new(), "{name}");
            assert_ne!(t, Theme::default());
            assert!(!is_file(Path::new("nowhere"), name));
        }
    }

    #[test]
    fn colours_are_hexadecimal() {
        assert_eq!(color("#ffb454"), Some([255, 180, 84, 255]));
        for bad in ["ffb454", "#ffb45", "#+fb454", "", "#ééé"] {
            assert_eq!(color(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_new_theme_holds_everything_and_overwrites_nothing() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("themes");
        assert_eq!(names(&folder), COME);
        let look = Theme { accent: [1, 2, 3, 4], motion: 0.5, ..Theme::default() };
        assert_eq!(create(&folder, &look).unwrap(), "My theme");
        assert_eq!(create(&folder, &Theme::default()).unwrap(), "My theme 2");
        assert_eq!(load(&folder, "My theme"), (look, vec![]));
        std::fs::write(file(&folder, "Firefly Hollow"), "{}").unwrap();
        assert_eq!(names(&folder), [&COME[..], &["My theme", "My theme 2"]].concat());
        assert!(changed(&folder, "My theme").is_some());
    }

    #[test]
    fn a_scene_is_that_of_an_installed_theme() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(file(d.path(), "Mine"), r#"{"scene": "papercut-light"}"#).unwrap();
        let (t, notes) = load(d.path(), "Mine");
        assert_eq!(t.drawn(), Some("papercut-light"));
        assert_eq!(notes, ["“scene” needs the theme “papercut-light”. Get it under More themes."]);
        pack::install(d.path(), "papercut-light", LIGHT).unwrap();
        assert_eq!(load(d.path(), "Mine").1, Vec::<String>::new());
        // Its art is of one kind only.
        std::fs::write(file(d.path(), "Mine"), r#"{"scene": "papercut-light", "pixel_art": true}"#).unwrap();
        assert_eq!(load(d.path(), "Mine").1, ["“scene” is “papercut-light”, and that needs “pixel_art” to be false."]);
        pack::install(d.path(), "wayang", include_bytes!("../TESTDATA/themes/wayang.theme")).unwrap();
        std::fs::write(file(d.path(), "Mine"), r#"{"scene": "wayang"}"#).unwrap();
        assert_eq!(load(d.path(), "Mine").1, ["“scene” is “wayang”, and that needs “pixel_art” to be true."]);
        let (t, notes) = parse(r#"{"scene": "../moon"}"#);
        assert_eq!((&*t.scene, t.drawn(), notes.len()), (FOREST, None, 1));
    }

    #[test]
    fn installed_themes_go_before_files_of_their_name() {
        let d = tempfile::tempdir().unwrap();
        for name in ["Papercut Light", "Mine"] {
            std::fs::write(file(d.path(), name), r##"{"accent": "#fff"}"##).unwrap();
        }
        assert!(is_file(d.path(), "Papercut Light"));
        pack::install(d.path(), "papercut-light", LIGHT).unwrap();
        // One that comes with the app stays as it is.
        let false_name = pack::tests::with(PAPERCUT, |v| v["name"] = COME[0].into());
        pack::install(d.path(), "papercut", &false_name).unwrap();
        assert_eq!(names(d.path()), [&COME[..], &["Papercut Light", "Mine"]].concat());
        assert_eq!(load(d.path(), COME[0]).0.scene, FOREST);
        assert!(!is_file(d.path(), "Papercut Light") && is_file(d.path(), "Mine"));
        let (t, notes) = load(d.path(), "Papercut Light");
        assert_eq!((t.accent, t.drawn(), notes), ([0xa5, 0x32, 0x1f, 255], Some("papercut-light"), vec![]));
        pack::remove(d.path(), "papercut-light").unwrap();
        assert_eq!(load(d.path(), "Papercut Light").0.accent, [255; 4]);
    }

    #[test]
    fn one_that_left_the_app_is_missing_until_it_is_there() {
        let d = tempfile::tempdir().unwrap();
        for name in ["Papercut", "Last Train", "Wayang"] {
            assert!(missing(name, d.path()), "{name}");
        }
        for name in ["", BUILT_IN, "Firefly Hollow"] {
            assert!(!missing(name, d.path()), "{name}");
        }
        pack::install(d.path(), "papercut", PAPERCUT).unwrap();
        assert!(!missing("Papercut", d.path()));
        pack::remove(d.path(), "papercut").unwrap();
        assert!(missing("Papercut", d.path()));
        std::fs::write(file(d.path(), "Papercut"), "{}").unwrap();
        assert!(!missing("Papercut", d.path()));
    }

    #[test]
    fn a_theme_is_a_file_of_its_folder() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("out.json"), r##"{"accent":"#fff"}"##).unwrap();
        let folder = d.path().join("themes");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(load(&folder, "../out").0, Theme::default());
        assert_eq!(load(&folder, "gone").1.len(), 1, "a missing file is told");
        assert_eq!(load(&folder, BUILT_IN), (Theme::default(), vec![]));
    }
}
