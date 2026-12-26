# Romaji for Japanese lyrics

Asked for by the owner on 2026-12-26: "Make options to romanized lyrics for japanese song". The choices below are
proposals until the owner approves this page.

**Why:** somebody who cannot read Japanese can still sing along.

**What one sees:** when the lyrics are Japanese, a **Romaji** button stands above them, at the left of the timing. On,
each line has its reading in Latin letters under it, smaller:

    沈むように溶けてゆくように
    shizumu you ni tokete yuku you ni

- The button is there only for Japanese lyrics, timed or not. It is off at first, and the choice is kept for all songs.
- The floating window shows the romaji **instead of** the Japanese while it is on, as at its lowest it has room for one line.
- The first time, the app gets a dictionary: 10 MB to download, 47 MB on the disk. The button says "Loading…" meanwhile.
  Without network a message says so, and the button goes off again.
- Words in other scripts stay as they are. Lines without Japanese get no second line.

**How it is spelled:** Hepburn, with long vowels as in kana (`toukyou`), は, へ and を as `wa`, `e` and `o` where they are
particles, `n'` before a vowel or `y`.

**Approaches tried**, with "夜に駆ける" (46 lines) against Apple's own romaji, small and large letters and spaces aside:

| | Lines the same | |
|---|---|---|
| **`lindera` with the IPADIC dictionary** (chosen) | 42, and 99.5 % of the letters | Offline once it has the dictionary; +0.35 MB program, 1.5 MB memory of its own, 5 ms a song |
| `kakasi`, a small library | 19 | 君 becomes `kun`, は stays `ha`, words fall apart |
| Windows' own Japanese reader | none | Works only with Windows' Japanese language installed |
| Apple's romaji, in what Better Lyrics sends | all | The service had 1 of 6 Japanese songs asked for |
| A translation service | not tried | Would send the lyrics to one more company, with no agreed way to ask it |

**Limits:** a kanji has several readings and a singer may use a rare one, so some words will be wrong; names most of all.
Apple's romaji is not used even where there is some, so that all songs read alike. Chinese and Korean are not romanized.

**Not included:** romaji only in the main window, furigana, translations, a choice of spelling.
