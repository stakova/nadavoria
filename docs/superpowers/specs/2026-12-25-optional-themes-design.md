# Optional themes, light themes, and a choice of folder

Agreed with the owner on 2026-12-25. Points marked *(my call)* were filled in by the author and can be overruled.

## Why

The five themes with a picture beside the page cost 3 to 8 % of one core while they play, and stay hard to keep light.
Nadavoria should be light for everybody, and only those who pick a big animation should pay for it. New themes should
not need a new version of the app.

## What people get

1. **Two themes come with the app:** Nadavoria (the default) and Firefly Hollow.
2. **All others are optional.** They live in a repository of their own, `stakova/nadavoria-themes`. Settings → Theme
   lists them under **More themes** with a picture, their size, **Light** or **Heavy**, and Get, Update or Remove.
3. **Five heavy themes stay:** Batik Tulis, Papercut, Blueprint, Night Atlas, Terrarium. They keep the side picture.
4. **Each gets a light sibling:** "Batik Tulis Light" and so on. No side picture. The whole style goes into
   - the **player bar**: rich material, and an ornament that rises over its upper edge;
   - the **progress line**: the same small picture as the heavy one (Papercut's boat);
   - the **background**: a still picture, quiet under words, free and rich in the strip behind the player;
   - the **floating lyrics window**: the same material, framed by its ornament;
   - fonts, corners and colours.
   Nothing moves but the progress line.
5. **Last Train and Wayang** become optional and count as light, if the measurement agrees.
6. **Nobody loses a look:** if the chosen theme is no longer in the app, it is fetched once by itself. Without a
   network the default look shows, a line in Settings says why, and it is tried again at the next start.
7. **The installer asks for the folder.** The default stays `%LOCALAPPDATA%\Programs\Nadavoria`. A folder that this user
   may not write to is refused with a reason, because the installer and updates from inside the app work without an
   administrator. Installing to another folder removes the program from the old one.

## Limits

- **A theme is data, never code.** The painter stays in the app, for all themes.
- A light theme costs at most 1 percentage point of one core more than the default look, in the same measurement *(my call)*.
- The list comes only from the project's own repository, by its number, as updates do. Every download is checked
  against its SHA-256. Files that people put into the themes folder themselves work as before.
- Only the program moves with the installer's choice. Settings stay in `%APPDATA%\Nadavoria`; the folder for music can
  already be chosen in Settings → Storage *(my call: no second mechanism)*.

## Not now

Themes by strangers in the list, searching or rating themes, side pictures for light themes, motion in the floating
window, updating themes by themselves.

## Approaches

- **A file per theme on GitHub's releases** (chosen): found by the repository's number, has checksums and sizes, the
  same road as the app's updates.
- Reading the repository's raw files: simpler to publish, but bound to the account's name, which has changed before.
- Themes as installer components: no store needed, but every theme would need a new version of the app.

## Order

Papercut Light is drawn first and shown to the owner. The other four follow its approval.
