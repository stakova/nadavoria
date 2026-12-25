# Optional Themes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Themes become optional downloads from `nadavoria-themes`, the five heavy ones get light siblings, and the installer asks for its folder.

**Architecture:** One theme is one `.theme` file: deflated JSON with the look, and the pictures as data. `src/pack.rs` reads and checks it, `src/shop.rs` finds and fetches it from GitHub's releases, `src/ui/` paints it. A light theme has the same drawing format as a heavy one without `scene`, plus a still `ground` and a `float`.

**Tech Stack:** Rust 2024, Slint 1.19 (software renderer), tiny-skia, flate2, serde_json, BCrypt (SHA-256), Inno Setup 6, Python with Edge for recording.

**Spec:** `docs/superpowers/specs/2026-12-25-optional-themes-design.md`

## Global Constraints

- No new dependency. No local port. Themes are data, never code.
- `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings` before each commit; no attribution lines in commits.
- The release profile has `panic = "abort"`: no theme file may cause a panic, whatever it holds.
- Ids match `[a-z0-9-]{1,40}`. A `.theme` file is at most 4 MB, 16 MB inflated (Terrarium: 0.8 and 3.1 MB). `format` is `1`.
- A light theme costs at most 1 percentage point of one core more than the default look, measured by processor cycles.
- Installed themes lie in `%APPDATA%\Nadavoria\themes\installed\<id>.theme`.
- Never stop or replace the user's own Nadavoria; test copies run with `NADA_DATA`, test installers with `/DTest`.
- **Needs the user's yes at the time:** creating the GitHub repository, pushing, publishing either release.

## Review Focus

- A chosen theme that left the app, started offline: default look, a note, tried again at the next start; the setting is kept (Task 7).
- A cut-off, damaged or hostile `.theme` file: refused with a sentence, never a crash or a file outside the folder (Task 2, 6).
- The theme in use is removed: the window goes to the default look at once (Task 7).
- The window or the floating window is dragged larger, on a scaled screen: no bare edge, no stretched ornament (Task 3).
- Updating over an old installation while choosing another folder: one copy remains, shortcuts and in-app updates point to it (Task 1).

## File Structure

| File | Role |
|---|---|
| `installer/nadavoria.iss` | the folder page, the write check, removal of the old copy |
| `src/pack.rs` (new) | the `.theme` file: read, check, list, remove |
| `src/shop.rs` (new) | the list of themes on GitHub; fetching one |
| `src/theme.rs` | `scene` names a pack; bundled: Firefly Hollow only; names from packs |
| `src/ui/scene.rs` | reads a `Scene` from a pack; paints `ground`, light `panel`, `float` |
| `src/ui/pixel.rs` | the forest built in, other stages from a pack |
| `src/ui/mod.rs`, `ui/*.slint` | hands them to the windows; the shop in Settings |
| `src/main.rs` | `--check-theme <file>...` |
| `TESTDATA/themes/` | `papercut.theme`, `papercut-light.theme`, `wayang.theme` for tests |
| `../nadavoria-themes/` (new repository) | sources, recorder, `build.py`, README, LICENSE (GPL-3.0) |

---

### Task 1: The installer asks for the folder

**Files:** Modify `installer/nadavoria.iss`, `README.md` (Install section). Create `scripts/test-installer.ps1`.

**Produces:** ISCC switch `/DTest`, which changes AppId, AppName, shortcut names, default folder and AppMutex to "Nadavoria Test", and the output to `nadavoria-test-setup.exe`.

- [ ] **Step 1: Write `scripts/test-installer.ps1`** (`-Exe <path>`; under a minute). It builds with `/DTest`, runs the setup with `/VERYSILENT /SUPPRESSMSGBOXES /DIR=...` and throws unless:
  1. after installing to `target\try\a b`, `nadavoria.exe` is there and the key's `InstallLocation` names it (the space is on purpose);
  2. a second run without `/DIR` stays in `a b`;
  3. a run with `/DIR=target\try\c` leaves `c\nadavoria.exe`, no `a b` folder, and a Start menu shortcut to `c`;
  4. a file `mine.txt` put into the old folder before a move survives it;
  5. the uninstaller leaves no key, no shortcut and no program.
- [ ] **Step 2: Run it.** Expected: it fails, for `/DTest` does not exist.
- [ ] **Step 3: Change the installer.**
  - `DisableDirPage=no`; `UsePreviousAppDir` stays at its default, so updates offer the folder in use.
  - `[Code]`: `InitializeWizard` keeps the previous folder from the uninstall key's `InstallLocation`.
  - `NextButtonClick(wpSelectDir)`: make the folder and a file in it, then remove what was made. On failure stay on the page and say: `Nadavoria cannot write to this folder. Choose one of your own, such as D:\Nadavoria. Program Files needs an administrator, and updates from inside the app would fail there.`
  - `CurStepChanged(ssPostInstall)`: if the previous folder is another one and holds `nadavoria.exe`, delete exactly `nadavoria.exe`, `nadavoria.old.exe`, `LICENSE`, `THIRD-PARTY-NOTICES.txt`, `unins000.exe`, `unins000.dat` there, then `RemoveDir` (which only removes an empty folder).
- [ ] **Step 4: Run it again.** Expected: `All 5 checks passed.`
- [ ] **Step 5: By hand,** open the test setup, choose `C:\Program Files\Nadavoria`: the message shows and the page stays. Choose a folder on `D:`: it installs. Uninstall.
- [ ] **Step 6: README:** the setup asks where to install; settings stay in `%APPDATA%`; music has its own folder in Settings → Storage. Commit `The installer asks for the folder`.

### Task 2: One file holds a theme

**Files:** Create `src/pack.rs`, `TESTDATA/themes/*.theme`, `scripts/pack.py`. Modify `src/lib.rs`, `src/theme.rs`, `src/ui/scene.rs`, `src/ui/pixel.rs`, `src/ui/mod.rs`.

**Produces:**
```rust
// src/pack.rs
pub struct Pack { pub id: String, pub name: String, pub heavy: bool, pub look: Theme, pub art: Art }
pub enum Art { Drawn(Arc<Scene>), Pixel(PixelArt) }
/// Raw as in today's .px files; Scene and Stage are built from it on the window's thread.
pub struct PixelArt { pub scene: Vec<u8>, pub passing: Vec<u8>, pub passing_y: i32, pub sprites: Vec<u8>,
                      pub walker: i32, pub goal: bool, pub fine: i32, pub lights: Vec<(i32, i32)> }
pub fn read(bytes: &[u8]) -> Result<Pack>;                    // checks everything
pub fn open(themes: &Path, id: &str) -> Result<Pack>;
pub fn installed(themes: &Path) -> Vec<(String, String)>;     // (id, name), by name
pub fn install(themes: &Path, id: &str, bytes: &[u8]) -> Result<Pack>; // reads first, then a new file and a rename
pub fn remove(themes: &Path, id: &str) -> Result<()>;
// src/theme.rs: `scene` is an id or "forest"; art is found by it
pub fn drawn(&self) -> Option<&str>   // no pixel_art, and not "forest"
```
File: `{"format":1,"id":"papercut","name":"Papercut","heavy":true,"look":{…theme settings…},"drawn":{…today's .scene JSON…}}`, or `"pixel":{…}` with its pictures in hexadecimal, zlib-deflated.

- [ ] **Step 1: Write `scripts/pack.py <look.json> <id> <name> <art> <out>`** and make the three fixtures from today's files. (`papercut-light` starts as `papercut` without `scene`; Task 4 replaces it.)
- [ ] **Step 2: Write the failing tests** in `src/pack.rs`:
  - `a_theme_file_is_read`: Papercut gives id, name, heavy, `look.accent == [0xa5,0x32,0x1f,255]`, `Art::Drawn`; Wayang `Art::Pixel` with `fine == 2`.
  - `what_is_wrong_is_refused`: each is an `Err`: empty; cut at half; `format: 2`; ids `"../x"`, `""`, `"A b"`; neither art; both; 17 MB of spaces deflated; pixel art whose `scene` is one byte short, `fine: 0`, `walker: -1`; an unknown gradient index or a non-finite number paints nothing and does not panic.
  - `installing_replaces_and_removing_removes`: installed twice, one file; damaged bytes leave the good file; `remove(.., "../settings")` is an `Err`.
- [ ] **Step 3: Run** `cargo test pack`. Expected: does not compile.
- [ ] **Step 4: Implement.** Read through `take(16 MB + 1)`. `Scene` stays private to its fields and is read by serde as part of the pack; `Scene::load(name)` goes. `pixel::stage` takes `&PixelArt`; the forest is a built-in `PixelArt`.
- [ ] **Step 5: Let `theme::load`/`names` know packs,** by display name, before files of the same name. An own `.json` with `"scene": "papercut"` uses the installed pack; without it the note reads `“scene” needs the theme “papercut”. Get it under More themes.` For now the eight stay bundled as well, so every commit runs.
- [ ] **Step 6: Point the scene tests at the fixtures** (`going_on_looks_like_painting_all_of_it`, `a_scene_fills_every_window_and_leaves_the_words_quiet`, the pixel size test).
- [ ] **Step 7: All checks, then commit** `A theme is one file`.

### Task 3: The painter knows light themes

**Files:** Modify `src/ui/scene.rs`, `src/ui/mod.rs`, `src/main.rs`, `ui/theme.slint`, `ui/app.slint`, `ui/playbar.slint`, `ui/floating.slint`, `ui/state.slint`, `ui/tracklist.slint`.

**Produces:** `Scene { scene: Option<Node>, bar, panel, ground: Option<Node>, float: Option<Node>, clips, gradients }` and:
```rust
pub fn light(&self) -> bool                                              // has no `scene`
pub fn ground(&self, view: &View, color: Rgba) -> SharedPixelBuffer<Rgb8Pixel>
pub fn panel(&self, width: u32, height: u32, radius: f32, scale: f32, over: f32) -> Image
pub fn float(&self, width: u32, height: u32, scale: f32, color: Rgba) -> Image
/// What is wrong with a theme for people to read; empty when all is well.
pub fn faults(p: &Pack) -> Vec<String>
```
Rules for the drawings, one unit being one pixel at 100 %:
- `ground`: 3840 x 2160, its lower right corner on the window's; more window than that shows `background`.
- `panel`: 2600 wide, left half from the left, right half from the right. `y` from -24 to 88; what is over 0 rises above the player.
- `float`: 1200 x 600, halves as in `panel`, its lower edge on the window's.

- [ ] **Step 1: Write the failing tests** with a small scene made in the test:
  - `a_light_ground_reaches_every_edge`: at 760 x 700, 1344 x 892 and 3840 x 2160 with scales 1.0 and 1.5, a frame drawn on the box's right and lower edge lies on the window's last pixels.
  - `an_ornament_keeps_its_size`: a 10-unit mark at the left end of `panel` and `float` is 10 px wide at widths 320, 700 and 2600, and 15 px at scale 1.5.
  - `a_quiet_ground_passes_and_a_loud_one_is_named`: `faults` is empty for the fixture; a white block under the words, and one in the floating window's middle, each give one fault.
- [ ] **Step 2: Run** `cargo test scene`. Expected: does not compile.
- [ ] **Step 3: Implement.** `faults` checks, at the sizes of the present quietness test: above the player's strip (`View.above`) every pixel lies within 40 of `background` in each colour; in the floating window at 320 x 56, 380 x 150 and 700 x 300, all but 12 px at the edges has 4.5:1 to `text`; `text` and `dim` have 4.5:1 to `background` and `surface`.
- [ ] **Step 4: Wire the window.** `Theme.light: bool`. The column is 0 when light. `paint()` makes a light ground once per theme and `View`, off the window's thread, and sets it as the only tile; `keep_pace()` never starts its clock for it. The player's `Image` begins 24 px higher when light.
- [ ] **Step 5: Wire the floating window.** `in property <image> float-art` in `Theme`, `callback sized(length, length)` in `Floating`; Rust paints on `sized`, on a change of theme and of the scale factor. Without art it looks as today.
- [ ] **Step 6: Add `nadavoria --check-theme <file>...`:** prints `<name>: fine` or its faults, and ends with 0 or 1.
- [ ] **Step 7: Look at it** with the fixture in a copy with `NADA_DATA`: main window at 760 x 700, 1344 x 892 and maximised; floating window low and high; Default, Firefly Hollow and heavy Papercut unchanged. All checks, commit `Light themes: a still ground, a rich player, a dressed floating window`.

### Task 4: Papercut Light, then the owner decides

**Files:** Create `../nadavoria-themes/` with `git init`: `tools/` (`stage.html`, `record.py` from `assets/scenes`), `themes/papercut-light/{look.json,draw.js,about.txt}`. Replace the fixture.

`scripts/pack.py` moves there and becomes part of `build.py`.

**Produces:** `python tools/build.py <id>...` → `out/<id>.theme` and `out/<id>.jpg` (640 x 640, quality 82: player bar over ground, with the floating window), then runs `--check-theme` on it with the program that `NADAVORIA_EXE` names. `draw.js` gives `ground(g)`, `panel(g)`, `bar(g,w)`, `float(g)`.

- [ ] **Step 1: Let `stage.html` record and picture** the four drawings without `scene`. Recording today's `papercut.js` must still give the same bytes as `papercut.scene`.
- [ ] **Step 2: Draw it.** Player: cut paper in three layers with white cut edges and soft shadows, waves that rise over the upper edge towards both ends, the boat on the progress line. Ground: large, barely visible sheets; behind the player a full sea with hills, pines and the lighthouse. Floating window: a paper frame with waves at its foot and clouds at its upper corners. Colours and fonts from today's `Papercut.json`; `corner_radius` 18, `cover_radius` 12.
- [ ] **Step 3: Build.** Expected: `Papercut Light: fine`, a file under 60 KB.
- [ ] **Step 4: Measure** 10 s at five places of a song, by processor cycles, in turn with the default look. Expected: at most 1 point more. If it is more, simplify `bar` first.
- [ ] **Step 5: Commit there, then show the owner** the main and floating window, running. **Stop until they approve or say what to change.**

### Task 5: The other four light themes, and the move

**Files:** `../nadavoria-themes/themes/<id>/` for all twelve; `tools/{train.py,wayang.py}`; `README.md`, `LICENSE`, `.gitignore` (`out/`).

**Produces:** ids `batik`, `papercut`, `blueprint`, `atlas`, `terrarium`, each also with `-light`; `train`, `wayang`. `python tools/build.py` builds all and writes `out/index.json`:
`{"format":1,"themes":[{"id","name","about","heavy","file":"<id>.theme","size","sha256","picture":"<id>.jpg"}]}`, light ones first, then by name.

| Theme | Player bar | Ground | Floating window | Corners |
|---|---|---|---|---|
| Batik Tulis Light | cloth with a parang border over the edge, wax cracks | faint kawung, a full tumpal border behind the player | a hemmed cloth, tumpal at the foot | 6 |
| Blueprint Light | a title block: ruled lines, dimension marks and ticks over the edge | a fine grid, a drawn elevation behind the player | a sheet with border, corner marks and scale bar | 2 |
| Night Atlas Light | a chart's rim with degrees, constellations at both ends | faint star lines, a horizon with graduated arc behind the player | a chart's round-cornered frame with stars | 20 |
| Terrarium Light | glass with a light edge, moss and ferns rising over it | faint leaves, soil layers and roots behind the player | a jar: glass edge, moss at the foot | 26 |

- [ ] **Step 1: Copy the seven present themes** with their sources; build. Their drawings must equal today's files byte for byte after inflating.
- [ ] **Step 2: Draw the four,** one commit each; every one passes `--check-theme` and the measurement of Task 4.
- [ ] **Step 3: Measure Last Train and Wayang.** Within the limit: `heavy: false`. Else `true`, and say so.
- [ ] **Step 4: README** with a picture of each, how to make one, the rules of Task 3, and the licence. Commit.
- [ ] **Step 5: Show the owner all five light themes** before anything goes out.

### Task 6: The shop

**Files:** Create `src/shop.rs`. Modify `src/update.rs` (`sha256` becomes `pub(crate)`), `src/lib.rs`.

**Produces:**
```rust
pub struct Offer { pub id: String, pub name: String, pub about: String, pub heavy: bool,
                   pub size: u64, pub picture: String, url: String, sha256: String }
pub fn offers(http: &Http) -> Result<Vec<Offer>>;
pub fn fetch(http: &Http, themes: &Path, o: &Offer, progress: impl FnMut(f32)) -> Result<Pack>;
pub fn stale(themes: &Path, o: &Offer) -> bool;   // installed, with other bytes
```
- [ ] **Step 1: With the user's yes,** create the public repository `stakova/nadavoria-themes`, push it, and make its release with `out/*`. Put its number into `const SHOP: &str = "https://api.github.com/repositories/<number>/releases/latest";`.
- [ ] **Step 2: Write the failing tests** (`testserver`):
  - `the_list_names_what_can_be_had`: `index.json` joined with the release's assets; an entry without an asset, with a bad id, a size over 4 MB, or an address not beginning with `https://github.com/` is left out, the rest stays; `format: 2` is an `Err` that asks to update Nadavoria.
  - `a_damaged_download_changes_nothing`: wrong checksum → `Err`, and the installed file keeps its bytes; the same for a pack whose `id` is not the offer's.
  - `an_older_file_is_stale`.
- [ ] **Step 3: Implement,** with `http.get`, `http.download` and the headers of `update::newer`. Nothing about the user or the app's settings is sent.
- [ ] **Step 4:** Add `the_shop_answers` to `tests/live.rs`: twelve offers, and `papercut-light` can be fetched and read. All checks with the live suite, commit `Themes can be fetched`.

### Task 7: More themes in Settings; the app lets go of seven

**Files:** Modify `ui/settings.slint`, `ui/state.slint`, `src/ui/mod.rs`, `src/theme.rs`, `src/ui/scene.rs`, `src/ui/pixel.rs`. Delete `assets/scenes/`, `assets/pixel/{Last Train.json,Wayang.json,train*,wayang*}`.

**Consumes:** Tasks 2 and 6. **Produces:** `Backend.get-theme(id)`, `Backend.remove-theme(id)`, `Prefs.offers: [Offer]`, `Prefs.offers-note`, `fn missing(name: &str, themes: &Path) -> bool` in `src/theme.rs`.

- [ ] **Step 1: Write the failing tests** in `src/theme.rs`: `names` of an empty folder is `["Firefly Hollow"]`; `missing("Papercut", empty)` is true; false once the pack is there, for `""`, `"Nadavoria"`, `"Firefly Hollow"`, and for an own file `Papercut.json`.
- [ ] **Step 2: Remove the seven** from `BUNDLED`, `PIXEL`, `DRAWN` and the `include_bytes!`.
- [ ] **Step 3: The list.** Asked for when Settings opens, once a session, and again with Retry. Each row: picture (`Backend.cover`), name, about, `Light · 45 KB` or `Heavy · 760 KB · up to 8 % of a processor core`, and one button: Get, `Getting… 40 %`, Update, or Remove. Get also puts the theme on. Remove of the theme in use puts on the default one first. No network: `The themes could not be listed. Check your connection.` and Retry; installed themes stay usable.
- [ ] **Step 4: The one-time fetch.** At the start, if `missing(settings.theme)`: ask the shop for that name and fetch it, then `dress()`. The setting is not changed on failure; the theme note says `“Papercut” is now an optional theme and could not be fetched. It is tried again at the next start.` A name that the shop does not have keeps today's note.
- [ ] **Step 5: Try it** in copies with `NADA_DATA`: a 0.1.5 settings file with Papercut, online and with the proxy set to `http://127.0.0.1:9`; get, switch, remove in use, update from an altered file; keyboard only; reduced motion.
- [ ] **Step 6: All checks, commit** `Themes are optional but for two`.

### Task 8: Papers, measurement, release

**Files:** `README.md`, `DESIGN.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `scripts/notices.py` if a notice names a moved file, `Cargo.toml` (0.2.0).

- [ ] **Step 1: Papers.** README: two themes built in, the rest from Settings, the numbers for light and heavy; DESIGN.md: "Light themes" with the rules of Task 3; CLAUDE.md and CONTRIBUTING.md: the new layout and `--check-theme`.
- [ ] **Step 2: Measure** all twelve themes and the default as in Task 4, and memory; put the numbers into both READMEs.
- [ ] **Step 3: A review** of the whole branch by a fresh reviewer; fix what is real.
- [ ] **Step 4: Build with `scripts/release.ps1`,** run `scripts/test-installer.ps1` with that program, and update a copy of 0.1.5 with Papercut chosen to it.
- [ ] **Step 5: With the user's yes,** merge into `master`, push, release 0.2.0. The themes' release must be public first.
