# Nadavoria logo

One soft line that starts quiet and swells as it rises: a tone (*nada*) growing into euphoria (*voria*).

![Horizontal logo](png/nadavoria-horizontal-plum.png)

## Which file

| Use | File |
|---|---|
| Wide spaces, headers | `svg/nadavoria-horizontal-*` |
| Square or tall spaces | `svg/nadavoria-stacked-*` |
| The mark alone, 48 px and larger | `svg/nadavoria-symbol-*` |
| The mark alone, below 48 px | `svg/nadavoria-symbol-small-*` |
| The name alone | `svg/nadavoria-wordmark-*` |
| The app | `icons/icon.ico`, `icon.png`, `icon-64.rgba` |

Every logo comes in `plum`, `pink`, `black` and `white`. Use the SVG where you can; `png/` has transparent copies
of all but the small mark. The icon files already use the small cut up to 64 px.

## Colour

| Name | HEX | RGB | CMYK (calculated) | Use |
|---|---|---|---|---|
| Plum | `#34203C` | 52 32 60 | 13 47 0 76 | The logo on light grounds; the icon's tile |
| Sleeve Pink | `#F0B3C4` | 240 179 196 | 0 25 18 6 | The logo on plum or dark grounds |

Plum and pink on each other have a contrast of 8.4:1. Never put the pink logo on white. The CMYK values are
arithmetic, not a press proof: have a printer match them.

## Space and size

- Keep clear space on all sides equal to the width of the line's thick end.
- Smallest sizes: mark 48 px, small mark 16 px, horizontal logo 24 px high, stacked logo 64 px high.

## Do not

- Even out the line's thickness; the swell is the idea.
- Flip, tilt, stretch or outline the mark.
- Add gradients, shadows or a third colour.
- Set the name in another font.

## Rebuild

`python kit.py <folder with the logo-design skill's render_png.py>` writes `svg/`, `png/` and `icons/` (needs Pillow).
`board.json` is the source of `board.html`. `concepts/` holds the earlier rounds and the drawn letters.
