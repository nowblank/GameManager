#!/usr/bin/env python3
"""Writes THIRD-PARTY-NOTICES.md from the parts the program is really built with. Run it after changing Cargo.lock."""
import json
import pathlib
import re
import subprocess


def run(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


root = pathlib.Path(__file__).resolve().parent.parent
used = set()
for line in run("tree", "-e", "normal", "--target", "all", "--prefix", "none", "-f", "{p}", "-p", "gm-windows", "-p", "gm-linux", "-p", "gm-mac").splitlines():
    if found := re.match(r"(\S+) v(\S+)", line):
        used.add(found.groups())
packages = [p for p in json.loads(run("metadata", "--format-version", "1"))["packages"] if (p["name"], p["version"]) in used and p["source"]]

out = ["# Parts written by others", "", "Game Manager is built with these projects. Each one keeps its own license.", ""]
texts = {}
for p in sorted(packages, key=lambda p: p["name"]):
    link = p["repository"] or p["homepage"] or f"https://crates.io/crates/{p['name']}"
    out.append(f"- **{p['name']} {p['version']}:** {p['license'] or 'see below'}. {link}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and re.match(r"(licen[sc]e|copying|notice|copyright|unlicense)", f.name, re.I) and f.suffix != ".html":
            text = f.read_text(errors="replace").replace("\r\n", "\n").strip()
            texts.setdefault(re.sub(r"\W+", " ", text).lower(), (text, []))[1].append(p["name"])
out += [
    "- **Inter 4.0:** OFL-1.1, the letters in the window. https://github.com/rsms/inter",
    "",
    "The app also downloads this data while it runs. It isn't part of this repository or of the program.",
    "",
    "- **Ludusavi Manifest:** MIT, by Matthew T. Kennerly and contributors. https://github.com/mtkennerly/ludusavi-manifest",
    "- **PCGamingWiki:** the source of the manifest's folders. Text under CC BY-NC-SA 3.0. https://www.pcgamingwiki.com/",
    "",
    "## License texts",
]
texts["inter"] = ((root / "shared/window/assets/Inter-LICENSE.txt").read_text().strip(), ["Inter"])
for text, names in texts.values():
    names = sorted(set(names))
    out += ["", "### " + ", ".join(names), "", "````", text, "````"]
(root / "THIRD-PARTY-NOTICES.md").write_text("\n".join(out) + "\n")
print(len(packages), "parts,", len(texts), "texts")
