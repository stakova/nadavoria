"""Records the scenes: `python record.py [name ...]` writes <name>.scene from <name>.js.

`python record.py --look <folder> <name>` pictures a scene in windows of three shapes instead.
Needs Microsoft Edge, and Pillow for pictures. A .scene is JSON, deflated; src/ui/scene.rs reads it.
"""
import html, json, subprocess, sys, tempfile, zlib
from pathlib import Path

HERE = Path(__file__).parent
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"


def page(name, folder):
    js = (HERE / f"{name}.js").read_text("utf8")
    look = json.dumps(json.loads(next(p for p in HERE.glob("*.json") if json.loads(p.read_text("utf8"))["scene"] == name).read_text("utf8")))
    js += f"\nTHEMES.at(-1).id='{name}';THEMES.at(-1).colors={look};"
    f = Path(folder) / f"{name}.html"
    f.write_text((HERE / "stage.html").read_text("utf8").replace("<!--SCENES-->", f"<script>\n{js}\n</script>"), "utf8")
    return f.as_uri() + f"?id={name}"


def edge(folder, url, *more):
    run = [EDGE, "--headless=new", "--disable-gpu", "--disable-extensions", f"--user-data-dir={folder}/profile", "--hide-scrollbars", "--enable-logging=stderr", *more, url]
    r = subprocess.run(run, capture_output=True, timeout=900)
    for line in r.stderr.decode("utf8", "replace").splitlines():
        if ":CONSOLE" in line and "chrome-extension" not in line:
            print(line)
    return r.stdout.decode("utf8", "replace")


def record(name):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        out = edge(d, page(name, d) + "&record", "--virtual-time-budget=1000000", "--dump-dom")
    if "RECORDING" not in out:
        sys.exit(f"{name}: " + html.unescape(out[out.rfind("FAILED"):][:600]))
    text = html.unescape(out.split("<pre>RECORDING")[1].split("END</pre>")[0])
    data = json.loads(text)
    small = zlib.compress(text.encode(), 9)
    (HERE / f"{name}.scene").write_bytes(small)
    count = lambda n: 1 + sum(map(count, n.get("k", [])))
    print(f"{name}: {count(data['scene'])} elements, {len(text) >> 10} KB, deflated {len(small) >> 10} KB")


def look(folder, name):
    from PIL import Image
    folder = Path(folder).resolve()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        url = page(name, d)
        shots = [("1344x892", t) for t in (0, .25, .5, .75, 1)] + [("1920x1000", .6), ("1100x1300", .6), ("760x700", .6)]
        for i, (size, t) in enumerate(shots):
            f = folder / f"{name}-{size}-{t}.png"
            edge(d, f"{url}&size={size}&t={t}", f"--window-size={size.replace('x', ',')}", f"--screenshot={f}", "--virtual-time-budget=2000")
            print(f)
        sheet = Image.new("RGB", (1820, 1220), "#111")
        for i, t in enumerate((.25, .5, .75, 1)):
            sheet.paste(Image.open(folder / f"{name}-1344x892-{t}.png").convert("RGB").resize((900, 597)), (i % 2 * 910, i // 2 * 607))
        sheet.save(folder / f"{name}.png")
        print(folder / f"{name}.png")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--look"]:
        look(*sys.argv[2:4])
    else:
        for n in sys.argv[1:] or sorted(p.stem for p in HERE.glob("*.js")):
            record(n)
