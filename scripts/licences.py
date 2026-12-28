#!/usr/bin/env python3
"""Writes app/THIRD_PARTY.txt: the libraries inside the program, with their notices and licences.

  scripts/licences.py           write it again, after the libraries changed
  scripts/licences.py --check   say whether it is up to date (a release asks this)

Needs `cargo install cargo-about`. Which licences are let in: scripts/licences.toml.
"""
import collections, json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP, OUT = ROOT / "app", ROOT / "app" / "THIRD_PARTY.txt"
OURS = {"figaro", "figaro-dictation", "figaro-lang", "figaro-macperm"}
RULE = "=" * 80


def run(*cmd):
    return subprocess.run(cmd, cwd=APP, check=True, stdout=subprocess.PIPE, text=True).stdout


def tidy(text):
    return "\n".join(l.rstrip() for l in text.replace("\r\n", "\n").split("\n")).strip("\n")


def folder(packages, name):
    """The sources of a library, by its name."""
    found = [pathlib.Path(p["manifest_path"]).parent for p in packages if p["name"] == name]
    assert len(found) == 1, f"{name}: {len(found)} versions"
    return found[0]



def make():
    about = json.loads(run("cargo", "about", "generate", "--locked", "--fail", "-c", "../scripts/licences.toml", "--format", "json"))
    packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
    root = {(p["name"], p["version"]): pathlib.Path(p["manifest_path"]).parent for p in packages}

    texts, listed = collections.OrderedDict(), {}
    for l in about["licenses"]:
        users = [u["crate"] for u in l["used_by"] if u["crate"]["name"] not in OURS]
        if not users:
            continue
        text = tidy(l["text"])
        entry = texts.setdefault(" ".join(text.split()), (l["name"], text, set()))
        for c in users:
            # with no licence file of its own the text is the general one: say whose it is
            by = "" if l.get("source_path") else ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in c.get("authors") or [])
            entry[2].add(f"{c['name']} {c['version']}" + (f", by {by}" if by else ""))
            listed[(c["name"], c["version"])] = c.get("license") or l["id"]

    notices = []
    for key in sorted(listed):
        for f in sorted(root[key].glob("NOTICE*")):
            notices.append((f"{key[0]} {key[1]}, {f.name}", tidy(f.read_text())))
    whisper = folder(packages, "whisper-rs-sys") / "whisper.cpp" / "LICENSE"
    aws = folder(packages, "aws-lc-sys") / "aws-lc" / "LICENSE"
    files = APP / "assets" / "licenses"
    drawn = [("Hugeicons", tidy((files / "hugeicons.txt").read_text())),
             ("Inter", tidy((files / "inter.txt").read_text()))]
    extra = [("AWS-LC (inside aws-lc-sys)", tidy(aws.read_text())),
             ("whisper.cpp and ggml (inside whisper-rs-sys)", tidy(whisper.read_text()))]

    out = ["The libraries inside Figaro", "",
           "Figaro itself is under the Apache License 2.0. It is built from the libraries below, which",
           "have licences of their own. The list covers the programs for the Mac and for Windows; a few",
           "libraries are in only one of them. The source of each is at https://crates.io/crates/NAME/VERSION.", "",
           "figaro-hear, which turns speech into text, is not among them: it is a separate program beside",
           "Figaro, under the GNU General Public License 3.0 or later, with its licence in the folder hearing.",
           "", "Written by scripts/licences.py; do not edit.", "", RULE, "LIBRARIES", RULE, ""]
    out += [f"{n} {v}  ({lic})" for (n, v), lic in sorted(listed.items())]
    out += ["", *[f"{name}" for name, _ in drawn + extra]]
    out += ["", RULE, "NOTICES", RULE]
    for name, text in notices:
        out += ["", f"--- {name}", "", text]
    out += ["", RULE, "LICENCES", RULE]
    for name, text in drawn:
        out += ["", f"--- {name}", "", text]
    for name, text, users in sorted(texts.values(), key=lambda e: (e[0], sorted(e[2]))):
        out += ["", f"--- {name}", "Used by:", *[f"  {u}" for u in sorted(users)], "", text]
    for name, text in extra:
        out += ["", f"--- {name}", "", text]
    return "\n".join(out) + "\n"


text = make()
assert str(pathlib.Path.home()) not in text, "a path of this computer got in"
if "--check" in sys.argv[1:]:
    if not OUT.exists() or OUT.read_text() != text:
        sys.exit("app/THIRD_PARTY.txt is out of date: run scripts/licences.py and commit it.")
    print("app/THIRD_PARTY.txt is up to date.")
else:
    OUT.write_text(text)
    print(f"{OUT.relative_to(ROOT)}: {len(text) // 1024} KB")
