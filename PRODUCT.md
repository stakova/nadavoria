# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

<!-- Closest allowed value. In fact a native Windows 11 desktop app drawn with Slint (Rust); no HTML or CSS; a webview only for the sign-in window, in a process of its own. -->

## Users

People who listen to YouTube Music on a Windows PC. Both situations count equally (confirmed): music left running while they work, opened briefly to pick something; and sitting down to listen, with cover art and lyrics in view.

## Product Purpose

Plays YouTube Music from a small native program. Search, albums, artists, playlists, podcasts, queue, lyrics, downloads and offline playing, live streams, and optionally the user's own library and history.

## Positioning

A full player in one native process: about 25 MB of memory while playing, and under 1 % of one core with the window hidden, measured. No browser inside.

## Operating Context

Runs in the tray, obeys media keys and Windows' media flyout, and is fully usable from the keyboard. Windows from 720 x 480 up.

## Capabilities and Constraints

- Slint 1.19 with its software renderer. Memory while playing stays at or under 60 MB (confirmed); CPU may rise only while something moves.
- Plays without an account. Signing in is optional, on Google's page in a window of its own, or by pasting a cookie.
- Every style must be customisable, so that any user can bring their own style and apply it (confirmed).
- Undecided: sharing or browsing other people's themes inside the app.

## Brand Commitments

- The name Nadavoria.
- Dark appearance by default (confirmed). The accent colour, icon and sidebar were offered as things to keep and were not chosen.
- Clean and minimal, amazing, with smooth transitions in every part of the app (the user's words).

## Evidence on Hand

Real cover art, titles and lyrics come from YouTube Music and LRCLIB at run time. There are no testimonials, user numbers or press.

## Product Principles

1. The music's own material (cover, title, words) leads; the interface steps back.
2. Light on the machine is a feature: nothing moves or draws without a reason.
3. The look belongs to the user.
4. Everything works from the keyboard.

## Accessibility & Inclusion

Keyboard use and screen reader names exist throughout and must be kept. Windows' "Animation effects" setting should be respected.
