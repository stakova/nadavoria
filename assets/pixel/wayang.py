"""Draws the art of the theme Wayang: `python wayang.py [preview folder]`.

wayang.px          the lamp-lit cloth and the shadows on it, 640 x 360
wayang-sprites.px  the puppet (24 x 24: two steps, at rest), the gunungan and, from row 24, the border; 640 x 40
"""
import math, random

from PIL import Image, ImageChops, ImageDraw, ImageFilter

from draw import save

W, H, FEET = 640, 360, 262
# The cloth from the lamp to the deepest shadow, then the stage: its top, and what the player hides.
CLOTH = ["feefc6", "fde7b4", "fbdea2", "f8d492", "f4ca84", "f0bf78", "ebb46c", "e6a962", "e19f59", "dc9651", "d7904c"]
STAGE = ["d28352", "c87850", "8f4a2c", "6b3220", "4a2116"]
K = 4  # figures are drawn this much larger, on a sheet of 300 x 330
FULL, LACE, HOLE = 255, 105, 20  # how much of the light the leather keeps


# ---------------------------------------------------------------- the knife
def curve(pts, closed=False):
    """A smooth line through the points."""
    n = len(pts)
    at = (lambda i: pts[i % n]) if closed else (lambda i: pts[max(0, min(n - 1, i))])
    out = []
    for i in range(n if closed else n - 1):
        a, b, c, d = at(i - 1), at(i), at(i + 1), at(i + 2)
        for s in range(16):
            t = s / 16
            out.append(tuple(0.5 * (2 * q + (r - p) * t + (2 * p - 5 * q + 4 * r - u) * t * t + (3 * q - p - 3 * r + u) * t ** 3)
                             for p, q, r, u in zip(a, b, c, d)))
    return out if closed else [*out, pts[-1]]


class Leather:
    def __init__(self, w=300, h=330, k=K):
        self.k, self.im = k, Image.new("L", (w * k, h * k))
        self.d = ImageDraw.Draw(self.im)

    def flat(self, pts, c=FULL):
        self.d.polygon([(x * self.k, y * self.k) for x, y in pts], fill=c)

    def round(self, pts, c=FULL):
        self.flat(curve(pts, True), c)

    def dot(self, x, y, r, c=HOLE):
        k = self.k
        self.d.ellipse([(x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k], fill=c)

    def limb(self, pts, widths, c=FULL):
        """A line that swells and thins: one width to a point."""
        path = curve([(*p, w) for p, w in zip(pts, widths)])
        for (x, y, w), (x1, y1, w1) in zip(path, path[1:]):
            n = max(1, int(math.hypot(x1 - x, y1 - y) * 2))
            for i in range(n):
                t = i / n
                self.dot(x + (x1 - x) * t, y + (y1 - y) * t, max(0.3, (w + (w1 - w) * t) / 2), c)

    def beads(self, pts, r=1.1, gap=5, c=HOLE):
        left = 0
        path = curve(pts)
        for (x, y), (x1, y1) in zip(path, path[1:]):
            left -= math.hypot(x1 - x, y1 - y)
            if left <= 0:
                self.dot(x, y, r, c)
                left += gap


# ---------------------------------------------------------------- the figures; feet at 296, rods go on below
def puppet(front, back, crown=False):
    """A refined noble looking right. `front` and `back`: elbow and hand of each arm."""
    p = Leather()
    # Rods of horn: one for the body, one for each hand.
    p.limb([(152, 200), (150, 330)], [3, 3])
    for hand in (front[1], back[1]):
        p.limb([hand, (hand[0] * 0.8 + 30, 330)], [2.2, 2.2])

    def arm(shoulder, elbow, hand):
        p.limb([shoulder, elbow], [13, 8])
        p.limb([elbow, hand], [8.5, 5])
        dx, dy = hand[0] - elbow[0], hand[1] - elbow[1]
        n = math.hypot(dx, dy)
        dx, dy = dx / n, dy / n
        go = lambda a, b: (hand[0] + dx * a - dy * b, hand[1] + dy * a + dx * b)
        for f in [[(0, 0), (9, -3), (17, 1)], [(0, 0), (9, 1), (15, 6)], [(0, 0), (6, 4), (8, 10)]]:
            p.limb([go(*q) for q in f], [5, 3.6, 1.4])
        for t in (0.8, 0.88):  # bracelets
            x, y = elbow[0] + dx * n * t, elbow[1] + dy * n * t
            p.limb([(x - dy * 5, y + dx * 5), (x + dy * 5, y - dx * 5)], [1.5, 1.5], HOLE)
        # The armlet, with its flame.
        x, y = shoulder[0] * 0.55 + elbow[0] * 0.45, shoulder[1] * 0.55 + elbow[1] * 0.45
        p.limb([(x, y + 4), (x - 9, y - 2), (x - 11, y - 13)], [9, 6, 1])
        p.dot(x, y, 2.2)

    arm((121, 103), *back)
    # Legs, close together, and the feet in profile.
    for hip, knee, heel in [((137, 212), (124, 250), (114, 286)), ((166, 212), (180, 250), (174, 286))]:
        p.limb([hip, knee, heel], [27, 14, 7])
        p.limb([(heel[0] - 3, 292), (heel[0] + 12, 293), (heel[0] + 33, 294)], [8, 7, 3])
        p.limb([(heel[0] - 5, 281), (heel[0] + 7, 283)], [1.6, 1.6], HOLE)
    # The cloth: its end hanging behind, its fold between the legs, its bulge over the hips.
    p.flat(curve([(126, 176), (106, 190), (90, 216), (76, 246), (66, 274)]) + [(78, 268), (84, 277), (94, 266), (102, 271)]
           + curve([(110, 256), (122, 236), (140, 216)]))
    p.beads([(112, 200), (96, 224), (82, 258)], 1.3, 5.5)
    p.beads([(122, 212), (108, 234), (98, 258)], 1.3, 5.5)
    p.limb([(152, 215), (147, 248), (157, 276)], [18, 13, 2])
    p.round([(134, 158), (164, 158), (184, 178), (190, 204), (172, 226), (146, 230), (116, 222), (106, 196), (118, 172)])
    for i in range(4):
        y = 181 + i * 11
        p.beads([(118 - i, y), (150, y + 7), (182 + i, y - 1)], 1.7, 8)
    p.limb([(110, 214), (146, 224), (184, 212)], [1.4, 1.4, 1.4], HOLE)
    # Wide shoulders, narrow waist.
    p.round([(113, 98), (132, 91), (152, 92), (176, 95), (187, 104), (178, 120), (164, 142), (163, 162), (136, 162), (137, 142), (124, 120)])
    p.limb([(134, 158), (150, 162), (166, 158)], [9, 10, 9])
    p.beads([(134, 159), (150, 163), (167, 159)], 1.5, 5.5)
    p.limb([(166, 160), (178, 186), (174, 206)], [6, 7, 1])  # the end of the sash
    p.limb([(138, 97), (152, 116), (168, 98)], [1.5, 2.6, 1.5], HOLE)  # the necklace
    p.beads([(133, 100), (152, 125), (174, 101)], 1.1, 5)
    # The neck, and the bowed face: brow and nose are one line.
    p.limb([(150, 98), (149, 86), (153, 72)], [14, 8.5, 11])
    p.flat(curve([(160, 34), (169, 46), (179, 57), (193, 72)]) + [(182, 70), (181, 73), (184, 76), (180, 77), (182, 80), (178, 82)]
           + curve([(177, 86), (170, 88), (161, 82), (152, 70), (150, 50)]))
    p.limb([(163, 55), (169, 59), (176, 66)], [1, 2.8, 0.8], HOLE)
    p.limb([(164, 47), (171, 53), (178, 61)], [0.8, 1.3, 0.6], HOLE)
    p.limb([(173, 78), (180, 78.5)], [0.8, 1.2], HOLE)
    # The hair, the diadem over it, the ornament at the ear and the bird's head behind.
    p.round([(163, 36), (155, 28), (146, 28), (137, 38), (137, 58), (147, 70), (155, 54)])
    p.limb([(141, 63), (126, 78), (109, 77), (104, 64), (111, 62)], [11, 10, 8, 4, 1.5])
    p.dot(121, 77, 1.7)
    if crown:
        p.round([(162, 32), (159, 20), (153, 12), (149, 1), (144, 12), (137, 18), (132, 34), (146, 40)])
        for y, r in [(28, 12), (20, 9), (12, 3)]:
            p.beads([(148 - r, y + 2), (148, y + 3), (148 + r, y)], 1.3, 5)
        p.limb([(138, 52), (118, 54), (108, 39), (115, 28)], [14, 12, 7, 1.5])
        p.beads([(136, 53), (119, 52), (111, 41)], 1.2, 5)
    else:
        horn = [(147, 59), (131, 63), (117, 51), (115, 32), (126, 17), (143, 13), (154, 20), (150, 26)]
        p.limb(horn, [15, 18, 20, 19, 16, 11, 6, 2])
        p.limb(horn[1:-2], [1.2, 1.8, 1.8, 1.8, 1.2], HOLE)
    p.limb([(147, 54), (156, 42), (162, 34), (163, 24)], [4, 6, 6, 1])
    p.beads([(148, 52), (161, 35)], 1.2, 4.5)
    p.limb([(153, 64), (149, 55), (143, 47)], [6, 7, 1.5])
    p.dot(151, 59, 1.6)
    arm((178, 106), *front)
    return p.im


SIDE = [(0, 0), (3, 20), (12, 46), (33, 84), (59, 124), (79, 164), (87, 198), (82, 226), (66, 246), (58, 256)]


def gunungan():
    """The mountain and the tree of life: a gate at its foot, guardians and wings beside it."""
    g = Leather()
    whole = lambda side: [(150 + x, y) for x, y in side] + [(150 - x, y) for x, y in reversed(side)]
    side = curve(SIDE)
    g.limb([(150, 280), (150, 330)], [5, 5])
    g.flat(whole(side))
    g.flat([(150 - 58, 254), (150 + 58, 254), (150 + 66, 296), (150 - 66, 296)])
    inner = [(x * 0.86 - 1, 26 + y * 0.88) for x, y in side if x > 4]
    g.flat(whole(inner), LACE)
    half = lambda y: next((x for x, v in inner if v >= y), 50)

    for s in (-1, 1):
        m = lambda pts: [(150 + s * x, y) for x, y in pts]
        g.beads(m([(x * 0.93 - 0.5, 13 + y * 0.94) for x, y in SIDE[2:]]), 1.6, 6.5)
        # Boughs that curl at their ends, a flower in each curl, leaves along them.
        for i, y in enumerate([206, 178, 151, 126, 103, 82]):
            w = half(y - 16) - 5
            g.limb(m([(0, y), (w * 0.45, y - 3), (w * 0.88, y - 12), (w * 0.93, y - 25), (w * 0.7, y - 29), (w * 0.62, y - 20)]),
                   [7 - i * 0.6, 5.5 - i * 0.5, 4.5 - i * 0.3, 4, 3, 2])
            g.dot(150 + s * w * 0.76, y - 19, 2.6 - i * 0.2, FULL)
            for t in (0.22, 0.42, 0.62):
                x, long = w * t, 12 - i
                g.limb(m([(x, y - 3), (x + 2, y - 3 - long * 0.6), (x + 5, y - 4 - long)]), [2, 6 - i * 0.5, 0.8])
                g.limb(m([(x + 4, y - 2), (x + 8, y + 3), (x + 13, y + 5)]), [2, 4.5 - i * 0.4, 0.8])
        # Wings, feather over feather.
        for j in range(4):
            g.limb(m([(22, 246 - j * 3), (40 + j * 2, 238 - j * 7), (60 + j, 226 - j * 9)]), [4, 7, 1.5])
        # A guardian with a club, on the solid ground: cut out of it.
        g.round(m([(30, 291), (28, 256), (40, 248), (54, 256), (56, 291)]), LACE)
        g.dot(150 + s * 41, 259, 4.2, FULL)
        g.limb(m([(41, 262), (41, 270), (41, 277)]), [6, 10, 8])
        g.limb(m([(39, 276), (35, 284), (36, 291)]), [6, 5, 4])
        g.limb(m([(43, 276), (48, 284), (47, 291)]), [6, 5, 4])
        g.limb(m([(38, 267), (32, 272), (33, 262)]), [4, 3, 3])
        g.limb(m([(33, 274), (33, 254)]), [2, 5])
        g.limb(m([(45, 267), (51, 272), (46, 277)]), [4, 3, 3])
    g.limb([(150, 226), (150, 150), (150, 60), (150, 30)], [13, 9, 5, 1])
    g.beads([(150, 206), (150, 90)], 1.4, 9)
    g.round([(150, 34), (156, 48), (150, 60), (144, 48)])
    g.dot(150, 49, 2)
    # The gate: two roofs, two doors, steps.
    for y, w, h in [(234, 34, 18), (218, 20, 15)]:
        g.flat([(150 + dx, y + dy) for dx, dy in curve([(-w, 2), (-w * 0.5, -h * 0.35), (-3, -h)]) + curve([(3, -h), (w * 0.5, -h * 0.35), (w, 2)])])
        g.beads([(150 - w * 0.7, y - 1), (150 + w * 0.7, y - 1)], 1.3, 5)
    g.flat([(126, 236), (174, 236), (174, 284), (126, 284)])
    for s in (-1, 1):
        g.flat([(150 + s * x, y) for x, y in [(2, 243), (15, 243), (15, 280), (2, 280)]], LACE)
        g.limb([(150 + s * 8.5, 248), (150 + s * 8.5, 275)], [4, 4])
        g.dot(150 + s * 8.5, 262, 1.7)
        g.beads([(150 + s * 20, 242), (150 + s * 20, 284)], 1.2, 6)
    for i, y in enumerate((284, 288, 292)):
        g.limb([(150 - 17 - i * 4, y), (150 + 17 + i * 4, y)], [1.3, 1.3], HOLE)
    return g.im


# ---------------------------------------------------------------- the scene
def scene():
    shade = Image.new("L", (W, H))

    def cast(im, x, tall, keeps, blur):
        """Stands a figure of 296 with its feet on the stage, `x` its middle."""
        f = tall / 296
        im = im.resize((round(300 * f), round(330 * f)), Image.LANCZOS)
        on = Image.new("L", (W, H))
        on.paste(im, (round(x - 150 * f), FEET - tall))
        on = on.filter(ImageFilter.GaussianBlur(blur)).point(lambda v: int(v * keeps))
        shade.paste(ImageChops.lighter(shade, on))

    tree = gunungan()
    offers = puppet(((208, 158), (244, 124)), ((92, 156), (84, 214)))
    listens = puppet(((196, 168), (226, 206)), ((96, 158), (112, 208)), crown=True)
    cast(tree, 140, 104, 0.42, 1.1)
    cast(offers, 86, 84, 0.36, 1.1)
    cast(listens.transpose(Image.FLIP_LEFT_RIGHT), 198, 84, 0.36, 1.1)
    cast(listens, 296, 138, 0.62, 0.8)
    cast(tree, 502, 200, 1, 0.35)
    cast(offers, 386, 172, 1, 0.35)

    rnd = random.Random(11)
    warp, weft = [rnd.uniform(-0.2, 0.2) for _ in range(W)], [rnd.uniform(-0.2, 0.2) for _ in range(H)]
    bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
    dark = shade.load()
    px = [[0] * W for _ in range(H)]
    for y in range(H):
        for x in range(W):
            grain = warp[x] + weft[y] + (bayer[y % 4][x % 4] + 0.5) / 16
            if y < FEET:
                far = math.hypot((x - 330) / 400, (y - 84) / 300)
                cloth = min(6, 6.4 * far ** 1.5)
                px[y][x] = max(0, min(10, int(cloth + (10 - cloth) * dark[x, y] / 255 + grain)))
            else:
                # The banana trunk: lit on top, light enough for words down to where the player begins.
                depth = (y - FEET - 2) / 48
                tone = max(0, depth) if depth < 1 else 1 + (depth - 1) * 3
                px[y][x] = 9 if FEET + 5 < y < FEET + 8 else len(CLOTH) + min(4, int(tone + bayer[y % 4][x % 4] / 16.5))
    save("wayang.px", CLOTH + STAGE, px)


# ---------------------------------------------------------------- the player's line
INK, GOLD, PALE, RUST = 1, 5, 6, 7
SPRITES = ["00000000", "2c150b", "2c150bc0", "2c150b80", "2c150b40", "d99c35", "f6d27c", "93391f"]
STEPS = [  # how low the body is, how far the head bows, both feet, both elbows and hands
    (1, 0, (5.5, 15), ((7, 14), (5, 17)), ((16, 14), (20, 12.5))),
    (0, 0, (9, 12.5), ((7, 14), (7, 17.5)), ((15, 14.5), (19, 15))),
    (1, 0.3, (8.5, 12), ((6.5, 14), (6, 18)), ((15.5, 14), (16.5, 18))),
]
MOUNTAIN = """
...........##...........|...........##...........|..........####..........|..........#gg#..........|
.........##gg##.........|........###gg###........|........#g#gg#g#........|.......##gggggg##.......|
......####.gg.####......|......#g###gg###g#......|.....##gg##gg##gg##.....|.....###gggggggg###.....|
....#####..gg..#####....|....#gg####gg####gg#....|....##ggg##gg##ggg##....|....####gggggggg####....|
....######.gg.######....|.....######gg######.....|.....#####rrrr#####.....|......##rrrrrrrr##......|
......###r#gg#r###......|.....##g#r#gg#r#g##.....|.....##g#r#gg#r#g##.....|.....##############.....|
"""
BORDER = """
.......##.......|......#yy#......|.....#grrg#.....|....#gryyrg#....|#..#grryyrrg#..#|g##grrrggrrrg##g|
################|gygygygygygygygy|################|ggrrrrggggrrrrgg|rggrrggrrggrrggr|yrg##gryyrg##gry|
rggrrggrrggrrggr|ggrrrrggggrrrrgg|2222222222222222|3434343434343434|
"""
KEY = {".": 0, "#": INK, "g": GOLD, "y": PALE, "r": RUST, "2": 2, "3": 3, "4": 4}


def rows(art):
    return [[KEY[c] for c in r] for r in art.replace("\n", "").strip("|").split("|")]


def step(low, bow, feet, back, front):
    p = Leather(24, 24, 16)
    at = lambda pts: [(x, y + low) for x, y in pts]
    # The head turns about the neck.
    head = lambda pts: at([(11 + (x - 11) * math.cos(bow) - (y - 9) * math.sin(bow),
                            9 + (x - 11) * math.sin(bow) + (y - 9) * math.cos(bow)) for x, y in pts])
    p.limb(at([(8, 11), *back]), [2, 1.5, 1.2])
    for hip, foot in zip((9.5, 12.5), feet):
        p.limb([(hip, 17 + low), ((hip + foot) / 2 + 0.6, 20), (foot, 23)], [3, 2, 1.3])
        p.limb([(foot, 23.3), (foot + 2.8, 23.4)], [1.4, 1])
    p.flat(at([(8.5, 14), (5, 17), (3, 20.5), (5, 20), (6, 21), (9, 18.5)]))
    p.round(at([(9, 13.5), (13, 13.5), (15, 16), (13.5, 18.5), (9, 18.5), (7.5, 16)]))
    p.flat(at([(7.4, 10.2), (11, 9.7), (14.8, 10.4), (12.4, 14), (9.9, 14)]))
    p.limb(at([(11, 10.5), (11.3, 8)]), [2, 2])
    p.limb(head([(11, 7), (7.5, 6.5), (6.3, 3.6), (8.5, 1.3), (11.5, 1.6)]), [2.5, 3, 2.7, 2.2, 0.8])
    p.flat(head([(10, 4), (12.5, 3.6), (14.6, 5.6), (17.8, 8.9), (15, 8.2), (14.4, 9.7), (12, 9), (9.5, 7)]))
    p.limb(at([(14.2, 11), *front]), [2, 1.5, 1.2])
    small = p.im.resize((24, 24), Image.BOX)
    px = [[(0, 4, 3, 2, INK, INK)[min(5, small.getpixel((x, y)) // 43)] for x in range(24)] for y in range(24)]
    for x, y, c in [(10, 13, GOLD), (11, 13, PALE), (12, 13, GOLD), (9, 16, GOLD), (11, 16, GOLD), (13, 16, GOLD),
                    (10, 10, GOLD), (11, 11, GOLD), (12, 10, GOLD)]:
        px[y + low][x] = c
    x, y = head([(12, 6.4)])[0]
    px[int(y)][int(x)] = GOLD
    return px


def sprites():
    px = [[0] * W for _ in range(24)] + [r * (W // 16) for r in rows(BORDER)]
    for i, art in enumerate([*(step(*s) for s in STEPS), rows(MOUNTAIN)]):
        for y in range(24):
            px[y][i * 24:i * 24 + 24] = art[y]
    assert all(len(r) == W for r in px)
    save("wayang-sprites.px", SPRITES, px)


if __name__ == "__main__":
    scene()
    sprites()
