"""Writes THIRD-PARTY-NOTICES.txt: the licence texts of every library inside nadavoria.exe.

Run it from the project folder after a dependency changes: python scripts/notices.py
"""
import collections, json, pathlib, subprocess

TARGET = "x86_64-pc-windows-msvc"


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked"], check=True, capture_output=True, encoding="utf-8").stdout


# Only what is linked in, so no build tools. Procedural macros are among them, which does no harm.
tree = cargo("tree", "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
packages = [p for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"]
            if (p["name"], "v" + p["version"]) in used and p["name"] != "nadavoria"]
assert packages, "cargo tree and cargo metadata do not agree"

texts, without = collections.defaultdict(list), []
for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
    folder, name = pathlib.Path(p["manifest_path"]).parent, f"{p['name']} {p['version']}"
    # libopus lies in a folder of its own inside its crate.
    found = [f for d in (folder, folder / "LICENSES", folder / "opus") if d.is_dir() for f in sorted(d.iterdir())
             if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE", "MPL-", "GPL-"))]
    for f in found:
        texts["\n".join(line.rstrip() for line in f.read_text("utf-8", "replace").strip().splitlines())].append(name)
    if not found:
        without.append(name)

out = ["Nadavoria contains the libraries below. Their source is at https://crates.io/crates/<name>/<version>.", ""]
out += [f"{p['name']} {p['version']}: {p['license']}" + (f" ({', '.join(p['authors'])})" if p["authors"] else "")
        for p in sorted(packages, key=lambda p: (p["name"], p["version"]))]
if without:
    out += ["", "These packages bring no licence text of their own; the licence named above applies: " + ", ".join(without)]
for text, names in texts.items():
    out += ["", "=" * 80, ", ".join(dict.fromkeys(names)), "=" * 80, "", text]
pathlib.Path("THIRD-PARTY-NOTICES.txt").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(f"{len(packages)} libraries, {len(texts)} texts, without a text: {without}")
