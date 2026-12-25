"""Packs a theme into one file: python scripts/pack.py <look.json> <id> <name> <art> <out>

`art` is a recorded scene (.scene), or the scene of a pixel-art theme (.px) with its sprites beside it.
An id that ends with "-light" leaves out the picture beside the page.
"""
import json, pathlib, sys, zlib

# What the pictures of pixel-art themes do not say; see `PixelArt` in src/pack.rs.
PIXEL = {
    "train": {"passing_y": 74, "walker": 36, "goal": True, "fine": 1,
              "lights": [[30, 119], [92, 119], [126, 134], [150, 121], [204, 119], [276, 120]]},
    "wayang": {"walker": 12, "goal": True, "fine": 2},
}

look, id, name, art, out = sys.argv[1:]
art = pathlib.Path(art)
theme = {"format": 1, "id": id, "name": name, "heavy": False, "look": json.loads(pathlib.Path(look).read_text("utf-8"))}
if art.suffix == ".px":
    pictures = {"scene": art, "sprites": art.with_name(art.stem + "-sprites.px"),
                "passing": art.with_name(art.stem + "-passing.px")}
    theme["pixel"] = PIXEL[id] | {k: p.read_bytes().hex() for k, p in pictures.items() if k != "passing" or p.exists()}
else:
    theme["drawn"] = json.loads(zlib.decompress(art.read_bytes()))
    if id.endswith("-light"):
        del theme["drawn"]["scene"]
    theme["heavy"] = "scene" in theme["drawn"]
text = json.dumps(theme, ensure_ascii=False, separators=(",", ":"))
pathlib.Path(out).write_bytes(zlib.compress(text.encode(), 9))
