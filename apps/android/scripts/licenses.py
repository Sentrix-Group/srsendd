#!/usr/bin/env python3
"""Writes the open source licence list that the app shows (Settings, Lisensi open source).

It lists the Rust crates that end up in libsrsendd_android.so, with the licence
texts that ship in each crate, the fonts and the Android libraries. Run from
the repository root:

    python3 apps/android/scripts/licenses.py

The output is apps/android/app/src/main/assets/open-source-licenses.txt. The
CI job checks that the committed file is the one this script writes.
"""
import hashlib
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
TARGET = "aarch64-linux-android"
OUT = os.path.join(ROOT, "apps/android/app/src/main/assets/open-source-licenses.txt")
FONT_OFL = os.path.join(ROOT, "apps/android/app/src/main/assets/licenses/JetBrainsMono-OFL.txt")


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def shipped():
    out = run("cargo", "tree", "-p", "srsendd-android", "-e", "normal", "--target", TARGET,
              "--prefix", "none", "--format", "{p}", "--offline")
    names = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 2 and "(" not in parts[1]:
            names.add((parts[0], parts[1].lstrip("v")))
        elif len(parts) >= 2:
            names.add((parts[0], parts[1].lstrip("v")))  # a path dependency of this repository
    return names


def texts(directory):
    found = []
    for name in sorted(os.listdir(directory)):
        upper = name.upper()
        if upper.startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "NOTICE")) and os.path.isfile(os.path.join(directory, name)):
            with open(os.path.join(directory, name), "r", encoding="utf-8", errors="replace") as f:
                found.append((name, f.read().strip("\n")))
    return found


def main():
    wanted = shipped()
    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", TARGET))
    groups = {}
    lone = []
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if (p["name"], p["version"]) not in wanted:
            continue
        if p["name"].startswith("srsendd"):
            continue
        directory = os.path.dirname(p["manifest_path"])
        found = texts(directory)
        who = f'{p["name"]} {p["version"]}  ({p["license"] or "see the crate"})' + (f'  {p["repository"]}' if p["repository"] else "")
        if not found:
            lone.append(who)
            continue
        key = hashlib.sha256("\n".join(t for _, t in found).encode()).hexdigest()
        groups.setdefault(key, {"users": [], "texts": found})["users"].append(who)

    out = []
    out.append("srsendd\n=======\nMIT License. Copyright (c) 2026 PT Sentrix Teknologi Digital (Sentrix Group) and the srsendd contributors.\nhttps://github.com/Sentrix-Group/srsendd\n")
    out.append("JetBrains Mono (font)\n=====================\nCopyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono). SIL Open Font License 1.1.\n")
    with open(FONT_OFL, "r", encoding="utf-8") as f:
        out.append(f.read().strip("\n") + "\n")
    out.append("Android libraries\n=================\nAndroidX (core, activity, lifecycle, documentfile, camera), Jetpack Compose, Kotlin coroutines and ZXing core are used under the Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0). The Apache License text is included below with the Rust crates that use it.\n")
    out.append(f"Rust crates\n===========\n{sum(len(g['users']) for g in groups.values()) + len(lone)} crates are linked into the app. Each group below shares one licence text.\n")
    for g in sorted(groups.values(), key=lambda g: g["users"][0]):
        out.append("-" * 72)
        out.append("Used by:")
        out.extend("  " + u for u in g["users"])
        out.append("")
        for name, text in g["texts"]:
            out.append(f"[{name}]")
            out.append(text)
            out.append("")
    if lone:
        out.append("-" * 72)
        out.append("These crates ship no licence file; their licence is named here and at their repository:")
        out.extend("  " + u for u in lone)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(f"wrote {OUT}: {len(groups)} text groups, {len(lone)} without a file", file=sys.stderr)


main()
