"""Draws the art of the theme Firefly Hollow: `python draw.py [preview folder]`.

pixel.ttf   letters and the app's icons, every pixel a square
hollow.px  the forest, 320 x 180
sprites.px the sprout (12 x 12: two steps, asleep) and, from row 12, the grass; 320 x 20

A .px is 16 colours of 4 bytes (RGBA), then two pixels to a byte, the left one high.
"""
import math, random, sys, unicodedata
from pathlib import Path

HERE = Path(__file__).parent

# ---------------------------------------------------------------- letters: 7 rows, then 2 below the line
LETTERS = """
A .##.|#..#|#..#|####|#..#|#..#|#..#
B ###.|#..#|#..#|###.|#..#|#..#|###.
C .###|#...|#...|#...|#...|#...|.###
D ###.|#..#|#..#|#..#|#..#|#..#|###.
E ####|#...|#...|###.|#...|#...|####
F ####|#...|#...|###.|#...|#...|#...
G .###|#...|#...|#.##|#..#|#..#|.###
H #..#|#..#|#..#|####|#..#|#..#|#..#
I ###|.#.|.#.|.#.|.#.|.#.|###
J ..##|...#|...#|...#|...#|#..#|.##.
K #..#|#..#|#.#.|##..|#.#.|#..#|#..#
L #...|#...|#...|#...|#...|#...|####
M #...#|##.##|#.#.#|#.#.#|#...#|#...#|#...#
N #...#|##..#|#.#.#|#..##|#...#|#...#|#...#
O .##.|#..#|#..#|#..#|#..#|#..#|.##.
P ###.|#..#|#..#|###.|#...|#...|#...
Q .##.|#..#|#..#|#..#|#..#|#.#.|.#.#
R ###.|#..#|#..#|###.|#.#.|#..#|#..#
S .###|#...|#...|.##.|...#|...#|###.
T #####|..#..|..#..|..#..|..#..|..#..|..#..
U #..#|#..#|#..#|#..#|#..#|#..#|.##.
V #...#|#...#|#...#|#...#|.#.#.|.#.#.|..#..
W #...#|#...#|#...#|#.#.#|#.#.#|##.##|#...#
X #...#|#...#|.#.#.|..#..|.#.#.|#...#|#...#
Y #...#|#...#|.#.#.|..#..|..#..|..#..|..#..
Z ####|...#|..#.|.##.|.#..|#...|####
a ....|....|.##.|...#|.###|#..#|.###
b #...|#...|###.|#..#|#..#|#..#|###.
c ...|...|.##|#..|#..|#..|.##
d ...#|...#|.###|#..#|#..#|#..#|.###
e ....|....|.##.|#..#|####|#...|.###
f .##|#..|###|#..|#..|#..|#..
g ....|....|.###|#..#|#..#|#..#|.###|...#|.##.
h #...|#...|###.|#..#|#..#|#..#|#..#
i #|.|#|#|#|#|#
j .#|..|.#|.#|.#|.#|.#|.#|#.
k #...|#...|#..#|#.#.|##..|#.#.|#..#
l #.|#.|#.|#.|#.|#.|.#
m .....|.....|####.|#.#.#|#.#.#|#.#.#|#.#.#
n ....|....|###.|#..#|#..#|#..#|#..#
o ....|....|.##.|#..#|#..#|#..#|.##.
p ....|....|###.|#..#|#..#|#..#|###.|#...|#...
q ....|....|.###|#..#|#..#|#..#|.###|...#|...#
r ...|...|#.#|##.|#..|#..|#..
s ....|....|.###|#...|.##.|...#|###.
t #..|#..|###|#..|#..|#..|.##
u ....|....|#..#|#..#|#..#|#..#|.###
v .....|.....|#...#|#...#|.#.#.|.#.#.|..#..
w .....|.....|#.#.#|#.#.#|#.#.#|#.#.#|.#.#.
x ....|....|#..#|#..#|.##.|#..#|#..#
y ....|....|#..#|#..#|#..#|#..#|.###|...#|.##.
z ....|....|####|...#|.##.|#...|####
0 .##.|#..#|#.##|##.#|#..#|#..#|.##.
1 .#.|##.|.#.|.#.|.#.|.#.|###
2 .##.|#..#|...#|..#.|.#..|#...|####
3 ###.|...#|...#|.##.|...#|...#|###.
4 #..#|#..#|#..#|####|...#|...#|...#
5 ####|#...|###.|...#|...#|...#|###.
6 .##.|#...|###.|#..#|#..#|#..#|.##.
7 ####|...#|...#|..#.|..#.|.#..|.#..
8 .##.|#..#|#..#|.##.|#..#|#..#|.##.
9 .##.|#..#|#..#|.###|...#|...#|.##.
! #|#|#|#|#|.|#
" #.#|#.#|...|...|...|...|...
# .#.#.|.#.#.|#####|.#.#.|#####|.#.#.|.#.#.
$ .#.|###|#..|###|..#|###|.#.
% #...#|#..#.|...#.|..#..|.#...|.#..#|#...#
& .##..|#..#.|#.#..|.#...|#.#.#|#..#.|.##.#
' #|#|.|.|.|.|.
( .#|#.|#.|#.|#.|#.|.#
) #.|.#|.#|.#|.#|.#|#.
* ...|#.#|.#.|#.#|...|...|...
+ .....|..#..|..#..|#####|..#..|..#..|.....
, ..|..|..|..|..|.#|.#|#.
- ...|...|...|###|...|...|...
. .|.|.|.|.|.|#
/ ..#|..#|..#|.#.|#..|#..|#..
: .|.|#|.|.|.|#
; ..|..|.#|..|..|.#|.#|#.
< ...|..#|.#.|#..|.#.|..#|...
= ...|...|###|...|###|...|...
> ...|#..|.#.|..#|.#.|#..|...
? .##.|#..#|...#|..#.|.#..|....|.#..
@ .###.|#...#|#.###|#.#.#|#.###|#....|.###.
[ ##|#.|#.|#.|#.|#.|##
\\ #..|#..|#..|.#.|..#|..#|..#
] ##|.#|.#|.#|.#|.#|##
^ .#.|#.#|...|...|...|...|...
_ ....|....|....|....|....|....|....|####
` #.|.#|..|..|..|..|..
{ .##|.#.|.#.|#..|.#.|.#.|.##
| #|#|#|#|#|#|#
} ##.|.#.|.#.|..#|.#.|.#.|##.
~ .....|.....|.#..#|#.##.|.....|.....|.....
‘ .#|#.|..|..|..|..|..
’ .#|#.|..|..|..|..|..
“ .#.#|#.#.|....|....|....|....|....
” .#.#|#.#.|....|....|....|....|....
– ....|....|....|####|....|....|....
— ......|......|......|######|......|......|......
− ....|....|....|####|....|....|....
… .....|.....|.....|.....|.....|.....|#.#.#
· .|.|.|#|.|.|.
• ..|..|##|##|..|..|..
♪ ..##.|..#.#|..#..|..#..|###..|###..|.#...
¡ #|.|#|#|#|#|#
¿ ..#.|....|..#.|.#..|#...|#..#|.##.
ß .##.|#..#|#..#|#.#.|#..#|#..#|#.#.
æ .....|.....|##.#.|..#.#|.####|#.#..|.####
Æ .####|#.#..|#.#..|#####|#.#..|#.#..|#.###
ø .....|.....|.###.|#..##|#.#.#|##..#|.###.
Ø .###.|#..##|#.#.#|#.#.#|#.#.#|##..#|.###.
ı #|#|#|#|#
ł .#.|.#.|.##|.#.|##.|.#.|.#.
© .###.|#...#|#.##.|#.#..|#.##.|#...#|.###.
° .#.|#.#|.#.|...|...|...|...
« .....|.....|.#..#|#..#.|.#..#|.....|.....
» .....|.....|#..#.|.#..#|#..#.|.....|.....
"""
# Above a letter, one row free below them.
MARKS = {
    0x300: ["#..", ".#."], 0x301: [".#.", "#.."], 0x302: [".#.", "#.#"], 0x303: [".#.#", "#.#."],
    0x308: ["...", "#.#"], 0x30A: [".#.", ".#."], 0x304: ["...", "###"], 0x306: ["#.#", ".#."],
    0x30C: ["#.#", ".#."], 0x307: [".", "#"], 0x30B: [".#.#", "#.#."],
}
BELOW = {0x327: [".#", "#."], 0x328: ["#.", ".#"], 0x326: [".#", "#."]}

# ---------------------------------------------------------------- icons, by their place in Segoe Fluent Icons
ICONS = {
    0xE70E: "....#....|...###...|..##.##..|.##...##.|##.....##",
    0xE710: "...#...|...#...|...#...|#######|...#...|...#...|...#...",
    0xE711: "#.....#|##...##|.##.##.|..###..|.##.##.|##...##|#.....#",
    0xE712: "##.##.##|##.##.##",
    0xE713: "...##...|.######.|.##..##.|##....##|##....##|.##..##.|.######.|...##...",
    0xE720: "..###..|..###..|..###..|..###..|#.###.#|#.....#|.#####.|...#...|..###..",
    0xE721: ".####...|#....#..|#....#..|#....#..|#....#..|.####...|....##..|.....##.|......##",
    0xE72B: "...#.....|..##.....|.##......|#########|.##......|..##.....|...#.....",
    0xE72C: "..####.#|.#....##|#....###|#.......|#.......|#......#|.#....#.|..####..",
    0xE738: "#######",
    0xE74F: "...#.....|..##.....|####.#..#|####..##.|####..##.|####.#..#|..##.....|...#.....",
    0xE767: "...#...#.|..##....#|####.#..#|####..#.#|####..#.#|####.#..#|..##....#|...#...#.",
    0xE768: "##.....|####...|######.|#######|######.|####...|##.....",
    0xE769: "##..##|##..##|##..##|##..##|##..##|##..##|##..##",
    0xE76B: "...##|..##.|.##..|##...|.##..|..##.|...##",
    0xE76C: "##...|.##..|..##.|...##|..##.|.##..|##...",
    0xE77B: "..###..|..###..|..###..|...#...|.#####.|#######|#######",
    0xE7BA: "....#....|...###...|...#.#...|..##.##..|..##.##..|.#######.|.###.###.|#########",
    0xE7E8: "....#....|.#..#..#.|#...#...#|#...#...#|#.......#|#.......#|.#.....#.|..#####..",
    0xE80F: "....#....|...###...|..#####..|.#######.|#########|.##...##.|.##.#.##.|.##.#.##.",
    0xE892: "##.....#|##...###|##.#####|########|##.#####|##...###|##.....#",
    0xE893: "#.....##|###...##|#####.##|########|#####.##|###...##|#.....##",
    0xE896: "...##...|...##...|...##...|.######.|..####..|...##...|........|########",
    0xE8A7: "####.###|#.....##|#....#.#|#...#...|#......#|#......#|########",
    0xE8B1: "......#..|##....##.|..#.#####|...#..##.|..#.#.#..|##...###.|.......##|......##.",
    0xE8ED: "..#......|.########|..#.....#|#...#...#|#..##...#|#...#...#|#.....#..|########.|......#..",
    0xE8EE: "..#......|.########|..#.....#|#.......#|#.......#|#.......#|#.....#..|########.|......#..",
    0xE8F1: "##.##...|##.##.#.|##.##.##|##.##.##|##.##.##|##.##.##|##.##.##|##.##.##",
    0xE90B: "#####.###|......#.#|####..#..|......#..|###...#..|....###..|#...###..|....###..",
    0xE995: "...#...#.|..##....#|####.#..#|####..#.#|####..#.#|####.#..#|..##....#|...#...#.",
    0xEB51: ".##...##.|#..#.#..#|#...#...#|#.......#|.#.....#.|..#...#..|...#.#...|....#....",
    0xEB52: ".##...##.|####.####|#########|#########|.#######.|..#####..|...###...|....#....",
    0xEC4F: "..######|..######|..#....#|..#....#|..#....#|###..###|###..###|.#....#.",
    0xEE49: "#########|#.......#|#.......#|#...#####|#...#####|#...#####|#########",
    0xF5B0: "##.....|####...|######.|#######|######.|####...|##.....",
    0xF8AE: "##..##|##..##|##..##|##..##|##..##|##..##|##..##",
}

UNIT, EM = 100, 10


def font():
    from fontTools.fontBuilder import FontBuilder
    from fontTools.pens.ttGlyphPen import TTGlyphPen

    glyphs, cmap, widths = {}, {}, {}

    def add(code, rows, top, gap=1):
        """`top` is how many pixels the first row lies over the line."""
        name = "uni%04X" % code
        pen = TTGlyphPen(None)
        # One rectangle to a run, and as low as the run goes on: seams would show as hairlines.
        left = {(x, y) for y, r in enumerate(rows) for x, c in enumerate(r) if c == "#"}
        while left:
            x, y = min(left, key=lambda p: (p[1], p[0]))
            w = 1
            while (x + w, y) in left:
                w += 1
            h = 1
            while all((x + i, y + h) in left for i in range(w)):
                h += 1
            left -= {(x + i, y + j) for i in range(w) for j in range(h)}
            x0, x1, y1, y0 = x * UNIT, (x + w) * UNIT, (top - y) * UNIT, (top - y - h) * UNIT
            pen.moveTo((x0, y0)); pen.lineTo((x0, y1)); pen.lineTo((x1, y1)); pen.lineTo((x1, y0)); pen.closePath()
        glyphs[name], cmap[code] = pen.glyph(), name
        widths[name] = ((max(map(len, rows)) if rows else 3) + gap) * UNIT

    drawn = {}
    for line in LETTERS.strip("\n").split("\n"):
        drawn[line[0]] = line[2:].split("|")
    for c, rows in drawn.items():
        add(ord(c), rows if c != "ı" else ["."] * 2 + rows, 7)
    add(32, [], 0, 0)
    add(0xA0, [], 0, 0)
    for code in [*range(0xC0, 0x180), 0x218, 0x219, 0x21A, 0x21B]:
        parts = unicodedata.normalize("NFD", chr(code))
        if code in cmap or len(parts) != 2 or parts[0] not in drawn:
            continue
        base, mark = drawn["ı" if parts[0] == "i" else parts[0]], ord(parts[1])
        if parts[0] == "i":
            base = ["."] * 2 + base
        w = max(map(len, base))
        if mark in MARKS:
            m = MARKS[mark]
            wide = max(w, len(m[0]))
            pad = lambda r, n: (" " * ((wide - n) // 2) + r).ljust(wide)
            up = parts[0].isupper() or parts[0] in "bdfhklt"
            head = [pad(r, len(r)) for r in m]
            rows = head + [" " * wide] + [pad(r, w) for r in (base if up else base[2:])]
            add(code, rows, 10 if up else 8)
        elif mark in BELOW:
            rows = [r.ljust(w) for r in base[:7]] + [(" " * ((w - 2) // 2) + r).ljust(w) for r in BELOW[mark]]
            add(code, rows, 7)
    for code, rows in ICONS.items():
        rows = rows.split("|")
        # In the middle of the capitals, whose height is 7.
        add(code, rows, (7 + len(rows) + 1) // 2, 0)

    pen = TTGlyphPen(None)
    fb = FontBuilder(EM * UNIT, isTTF=True)
    fb.setupGlyphOrder([".notdef", *glyphs])
    fb.setupCharacterMap(cmap)
    fb.setupGlyf({".notdef": pen.glyph(), **glyphs})
    fb.setupHorizontalMetrics({n: (w, 0) for n, w in {".notdef": 400, **widths}.items()})
    fb.setupHorizontalHeader(ascent=1000, descent=-300)
    fb.setupNameTable({"familyName": "Nadavoria Pixel", "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=1000, sTypoDescender=-300, sTypoLineGap=0, usWinAscent=1000, usWinDescent=300,
                sxHeight=500, sCapHeight=700, usWeightClass=400)
    fb.setupPost()
    fb.font["head"].created = fb.font["head"].modified = 0
    fb.font.recalcTimestamp = False
    fb.save(HERE / "pixel.ttf")


# ---------------------------------------------------------------- pictures
def save(name, palette, px):
    """`px` is a list of rows of colour numbers."""
    out = bytearray()
    for i in range(16):
        h = palette[i] if i < len(palette) else "00000000"
        out += bytes.fromhex(h if len(h) == 8 else h + "ff")
    flat = [c for r in px for c in r]
    out += bytes(a << 4 | b for a, b in zip(flat[::2], flat[1::2]))
    (HERE / name).write_bytes(out)
    if len(sys.argv) > 1:
        from PIL import Image
        im = Image.new("RGBA", (len(px[0]), len(px)))
        im.putdata([tuple(out[c * 4:c * 4 + 4]) for c in flat])
        im.resize((im.width * 4, im.height * 4), 0).save(Path(sys.argv[1]) / (name + ".png"))


W, H = 320, 180
SKY = ["0e1a2b", "11233a", "142d47", "193952", "20475b"]
# Quiet on purpose: words lie over all of it.
HOLLOW = [*SKY, "3f6474", "2f5264", "284859", "183743", "142d3a", "102431", "0c1c28", "2a5a5c", "b89a4a", "3f4a3c", "3d3042"]
STAR, MOON, CRATER, FAR, MID, NEAR, FRONT, MIST, FLY, GLOW, CAP = range(5, 16)


def hollow():
    rnd = random.Random(7)
    px = [[0] * W for _ in range(H)]

    def dot(x, y, c):
        if 0 <= x < W and 0 <= y < H:
            px[y][x] = c

    # The sky, in bands that melt into each other.
    ends = [34, 64, 92, 116, H]
    for y in range(H):
        band = next(i for i, e in enumerate(ends) if y < e)
        for x in range(W):
            to_end = ends[band] - y
            melts = band < 4 and ((to_end <= 2 and (x + y) % 2 == 0) or (2 < to_end <= 5 and x % 4 == (y % 2) * 2 and y % 2))
            px[y][x] = band + bool(melts)
    for _ in range(48):
        x, y = rnd.randrange(W), int(rnd.random() ** 1.4 * 92)
        dot(x, y, STAR if rnd.random() < 0.35 else MOON)
    for x, y in [(46, 22), (128, 12), (212, 40)]:
        for dx, dy in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]:
            dot(x + dx, y + dy, STAR if dx == dy == 0 else MOON)
    # A crescent, with the rest of the moon a little lighter than the sky.
    for y in range(-13, 14):
        for x in range(-13, 14):
            if x * x + y * y <= 13 * 13 - 6:
                lit = (x + 6) ** 2 + (y + 3) ** 2 > 12 * 12
                dot(270 + x, 34 + y, MOON if lit else 2)
    for x, y in [(277, 38), (279, 33), (274, 43)]:
        dot(x, y, CRATER); dot(x + 1, y, CRATER)

    def ridge(base, tall, long, c, seed, step=1):
        for x in range(W):
            q = x // step * step
            top = base - tall * (0.6 * math.sin(q / long + seed) + 0.4 * math.sin(q / long * 2.7 + seed * 3))
            for y in range(int(top), H):
                px[y][x] = c

    def pine(x, foot, tall, c):
        for i in range(tall):
            # Boughs that widen downwards, in tiers.
            half = int((i % 6) * 0.55 + i * 0.2)
            for dx in range(-half, half + 1):
                dot(x + dx, foot - tall + i, c)
        for y in range(foot, foot + 3):
            dot(x, y, c)

    def mushroom(x, foot, tall, half):
        for y in range(foot - tall, foot):
            for dx in range(-1, 2):
                dot(x + dx, y, CRATER)
        for i in range(half * 3 // 4 + 1):
            r = int(math.sqrt(max(0, 1 - (1 - (i + 0.6) / (half * 0.75)) ** 2)) * half) if i < half * 0.75 else half
            for dx in range(-r, r + 1):
                dot(x + dx, foot - tall - half * 3 // 4 + i, CAP)
        for dx in range(-half + 1, half):
            dot(x + dx, foot - tall + 1, NEAR)
        for sx, sy in [(-half // 2, 2), (1, 4), (half // 2, 2)]:
            for dx in (0, 1):
                dot(x + sx + dx, foot - tall - sy, CRATER)

    ridge(112, 11, 34, FAR, 0.4, 2)
    for x in range(0, W, 2):
        if rnd.random() < 0.5:
            pine(x, 118 + rnd.randrange(6), rnd.randrange(8, 14), FAR)
    for x in range(W):  # mist between the hills
        if (x // 3) % 7 < 5:
            dot(x, 124, 8 if x % 2 else 9)
    ridge(130, 7, 27, MID, 2.1)
    for _ in range(38):
        x = rnd.randrange(W)
        pine(x, 134 + rnd.randrange(6), rnd.randrange(16, 27), MID)
    mushroom(86, 146, 17, 13)
    mushroom(104, 148, 9, 7)
    mushroom(236, 147, 13, 10)
    ridge(146, 4, 20, NEAR, 4.0)
    for _ in range(20):
        x = rnd.choice([rnd.randrange(0, 60), rnd.randrange(120, 205), rnd.randrange(262, W)])
        pine(x, 151 + rnd.randrange(6), rnd.randrange(22, 40), NEAR)
    ridge(160, 3, 15, FRONT, 1.0)
    for x in range(W):  # blades
        if rnd.random() < 0.4:
            y = next(y for y in range(H) if px[y][x] == FRONT)
            for i in range(rnd.randrange(1, 4)):
                dot(x, y - i, FRONT)
    # The lights of the creatures that gave the place its name.
    for x, y in [(24, 128), (70, 139), (118, 126), (147, 141), (190, 131), (222, 137), (254, 125), (300, 138), (171, 118)]:
        dot(x, y, FLY)
        for dx, dy in [(1, 0), (-1, 0), (0, 1), (0, -1)]:
            dot(x + dx, y + dy, GLOW)
    save("hollow.px", HOLLOW, px)


SPROUT = [
    # up
    "...ll..ll...|...lLllL....|.....L......|...oooooo...|..obbbbbbo..|.hbbbbbbbbh.|.hbbkbbkbbh.|.hbbkbbkbbh.|..obcbbcbo..|..obbbbbbo..|...oooooo...|...o....o...",
    # down, as a hop ends
    "............|..ll....ll..|...lLllL....|.....L......|...oooooo...|..obbbbbbo..|.hbbbbbbbbh.|.hbbkbbkbbh.|.hbbkbbkbbh.|.obbcbbcbbo.|.obbbbbbbbo.|..oooooooo..",
    # asleep
    "............|............|.....ll.....|..lllL......|....Loooo...|...obbbbbo..|..obbbbbbbo.|.hbbbbbbbbh.|.hbkkbbkkbh.|.obbcbbcbbo.|.obbbbbbbbo.|..oooooooo..",
]
# The point of an equalizer's band: fireflies in a jar.
JAR = "....llll....|...l....l...|..oLLLLLLo..|.oLLLLLLLLo.|.obkkkkkkbo.|.obkhhkkkbo.|.obhbbhkhbo.|.obhbbhkkbo.|.obkhhkkkbo.|.obkkkkhkbo.|.oLLLLLLLLo.|..oooooooo.."
SPRITES = ["00000000", "10202b", "f4e9c9", "f2a65a", "233743", "8ed16f", "5a9e57", "f7cf5a", "3f8f63", "2c6a55", "1f4a45", "6fc06b"]
KEY = {".": 0, "o": 1, "b": 2, "c": 3, "k": 4, "l": 5, "L": 6, "h": 7}


def sprites():
    rnd = random.Random(3)
    px = [[0] * W for _ in range(20)]
    for i, s in enumerate(SPROUT):
        for y, r in enumerate(s.split("|")):
            assert len(r) == 12, (i, y, r)
            for x, c in enumerate(r):
                px[y][i * 12 + x] = KEY[c]
    for y, r in enumerate(JAR.split("|")):
        px[y][36:48] = [KEY[c] for c in r]
    # Grass: blades over a line, roots hanging into the earth below it.
    tall = 1
    for x in range(W):
        tall = rnd.choice([0, 1, 1, 2, 3]) if x % 2 == 0 else max(0, tall - 1)
        for y in range(8):
            row = 12 + y
            if y < 3:
                px[row][x] = 11 if 3 - y == tall else 8 if 3 - y < tall else 0
            elif y == 3:
                px[row][x] = 11 if rnd.random() < 0.3 else 8
            elif y == 4:
                px[row][x] = 8
            elif y == 5:
                px[row][x] = 9
            elif y == 6:
                px[row][x] = 9 if (x // 2) % 3 else 10
            else:
                px[row][x] = 10 if (x // 2) % 3 != 1 else 0
    save("sprites.px", SPRITES, px)


if __name__ == "__main__":
    font()
    hollow()
    sprites()
