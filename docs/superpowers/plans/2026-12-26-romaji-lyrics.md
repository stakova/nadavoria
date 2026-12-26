# Romaji Lyrics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A "Romaji" button that shows Japanese lyrics in Latin letters, too.

**Architecture:** `src/romaji.rs` gets the dictionary once, splits a line into words with `lindera` and spells their readings. `src/ui/mod.rs` has a thread do this for the lyrics that show, and puts the result into the rows that are there already. Both windows read it from the same rows.

**Tech Stack:** Rust 2024, Slint 1.19, `lindera` 7.4.3 (new), its IPADIC dictionary as a download, Windows' own `tar.exe`.

**Spec:** `docs/superpowers/specs/2026-12-26-romaji-lyrics-design.md`

## Global Constraints

- One new dependency: `lindera = { version = "7.4.3", default-features = false, features = ["mmap"] }`. The dictionary is never inside the program or the setup.
- The dictionary comes from `https://github.com/lindera/lindera/releases/download/v7.4.3/lindera-ipadic-7.4.3.zip`, 10,519,913 bytes, SHA-256 `645f711b3e5f17deae814ffe64acbdb333b730122e5c1782d61d9c20eeccbc30`. Crate and dictionary change versions together.
- It is asked for only after somebody switched Romaji on and Japanese lyrics show.
- Off by default. No lyrics are sent anywhere for this. No real lyrics in tests: made-up lines only.
- The release profile has `panic = "abort"`: no lyrics and no half-written dictionary may cause a panic.
- The window never waits: downloading, opening and reading happen on a thread.
- `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings` before each commit; one cargo command at a time, with `-j 2`; no attribution lines in commits.
- Never stop or replace the user's own Nadavoria; test copies run with `NADA_DATA`. Pushing and releasing need the user's yes.

## Review Focus

- The song changes while the last one is still being read: no line gets another song's romaji (Task 2).
- Unpacking is cut off (power, full disk): the next try starts anew, and never opens half a dictionary (Task 1).
- No network at the first use: a message, the button goes off, the lyrics stay (Task 2).
- Chinese lyrics, which are kanji only: no button (Task 1).
- Lines that mix English, numbers and Japanese: the English stays letter for letter (Task 1).

---

### Task 1: Reading Japanese

**Files:**
- Create: `src/romaji.rs`
- Modify: `Cargo.toml`, `src/lib.rs` (`pub mod romaji;`), `src/store.rs`, `src/main.rs`, `tests/live.rs`, `THIRD-PARTY-NOTICES.txt` (by script)

**Interfaces:**
- Consumes: `update::Release { version, page, url, size, sha256 }` and `update::fetch(&Http, &Release, impl FnMut(f32)) -> Result<Vec<u8>>`, which checks size and hash.
- Produces:
  - `Paths::dictionary(&self) -> PathBuf`: `self.cache.with_file_name("ipadic-7.4.3")`
  - `romaji::is_japanese<'a>(lines: impl Iterator<Item = &'a str>) -> bool`
  - `romaji::Reader` (is `Send`), `Reader::open(http: &Http, dir: &Path) -> Result<Reader>`, which fetches when `dir` is missing, and `Reader::read(&self, line: &str) -> String`, empty for a line without kana or kanji

- [ ] **Step 1: Write the failing tests** in `src/romaji.rs`

```rust
#[test]
fn only_japanese_is_japanese() {
    let is = |l: &[&str]| is_japanese(l.iter().copied());
    assert!(is(&["雨が降る", "la la la", "ソラ"]));
    assert!(!is(&["我的天空", "下雨了"]), "Chinese has no kana");
    assert!(!is(&["鮮の每日", "我の家"]), "a lone の is a fashion in Chinese");
    assert!(!is(&["하늘", "sky", ""]));
}

#[test]
fn kana_in_latin_letters() {
    for (kana, want) in [
        ("トウキョウ", "toukyou"), ("スーパー", "suupaa"), ("ズット", "zutto"), ("マッチャ", "matcha"),
        ("コンヤ", "kon'ya"), ("コンナ", "konna"), ("アッ", "a"), ("ヂカヅク", "jikazuku"), ("しゃしん", "shashin"),
        ("ティッシュ", "tisshu"), ("チェロ", "chero"), ("ウィンク", "winku"), ("ファン", "fan"), ("ジェット", "jetto"),
        ("ＡＢ！", "AB!"), ("「ア、イ。」", "\"a,i.\""), ("I love you", "I love you"), ("노래", "노래"),
        ("ー", ""), ("ッ", ""), ("ァ", "a"), ("", ""),
    ] {
        assert_eq!(latin(kana), want, "{kana}");
    }
}

/// surface, part of speech, its kind, base form, reading, how it is spoken
const fn w<'a>(surface: &'a str, pos: &'a str, kind: &'a str, base: &'a str, read: &'a str, said: &'a str) -> Word<'a> {
    Word { surface, pos, kind, base, read, said }
}

#[test]
fn words_and_particles() {
    let line = [
        w("空", "名詞", "一般", "空", "ソラ", "ソラ"), w("は", "助詞", "係助詞", "は", "ハ", "ワ"),
        w("、", "記号", "読点", "、", "、", "、"), w("待っ", "動詞", "自立", "待つ", "マッ", "マッ"),
        w("て", "助詞", "接続助詞", "て", "テ", "テ"), w("い", "動詞", "非自立", "いる", "イ", "イ"),
        w("た", "助動詞", "*", "た", "タ", "タ"), w("baby", "名詞", "一般", "*", "*", "*"),
        w("!", "名詞", "サ変接続", "*", "*", "*"),
    ];
    assert_eq!(join(&line), "sora wa, matte ita baby!");
    let line = [
        w("「", "記号", "括弧開", "「", "「", "「"), w("家", "名詞", "一般", "家", "イエ", "イエ"),
        w("へ", "助詞", "格助詞", "へ", "ヘ", "エ"), w("」", "記号", "括弧閉", "」", "」", "」"),
        w("静か", "名詞", "形容動詞語幹", "静か", "シズカ", "シズカ"), w("だ", "助動詞", "*", "だ", "ダ", "ダ"),
    ];
    assert_eq!(join(&line), "\"ie e\" shizuka da");
}

#[test]
fn half_a_dictionary_is_never_opened() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("dictionary");
    assert!(put(b"no zip", &dir).is_err());
    assert!(!dir.exists());
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0, "nothing is left behind");
}
```

- [ ] **Step 2: Run** `cargo test -j 2 --lib romaji`. Expected: does not compile, as nothing of it exists.

- [ ] **Step 3: Write `is_japanese`, `latin(kana: &str) -> String` and `join(words: &[Word]) -> String`** (both private; `Word<'a>` has the six `&'a str` fields of the test)

`is_japanese`: at least two lines hold a kana (`ぁ..=ゖ`, `ァ..=ヺ`) other than `の`.

`latin` goes through the characters:
1. Full-width `！..=～` become ASCII; `、` `,`; `。` `.`; `「」『』` `"`; `・` and the wide space a space; `〜` `~`; hiragana become katakana.
2. `ッ` doubles the next consonant (`t` before `ch`), and is nothing before a vowel, `n` or the end. `ー` repeats a vowel before it, else is nothing.
3. The small `ャュョァィゥェォ` replace the last vowel: after `shi`, `chi`, `ji` only their vowel remains (`sha`, `che`); `ャュョ` after another `i` keep the `y` (`kya`); `ァィゥェォ` after `fu vu tsu te de to do` give `fa`, `ti`; after a lone `u`, `wi`. Anywhere else they are plain vowels.
4. After an `n` that came from `ン`, a vowel or `y` gets `'` before it.
5. Everything else by the Hepburn table (`shi chi tsu fu ji zu`, `ヂ` `ji`, `ヅ` `zu`, `ヲ` `o`, `ヴ` `vu`); what is not in the table stays as it is.

`join` puts a space before each word, but not
- before `助動詞` whose base is not `だ`, `です` or `じゃん`; before `接続助詞` with the surface `て`, `で`, `ば`, `ちゃ` or `たって`; before the kinds `接尾`; before `動詞`/`非自立` with the base `てる`, `でる`, `ちゃう`, `じゃう`, `とく` or `てく`;
- before a word without letters or digits, unless it opens a bracket (`「『（(`); after a word that opens one, or is `接頭詞`.

A blank word only ends the one before. Kana of words without a space between them are put together first and go through `latin` as one, so that `マッ` + `テ` is `matte`. The kana is `read`, or `surface` where `read` is empty or `*`; where `read` and `said` are of the same length, `ハ` said `ワ` becomes `ワ`, and `ヘ` said `エ` becomes `エ`.

- [ ] **Step 4: Write `put(zip: &[u8], dir: &Path) -> Result<()>`** (private)

Writes the zip to `dir` with the extension `zip`, unpacks it with `%SystemRoot%\System32\tar.exe -xf <zip> -C <dir with the extension new>`, started with `CREATE_NO_WINDOW` as in `src/fallback.rs`, and renames the folder `lindera-ipadic` in there to `dir`. A `new` folder left from before is removed first. In every case the zip and the `new` folder are removed at the end. `tar` failing is `Error::Refused("The dictionary could not be unpacked".into())`.

- [ ] **Step 5: Write `Reader`**

`open`: when `dir` is no folder, `update::fetch` with a `Release` of the constants, then `put`. Then `Segmenter::new(Mode::Normal, load_fs_dictionary(dir)?, None)`. If loading fails, remove `dir`, so that the next try gets it anew, and return `Error::Parse("dictionary")`.

`read`: empty when the line has no kana and no kanji (`一..=龯`, `々`). Else `二人` becomes `ふたり` and `一人` `ひとり`, unless `称` follows, then `segment`, and `join` of the words. In a token's `details()`, 0 is the part of speech, 1 its kind, 6 the base form, 7 the reading, 8 how it is spoken; fewer of them count as empty. An error of `segment` gives an empty string.

- [ ] **Step 6: Run** `cargo test -j 2 --lib romaji`. Expected: 4 passed.

- [ ] **Step 7: Add a live test** to `tests/live.rs`, and romaji to `--lyrics`

```rust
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
        ("only words", ""),
    ] {
        assert_eq!(r.read(line), want);
    }
}
```

In `src/main.rs`, `lyrics` prints `r.read(&l.text)` in a line below each line, indented by 9 spaces, when `is_japanese` says so. It uses `Paths::from_env().dictionary()`.

- [ ] **Step 8: Run** `NADAVORIA_LIVE=1 cargo test -j 2 --test live japanese_is_read` (expected: 1 passed), and `cargo run -- --lyrics YOASOBI 夜に駆ける` with `NADA_DATA` set to a temporary folder (expected: romaji below each line; "futari" for 二人).

- [ ] **Step 9: Run** `python scripts/notices.py`, then the three checks, and commit: `git commit -m "Japanese lyrics can be read in Latin letters"`

---

### Task 2: The button and both windows

**Files:**
- Modify: `src/store.rs`, `src/ui/mod.rs`, `ui/state.slint`, `ui/pages.slint`, `ui/nowplaying.slint`, `ui/floating.slint`
- Modify: `README.md`, `DESIGN.md`, `IMPLEMENTATION_SPEC.md`, `CLAUDE.md`

**Interfaces:**
- Consumes: all that Task 1 produces.
- Produces: `Settings::romaji: bool`; in `ui/state.slint` `WordLine { at, text, roman: string }`, `Words.japanese: bool`, `Words.romaji: bool`, `Words.romaji-loads: bool`, and `Backend.set-romaji(bool)`.

- [ ] **Step 1: Write the failing tests**

In `src/store.rs`, `unknown_and_missing_fields_are_fine` also asserts `!s.romaji`. In `src/ui/mod.rs`:

```rust
#[test]
fn romaji_goes_only_to_the_lines_it_was_read_from() {
    let row = |t: &str| WordLine { text: t.into(), ..WordLine::default() };
    let rows = VecModel::from(vec![row("空"), row(""), row("海")]);
    let read = |t: &str| (t.to_string(), t.to_uppercase() + "!");
    put_romaji(&rows, &HashMap::from([read("空"), read("山")]));
    let roman = |i| rows.row_data(i).unwrap().roman;
    assert_eq!([roman(0), roman(1), roman(2)], ["空!", "", ""]);
    put_romaji(&rows, &HashMap::new());
    assert_eq!(roman(0), "", "switched off");
}
```

- [ ] **Step 2: Run** `cargo test -j 2 --lib romaji`. Expected: does not compile.

- [ ] **Step 3: Write the Rust side**

- `Settings::romaji`, `false` by default.
- `fn put_romaji(rows: &dyn Model<Data = WordLine>, read: &HashMap<String, String>)` sets `roman` of each row by its text, empty where there is none, with `set_row_data` and only where it changes. The rows stay the same, so nothing glides in anew.
- `Ui::reader: Arc<Mutex<Option<Reader>>>`. A second song waits for the lock while the dictionary is on its way, and so never gets it twice.
- `fn romanize(self: &Rc<Self>)`, called at the end of `show_words` and by `on_set_romaji`: sets `Words.japanese` by `is_japanese` of the rows and `Words.romaji` by the setting. Off or not Japanese: `put_romaji` with nothing. Else it takes the rows' texts and `words_of`, sets `romaji-loads` to whether the dictionary's folder is missing, and `spawn`s: lock, `Reader::open` if there is none, read all texts into a map.
- When that is done: `romaji-loads` off. On an error: `log::line`, `player.say(&format!("The Japanese dictionary could not be loaded. {e}"))`, and the setting goes off. Else `put_romaji`, but only while `words_of` is still that song and the setting is on.

- [ ] **Step 4: Write the button** in `ui/pages.slint`

At the right end of the row of `Sides`, left of `Timing` with 8px between, or at its place when lyrics have no times: `Chip { text: Words.romaji-loads ? "Loading…" : "Romaji"; on: Words.romaji; }`, there only on Now playing while `Words.japanese && Words.note == ""`. A click calls `Backend.set-romaji(!Words.romaji)`, but does nothing while it loads. It fades in with `root.enter` like `Timing`.

- [ ] **Step 5: Show it in the lyrics** (`ui/nowplaying.slint`)

- `SungLine`: with `roman` not empty, a second text under the words, in `Theme.font`, weight 600, 0.5 times `root.font`, at least `Theme.small-size`, wrapping at the same width. It has the words' colour, strength and soft copies. The line's height grows by its height, measured at `root.size` like `plain`; both together stay centred in it.
- `WordsView`: the same second text in `Theme.dim`, 2px under its line.
- The accessible label stays the Japanese text.

- [ ] **Step 6: Show it in the floating window** (`ui/floating.slint`)

`says` is `roman` where there is one, else `text`. Nothing else changes: `Sung` fits longer words by itself.

- [ ] **Step 7: Run** `cargo test -j 2`. Expected: all pass.

- [ ] **Step 8: Look at it** in a release build with its own `NADA_DATA`, with pictures of each:
  1. A timed Japanese song at 720px, 1000px and 1400px of width, off and on: the chips, Romaji and Timing do not overlap, and a long line breaks well.
  2. The floating window at 56px and 200px of height.
  3. Lyrics without times; an English song and a Chinese one, which have no button.
  4. Firefly Hollow, and one light theme.
  5. First use with the network cut (proxy `http://127.0.0.1:9` in Settings): the message, the button off, the lyrics still there. Then without the proxy: "Loading…", then romaji.
  6. Skipping to the next song at once after switching it on: no wrong lines.

- [ ] **Step 9: Measure** with `scripts/measure.ps1`, the same song with Romaji off and on. Expected: at most 1 percentage point of one core and 5 MB of private memory more. If it is more, draw the romaji of soft lines once instead of five times.

- [ ] **Step 10: Write it down**
  - `README.md`, Lyrics: what the button does, that some readings are wrong, and the 10 MB; Privacy, GitHub: the dictionary is got there when Romaji is first used.
  - `DESIGN.md`, Lyrics and Floating Lyrics: the second line and its size.
  - `IMPLEMENTATION_SPEC.md` §3.12: the dictionary's address and size, and that `lindera` and it change versions together.
  - `CLAUDE.md`, Layout: `src/romaji.rs`.

- [ ] **Step 11: Run** the three checks and commit: `git commit -m "A button shows Japanese lyrics in Latin letters"`
