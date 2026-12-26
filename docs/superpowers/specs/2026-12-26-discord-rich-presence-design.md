# Discord Rich Presence

Agreed with the owner on 2026-12-26.

**Why:** friends on Discord see what one plays in Nadavoria.

**What the profile shows:** "Listening to Nadavoria", the title (a link to the song on YouTube Music), the artist, the
album, the cover, and the progress. Live streams have no progress. So that others
find the app, the cover carries its logo and there is a "Get Nadavoria" button; both lead to the GitHub page.

**When:** it follows song change and seek within about 4 seconds, since Discord takes 5 updates in 20 seconds. Pause and
stop clear it, as Discord documents no paused state. Quitting or switching it off clears it. Without Discord nothing
happens; while a song plays the app looks for it every 15 seconds.

**Setting:** Settings → Playback → "Show what I play on Discord", off by default, since others see it.

**Approaches:** our own small client of Discord's named pipe (chosen: no dependency, one sleeping thread, nothing at all
while it is off), or the crate `discord-rich-presence` (a dependency for little code).

**Limits:** no port is opened. Discord gets the cover's public address and the song's page, never a media URL. The
application ID is public and in `src/discord.rs`.
