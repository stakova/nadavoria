"""Draws the art of the theme Last Train: `python train.py [preview folder]`.

train.px          the bay at night, 320 x 180; the sea begins at row 118
train-passing.px  the city over the water, 320 x 44, its top at row 74; it scrolls and wraps
train-sprites.px  the train (36 x 12: two steps, standing), the station at x = 108 (12 x 12)
                  and, from row 12, the track; 320 x 20
"""
import math, random

from draw import save

W, H, SEA, TALL = 320, 180, 118, 44
SKY = ["0b1130", "0f1839", "152246", "1c2e55", "263a62"]
# Quiet on purpose: words lie over all of it.
BAY = [*SKY, "8a9ac0", "62729a", "4c5c86", "192a4e", "152245", "5a4840", "8a3a40", "121b38", "0b1228", "070b1a", "3a4c78"]
STAR, MOON, CRATER, FAR, HILL, WARM, RED, BANK, SHORE, FRONT, GLINT = range(5, 16)


def bay():
    rnd = random.Random(11)
    px = [[0] * W for _ in range(H)]

    def dot(x, y, c):
        if 0 <= x < W and 0 <= y < H:
            px[y][x] = c

    def bands(top, ends, colours):
        """Bands that melt into each other."""
        for y in range(top, ends[-1]):
            band = next(i for i, e in enumerate(ends) if y < e)
            for x in range(W):
                to_end = ends[band] - y
                melts = band < len(ends) - 1 and (
                    (to_end <= 2 and (x + y) % 2 == 0) or (2 < to_end <= 5 and x % 4 == (y % 2) * 2 and y % 2))
                px[y][x] = colours[band + bool(melts)]

    bands(0, [30, 58, 82, 102, SEA], [0, 1, 2, 3, 4])
    for _ in range(54):
        x, y = rnd.randrange(W), int(rnd.random() ** 1.4 * 88)
        dot(x, y, MOON if rnd.random() < 0.35 else GLINT)
    for x, y in [(38, 30), (112, 14), (176, 44), (298, 18)]:
        for dx, dy in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]:
            dot(x + dx, y + dy, STAR if dx == dy == 0 else GLINT)

    # The moon, its left side in shade.
    mx, my = 244, 36
    for y in range(-12, 13):
        for x in range(-12, 13):
            if x * x + y * y <= 12 * 12 - 5:
                edge = (x - 4) ** 2 + (y + 2) ** 2 - 12 * 12
                shade = edge > 24 or (edge > 0 and (x + y) % 2)
                dot(mx + x, my + y, CRATER if shade else MOON)
    for cx, cy, r in [(3, -4, 2.3), (-3, 3, 1.6), (6, 4, 1.6), (0, 8, 1)]:
        for y in range(-3, 4):
            for x in range(-3, 4):
                if x * x + y * y <= r * r:
                    dot(mx + cx + x, my + cy + y, CRATER)

    # Long thin clouds; one crosses the moon.
    for x0, y, long, c in [(204, 40, 70, 2), (20, 52, 74, 2), (128, 67, 58, 3), (270, 72, 46, 3), (54, 76, 40, 3)]:
        for i, (a, b) in enumerate([(0.3, 0.62), (0.08, 0.86), (0, 1), (0.22, 0.7)]):
            for x in range(int(x0 + a * long), int(x0 + b * long)):
                dot(x, y + i, c)

    def ridge(base, tall, long, c, seed):
        for x in range(W):
            q = x // 2 * 2
            top = base - tall * (0.6 * math.sin(q / long + seed) + 0.4 * math.sin(q / long * 2.7 + seed * 3))
            for y in range(int(top), SEA):
                px[y][x] = c

    ridge(101, 9, 38, FAR, 0.9)
    ridge(110, 5, 23, HILL, 3.0)

    # The sea gives the sky back, upside down.
    bands(SEA, [123, 131, 142, H], [3, 2, 1, 0])
    for _ in range(150):  # ripples, longer as they come nearer
        y = SEA + 1 + int(rnd.random() ** 1.5 * 30)
        x, c = rnd.randrange(W), [8, 3, 2, 1][(y > 122) + (y > 130) + (y > 141)]
        for i in range(rnd.randrange(2, 4 + (y - SEA) // 4)):
            dot(x + i, y, c)
    for y in range(SEA, 146):  # the moon's path
        half = 3 + (y - SEA) // 3
        for _ in range(3 if y % 2 else 1):
            x = mx + rnd.randint(-half, half)
            for i in range(rnd.randrange(2, 6)):
                dot(x + i, y, GLINT if abs(x + i - mx) < half * 0.7 else 4)
    for x in range(5, W, 9):  # the lights of the city
        x += rnd.randrange(6)
        if abs(x - mx) > 12 and rnd.random() < 0.75:
            for y in range(SEA + 1, SEA + rnd.randrange(4, 11), 2):
                dot(x + rnd.choice([0, 0, 1]), y, WARM)
                if rnd.random() < 0.4:
                    dot(x + 1, y, WARM)

    # Boats, each with a lamp at its mast.
    for x, y, r in [(30, 124, 5), (92, 122, 3), (150, 126, 5), (204, 122, 3), (276, 125, 5)]:
        for i in range(-r, r + 1):
            dot(x + i, y, SHORE)
            if abs(i) < r:
                dot(x + i, y + 1, SHORE)
        for i in range(-r + 1, r, 2):
            dot(x + i, y + 2, 1)
        for i in range(-r + 2, 0):
            dot(x + i, y - 1, SHORE)
        for i in range(1, r):
            dot(x, y - i, SHORE)
        dot(x, y - r, WARM)
    for x, y in [(126, 134), (264, 135)]:  # buoys
        dot(x, y, WARM)
        for i in (-1, 0, 1):
            dot(x + i, y + 1, FRONT)

    # The near shore: beach, bushes, then the embankment with its fence.
    def hill(base, tall, long, c, seed, tufts):
        for x in range(W):
            top = int(base - tall * (0.6 * math.sin(x / long + seed) + 0.4 * math.sin(x / long * 2.7 + seed * 3)))
            if rnd.random() < tufts:
                top -= rnd.randrange(1, 4)
            for y in range(top, H):
                dot(x, y, c)

    hill(142, 3, 26, BANK, 2.2, 0)
    for _ in range(26):
        x, r = rnd.randrange(W), rnd.randrange(3, 7)
        for y in range(-r, 5):
            for i in range(-r, r + 1):
                if i * i + y * y <= r * r - 1 and rnd.random() < 0.95:
                    dot(x + i, 144 + y, BANK)
    hill(151, 2, 31, SHORE, 0.7, 0.35)
    for x in range(0, W, 10):
        for y in range(146, 154):
            dot(x + 3, y, SHORE)
    for x in range(W):
        dot(x, 148, SHORE)
    hill(161, 1.5, 24, FRONT, 4.0, 0.4)

    # Poles and their wires stay under the horizon: the city is drawn over all above it.
    poles = [-24, 56, 136, 216, 296, 376]
    for a, b in zip(poles, poles[1:]):
        for x in range(a, b):
            sag = 4 * (1 - ((x - a) / 40 - 1) ** 2)
            dot(x, int(127 + sag), SHORE)
            dot(x, int(131 + sag), SHORE)
    for x in poles:
        for y in range(124, 164):
            dot(x, y, FRONT)
            dot(x + 1, y, FRONT)
        for y in (127, 131):
            for i in range(-4, 6):
                dot(x + i, y, FRONT)
            for i in (-4, -2, 3, 5):
                dot(x + i, y - 1, FRONT)
    # A signal at red.
    for y in range(133, 164):
        dot(180, y, FRONT)
    for y in range(129, 137):
        for x in range(178, 183):
            dot(x, y, FRONT)
    for x in (179, 180, 181):
        dot(x, 130, RED); dot(x, 131, RED)
    dot(180, 134, HILL)
    save("train.px", BAY, px)


CITY = ["00000000", "152346", "0f1732", "0b1228", "24365f", "5c4a34", "94763e", "2c4068", "9a3f44"]
BACK, FACE, DARK, EDGE, DIM, LIT, COLD, BEACON = range(1, 9)


def city():
    rnd = random.Random(23)
    px = [[0] * W for _ in range(TALL)]

    def dot(x, y, c):
        if 0 <= y < TALL:
            px[y][x % W] = c  # what leaves at one side comes in at the other

    def box(x, y, w, h, c):
        for j in range(h):
            for i in range(w):
                dot(x + i, y + j, c)

    def house(x, w, h, c, roof, lit):
        top = TALL - 3 - h
        box(x, top, w, h, c)
        for i in range(w):
            dot(x + i, top, EDGE if c == FACE else c)
        if roof == "mast":
            for i in range(1, 7):
                dot(x + w // 2, top - i, c)
            dot(x + w // 2, top - 7, BEACON)
        elif roof == "tank":
            box(x + 2, top - 5, 5, 3, c)
            box(x + 3, top - 6, 3, 1, c)
            for i in (2, 4, 6):
                box(x + i, top - 2, 1, 2, c)
        elif roof == "steps":
            box(x + 2, top - 2, w - 4, 2, c)
            box(x + 4, top - 4, w - 8, 2, c)
        elif roof == "gable":
            for i in range(w // 2):
                box(x + i, top - i // 2 - 1, w - 2 * i, 1, c)
        elif roof == "shed":
            box(x + w - 5, top - 2, 3, 2, c)
            dot(x + 2, top - 1, c); dot(x + 2, top - 2, c); dot(x + 1, top - 3, c); dot(x + 3, top - 3, c)
        # Windows in rows and columns; people of one floor often sit up together.
        two = w >= 12 and rnd.random() < 0.5
        for y in range(top + 2, TALL - 5, 3):
            floor = lit * rnd.choice([0.4, 1, 1.7])
            for i in range(2, w - (2 if two else 1), 4 if two else 2 + (w % 2 == 0 and w > 8)):
                c2 = (LIT if rnd.random() < 0.3 else DIM) if rnd.random() < floor else COLD if rnd.random() < 0.2 else None
                if c2:
                    dot(x + i, y, c2)
                    if two:
                        dot(x + i + 1, y, c2)

    # Behind: tall and pale.
    for x, w, h, roof in [(6, 11, 19, ""), (24, 9, 27, "mast"), (40, 13, 22, "steps"), (88, 10, 30, "tank"), (103, 12, 24, ""),
                          (120, 9, 33, "mast"), (134, 13, 26, "steps"), (152, 10, 20, ""), (252, 12, 21, "steps"),
                          (270, 9, 29, "mast"), (283, 12, 23, "tank"), (301, 9, 17, "")]:
        house(x, w, h, BACK, roof, 0.16)
    # The tower: legs that meet, two decks, a mast.
    for y in range(3, 41):
        half = 0 if y < 13 else 1 if y < 22 else 2 + (y - 22) ** 2 // 60
        for i in range(-half, half + 1):
            if abs(i) >= half - 1 or (y + i) % 4 == 0 or (y - i) % 4 == 0:
                dot(70 + i, y, FACE)
    box(67, 13, 7, 2, FACE)
    box(65, 26, 11, 2, FACE)
    for i in (66, 69, 71, 74):
        dot(i, 26, LIT)
    for i in (68, 70, 72):
        dot(i, 13, LIT)
    dot(70, 2, BEACON)
    # The wheel by the water.
    wx, wy, r = 212, 21, 16
    for y in range(wy, 41):
        for s in (-1, 1):
            dot(wx + s * round((y - wy) * 0.45), y, FACE)
            dot(wx + s * round((y - wy) * 0.45) + s, y, FACE)
    for a in range(12):
        t = math.tau * a / 12
        for i in range(r):
            dot(wx + round(i * math.cos(t)), wy + round(i * math.sin(t)), EDGE)
    for a in range(360):
        t = math.radians(a)
        dot(wx + round(r * math.cos(t)), wy + round(r * math.sin(t)), FACE)
        dot(wx + round((r - 3) * math.cos(t)), wy + round((r - 3) * math.sin(t)), EDGE)
    for a in range(12):
        t = math.tau * (a + 0.5) / 12
        x, y = wx + round(r * math.cos(t)), wy + round(r * math.sin(t))
        box(x - 1, y, 3, 2, FACE)
        dot(x, y, LIT if a % 3 == 0 else DIM)
    box(wx - 1, wy - 1, 3, 3, FACE)
    dot(wx, wy, LIT)
    # In front: lower and dark.
    for x, w, h, roof in [(2, 14, 9, "shed"), (17, 9, 15, "tank"), (27, 15, 11, ""), (43, 8, 17, ""), (52, 11, 8, "gable"),
                          (78, 9, 12, "shed"), (88, 13, 18, ""), (102, 8, 11, "gable"), (111, 14, 15, "tank"), (126, 9, 21, ""),
                          (136, 12, 12, "shed"), (149, 8, 17, "mast"), (158, 15, 9, ""), (174, 10, 13, "tank"),
                          (185, 11, 6, "gable"), (228, 11, 7, "gable"), (240, 14, 13, "shed"), (255, 9, 18, ""),
                          (265, 13, 10, "tank"), (279, 10, 16, ""), (290, 14, 12, "shed"), (305, 11, 7, "gable")]:
        house(x, w, h, FACE, roof, 0.3)
    # The quay, trees on it, and its lamps.
    for x in [3, 63, 66, 76, 197, 200, 204, 219, 222, 226, 316, 319]:
        box(x - 1, TALL - 7, 3, 3, DARK)
        box(x, TALL - 8, 1, 5, DARK)
    box(0, TALL - 3, W, 3, DARK)
    for x in range(W):
        if x % 2:
            dot(x, TALL - 3, FACE)
    for x in range(8, W, 16):
        dot(x, TALL - 5, LIT)
        dot(x, TALL - 4, DARK)
        dot(x, TALL - 1, DIM)
    save("train-passing.px", CITY, px)


# Two carriages and the engine; the second step and the stop change only what is named below.
CARRIAGE = "............|.oooooooooo.|osssssssssso|obbbbbbbbbbo|obwwbwwbwwbo|obwwbwwbwwbo|obbbbbbbbbbo|occcccccccco|oBBBBBBBBBBo|.oGgooooGgo.|.oggo..oggo.|..oo....oo.."
ENGINE = ".........oooo.|ooooooo..osso.|osssssso.orro.|.owwwroooorro.|.owwwroLLLLLLo|orrrrrorrrrryo|orrrrrorrrrryo|oRRRRRRRRRRRRo|oooooooooooooo|.oGgoGgoGgorro|.oggoggoggorro|..oo.oo.oo.oo."
STATION = "....oooo....|...oyyyyo...|...oyccyo...|.oooooooooo.|occcccccccco|orrrrrrrrrro|occcccccccco|.oooooooooo.|....osso....|....osso....|...ossSSo...|..osssSSSo.."
SPRITES = ["00000000", "080c1e", "d8434a", "ff7d6b", "93293a", "4a78c4", "2f4f94", "ffd166", "f4eeda", "93a3c8", "5b6a92", "36416a",
           "5a4550", "3f3040", "26305a", "46527c"]
KEY = {".": 0, "o": 1, "r": 2, "L": 3, "R": 4, "b": 5, "B": 6, "w": 7, "y": 7, "c": 8, "s": 9, "S": 10, "G": 9, "g": 11}


def sprites():
    rnd = random.Random(5)
    px = [[0] * W for _ in range(20)]

    def put(x0, art):
        for y, r in enumerate(art.split("|")):
            for x, c in enumerate(r):
                if c != ".":
                    px[y][x0 + x] = KEY[c]

    for i in range(3):
        carriage, engine = CARRIAGE, ENGINE
        if i == 1:  # the wheels have turned
            carriage, engine = carriage.replace("Gg", "gG"), engine.replace("Gg", "gG")
        if i == 2:  # lamps out
            carriage = carriage.replace("bwwbwwbwwb", "bggbggbwwb")
            engine = engine.replace("ryo", "rSo")
        put(i * 36, carriage)
        put(i * 36 + 11, carriage)
        put(i * 36 + 22, engine)
    put(108, STATION)

    # The track: rail, sleepers, and stones that thin out into the panel.
    for x in range(W):
        tie = x % 8 < 4
        px[12][x] = 9 if x % 80 else 15
        px[13][x] = 10
        px[14][x] = 12 if tie else 14
        px[15][x] = 13 if tie else rnd.choice([15, 11, 14])
        px[16][x] = rnd.choice([15, 11, 11, 14, 10])
        px[17][x] = rnd.choice([11, 14, 14, 15])
        px[18][x] = rnd.choice([14, 14, 11, 0])
        px[19][x] = rnd.choice([14, 0, 0])
    save("train-sprites.px", SPRITES, px)


if __name__ == "__main__":
    bay()
    city()
    sprites()
