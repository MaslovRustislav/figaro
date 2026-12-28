#!/usr/bin/env python3
"""The English texts of `tr!` and `trf!`, and the translation tables beside them.

    scripts/tr-strings.py                  every English text in the code, as JSON
    scripts/tr-strings.py --missing es     the texts `crates/lang/tr/es.json` has no line for
    scripts/tr-strings.py --update         add the missing texts to every table as "", drop the
                                           ones the code no longer has
    scripts/tr-strings.py --check          counts per language; fails if a table misses a text,
                                           a translation changes the `{}` of its English, or a
                                           `trf!` names `{why}` without passing `why = why`

The tables are keyed by the English text as the program sees it (escapes resolved), so the
lookup in `crates/lang` finds them. A text with an empty translation is shown in English.
"""
import json
import os
import re
import sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SOURCES = [os.path.join(ROOT, "app", "src"), os.path.join(ROOT, "crates")]
TABLES = os.path.join(ROOT, "crates", "lang", "tr")
LANGS = ["ru", "es", "fr", "ro"]
MACRO = re.compile(r"\btrf?!\s*\(")


def literal(src, i):
    """The Rust string literal at `src[i]` (after spaces and comments): (value, end) or None."""
    while True:
        while i < len(src) and src[i].isspace():
            i += 1
        if src.startswith("//", i):
            i = src.index("\n", i)
        elif src.startswith("/*", i):
            i = src.index("*/", i) + 2
        else:
            break
    m = re.compile(r'r(#*)"').match(src, i)
    if m:
        close = '"' + m.group(1)
        end = src.index(close, m.end())
        return src[m.end():end], end + len(close)
    if i >= len(src) or src[i] != '"':
        return None
    out, i = [], i + 1
    while src[i] != '"':
        c = src[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        e = src[i + 1]
        if e == "\n":  # a line break with a backslash: it and the spaces after it are dropped
            i += 2
            while src[i] in " \t\n\r":
                i += 1
        elif e == "u":
            end = src.index("}", i)
            out.append(chr(int(src[i + 3:end], 16)))
            i = end + 1
        elif e == "x":
            out.append(chr(int(src[i + 2:i + 4], 16)))
            i += 4
        else:
            out.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'"}[e])
            i += 2
    return "".join(out), i + 1


def comma(src, i):
    while src[i].isspace():
        i += 1
    return i + 1 if src[i] == "," else None


def rest_of_call(src, i):
    """The text from `i` to the `)` that closes the call, strings skipped roughly."""
    depth, j = 1, i
    while depth:
        c = src[j]
        if c == '"':
            j = literal(src, j)[1]
            continue
        depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0)
        j += 1
    return src[i:j - 1]


def array(src, i):
    """The literals of an array `["a", "b"]` at `src[i]`: (values, end) or None."""
    while src[i].isspace():
        i += 1
    if src[i] != "[":
        return None
    out, i = [], i + 1
    while True:
        got = literal(src, i)
        if not got:
            return None
        out.append(got[0])
        i = got[1]
        while src[i].isspace() or src[i] == ",":
            i += 1
        if src[i] == "]":
            return out, i + 1


# Lists whose English texts are given to `tr!` later: file -> the English literal.
LISTED = {
    "app/src/forbidden.rs": re.compile(r'\(\s*"[^"]*"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)'),
    "app/src/brain.rs": re.compile(r'\(\s*"[^"]*:[^"]*"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)'),
    "app/src/instant.rs": re.compile(r'(?:cmd\([^;]*?|key\("[^"]*"|en|\("[a-z_]+",\s*(?:"[^"]*"|\w+)):?\s*,?\s*"((?:[^"\\]|\\.)*\.)"'),
    "crates/dictation/src/models.rs": re.compile(r'Title \{ en: "((?:[^"\\]|\\.)*)"'),
}
NAMED = re.compile(r"\{([A-Za-z_][A-Za-z0-9_]*)")


def texts():
    """{english: {"f": is trf!, "at": [file:line]}}; and the problems found."""
    found, odd, unnamed = {}, [], []

    def add(en, formatted, where):
        t = found.setdefault(en, {"f": False, "at": []})
        t["f"] |= formatted
        t["at"].append(where)

    for top in SOURCES:
        for d, _, files in os.walk(top):
            if os.sep + "target" in d or d.startswith(os.path.join(ROOT, "crates", "lang")):
                continue
            for f in sorted(files):
                if not f.endswith(".rs"):
                    continue
                path = os.path.join(d, f)
                src = open(path, encoding="utf-8").read()
                rel = os.path.relpath(path, ROOT).replace(os.sep, "/")
                if rel in LISTED:
                    for m in LISTED[rel].finditer(src):
                        add(literal(src, m.start(1) - 1)[0], False, f"{rel}:{src.count(chr(10), 0, m.start()) + 1}")
                for m in MACRO.finditer(src):
                    line = src.count("\n", 0, m.start()) + 1
                    where = f"{rel}:{line}"
                    en = literal(src, m.end())
                    formatted = m.group(0).startswith("trf")
                    if not en:
                        ens = array(src, m.end())
                        if ens:
                            for e in ens[0]:
                                add(e, False, where)
                        elif rel not in LISTED:
                            odd.append(where)
                        continue
                    add(en[0], formatted, where)
                    if formatted:
                        args = rest_of_call(src, en[1])
                        for name in NAMED.findall(en[0]):
                            if not re.search(rf"\b{name}\s*=[^=]", args):
                                unnamed.append(f"{where}: {{{name}}} is not passed as `{name} = …`")
    return found, odd + unnamed


PLACE = re.compile(r"\{\{|\}\}|\{[^{}]*\}")


def places(text, formatted):
    """The `{…}` of a `trf!` template, in order; a `tr!` text has none."""
    return [p for p in PLACE.findall(text) if p not in ("{{", "}}")] if formatted else []


def table(lang):
    path = os.path.join(TABLES, f"{lang}.json")
    return json.load(open(path, encoding="utf-8")) if os.path.exists(path) else {}


def save(lang, t):
    os.makedirs(TABLES, exist_ok=True)
    with open(os.path.join(TABLES, f"{lang}.json"), "w", encoding="utf-8") as f:
        json.dump(dict(sorted(t.items())), f, ensure_ascii=False, indent=1)
        f.write("\n")


WORD = re.compile(r"[\u0400-\u04ff]{2,}")


def words_in_code():
    """Russian words in Rust outside its tests: what a person says belongs in crates/lang/words,
    text the person reads in tr!, comments in English. Single letters (ё read as е, how a letter
    sounds) are letter handling and stay; a test may check Russian, so tests are left out."""
    out = []
    for top in SOURCES:
        for d, _, files in os.walk(top):
            # the language crate names each language in itself, Russian in Russian
            if os.sep + "target" in d or d.startswith(os.path.join(ROOT, "crates", "lang")):
                continue
            for f in files:
                if not f.endswith(".rs") or f == "tests.rs":
                    continue
                path = os.path.join(d, f)
                for n, line in enumerate(open(path, encoding="utf-8"), 1):
                    if line.strip().startswith("#[cfg(test)]"):
                        break
                    if WORD.search(line):
                        out.append(f"{os.path.relpath(path, ROOT)}:{n}: {line.strip()[:100]}")
    return out


def main(args):
    found, odd = texts()
    if not args:
        json.dump({en: {"trf": t["f"]} for en, t in sorted(found.items())}, sys.stdout, ensure_ascii=False, indent=1)
        print()
        return 0
    if args[0] == "--missing":
        for lang in args[1:] or LANGS:
            t = table(lang)
            for en in sorted(found):
                if not t.get(en):
                    print(json.dumps({"lang": lang, "en": en, "at": found[en]["at"][0]}, ensure_ascii=False))
        return 0
    if args[0] == "--update":
        for lang in LANGS:
            t = table(lang)
            save(lang, {en: t.get(en, "") for en in found})
        return 0
    if args[0] == "--check":
        bad = 0
        for where in odd:
            if "passed as" in where:
                bad += 1
                print(f"left in English: {where}")
            else:
                print(f"not on literals (its texts come from LISTED, or it is no text): {where}")
        for lang in LANGS:
            t = table(lang)
            done = sum(1 for en in found if t.get(en))
            print(f"{lang}: {done} of {len(found)} translated")
            for en in found:
                if not t.get(en):
                    bad += 1
                    print(f"  missing: {en!r}")
                elif places(en, found[en]["f"]) != places(t[en], found[en]["f"]):
                    bad += 1
                    print(f"  other {{}}: {en!r} -> {t[en]!r}")
            for en in t:
                if en not in found:
                    print(f"  no longer in the code: {en!r}")
        for where in words_in_code():
            bad += 1
            print(f"a Russian word in the code (put it in crates/lang/words or tr!): {where}")
        return 1 if bad else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
