#!/usr/bin/env python3
"""Writes the third party licence lists of srsendd. Run from anywhere:

    python3 apps/android/scripts/licenses.py                      the Android app's list (default)
    python3 apps/android/scripts/licenses.py cli --target T --out FILE
    python3 apps/android/scripts/licenses.py web                  the page of the website and web app
    python3 apps/android/scripts/licenses.py check                fails when a committed list is out of date

Each list names the Rust crates that are linked into that build, with the
licence texts that ship in each crate, in their original language. Android also
lists its fonts and libraries; the web list the fonts the pages download.

Beside each of the two lists there is an index for a screen that shows the
packages one by one: index.json names every package with its version, licence,
repository and the text it uses, and texts/ holds every text once
(apps/android/app/src/main/assets/licenses/ and web/content/licenses/).

Committed: the Android list (apps/android/app/src/main/assets/open-source-licenses.txt),
the web list (web/content/third-party-licenses.txt), the two indexes and, for each release target,
the crate names and versions (licenses/cli-<target>.crates). The text of a
command line archive's THIRD-PARTY-LICENSES.txt is written when the archive is
built, from the crates of that target, and the release workflow checks that the
crates are the committed ones.
"""
import argparse
import hashlib
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
CLI_TARGETS = [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "aarch64-linux-android",
]
WEB_PACKAGES = ["srsendd-wasm", "site-wasm"]
WEB_TARGET = "wasm32-unknown-unknown"
ANDROID_OUT = os.path.join(ROOT, "apps/android/app/src/main/assets/open-source-licenses.txt")
WEB_OUT = os.path.join(ROOT, "web/content/third-party-licenses.txt")
ANDROID_INDEX = os.path.join(ROOT, "apps/android/app/src/main/assets/licenses")
WEB_INDEX = os.path.join(ROOT, "web/content/licenses")
REPOSITORY = "https://github.com/Sentrix-Group/srsendd"
ANDROID_LIBRARIES = [
    ("AndroidX (core, activity, lifecycle, documentfile, camera, WorkManager)", "https://developer.android.com/jetpack/androidx"),
    ("Jetpack Compose", "https://developer.android.com/jetpack/compose"),
    ("Kotlin coroutines", "https://github.com/Kotlin/kotlinx.coroutines"),
    ("ZXing core", "https://github.com/zxing/zxing"),
]
FONT_OFL = os.path.join(ROOT, "apps/android/app/src/main/assets/licenses/JetBrainsMono-OFL.txt")
WEB_FONTS = [
    ("Inter", "Copyright 2016 The Inter Project Authors (https://github.com/rsms/inter)", "web/static/fonts/inter-OFL.txt"),
    ("Inter Tight", "Copyright 2020 The Inter Project Authors (https://github.com/rsms/inter)", "web/static/fonts/inter-tight-OFL.txt"),
    ("JetBrains Mono", "Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)", "web/static/fonts/jetbrains-mono-OFL.txt"),
]
MIT_LINE = "MIT OR Apache-2.0. Copyright (c) 2026 PT Sentrix Teknologi Digital (Sentrix Group) and the srsendd contributors.\nhttps://github.com/Sentrix-Group/srsendd\n"


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def shipped(packages, target):
    names = set()
    for package in packages:
        out = run("cargo", "tree", "-p", package, "-e", "normal", "--target", target,
                  "--prefix", "none", "--format", "{p}")
        for line in out.splitlines():
            parts = line.split()
            if len(parts) >= 2:
                names.add((parts[0], parts[1].lstrip("v")))  # a path dependency of this repository too
    return names


def crate_lines(packages, target):
    """name and version of each crate other than this repository's own, sorted."""
    return sorted(f"{n} {v}" for n, v in shipped(packages, target) if not n.startswith(("srsendd", "site-wasm", "site-gen")))


class Who(str):
    """The line of a package in a list, with the package it stands for."""
    package = None


def who_of(p):
    who = Who(f'{p["name"]} {p["version"]}  ({p["license"] or "see the crate"})' + (f'  {p["repository"]}' if p["repository"] else ""))
    who.package = {"name": p["name"], "version": p["version"], "license": p["license"] or "", "repository": p["repository"] or ""}
    return who


def texts(directory):
    found = []
    for name in sorted(os.listdir(directory)):
        upper = name.upper()
        if upper.startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "NOTICE")) and os.path.isfile(os.path.join(directory, name)):
            with open(os.path.join(directory, name), "r", encoding="utf-8", errors="replace") as f:
                found.append((name, f.read().strip("\n")))
    return found


def collect(packages, target):
    wanted = shipped(packages, target)
    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--filter-platform", target))
    groups = {}
    lone = []
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if (p["name"], p["version"]) not in wanted:
            continue
        if p["name"].startswith(("srsendd", "site-wasm", "site-gen")):
            continue
        directory = os.path.dirname(p["manifest_path"])
        found = texts(directory)
        who = who_of(p)
        if not found:
            lone.append(who)
            continue
        key = hashlib.sha256("\n".join(t for _, t in found).encode()).hexdigest()
        groups.setdefault(key, {"users": [], "texts": found})["users"].append(who)

    return groups, lone


def crates_section(groups, lone, what):
    out = []
    out.append(f"Rust crates\n===========\n{sum(len(g['users']) for g in groups.values()) + len(lone)} crates are linked into {what}. Each group below shares one licence text.\n")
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
    return out


def index_of(groups, lone, first):
    """The packages and the texts of a list. `first` are the entries that are
    not crates: (name, licence, repository, text or None). Returns the index
    and the texts by file name."""
    files = {}
    packages = []

    def keep(text):
        name = f"{len(files) + 1:03}.txt"
        files[name] = text.strip("\n") + "\n"
        return name

    own = {}
    for name, licence, repository, text in first:
        if text is not None and text not in own:
            own[text] = keep(text)
        packages.append({"name": name, "version": "", "license": licence, "repository": repository, "text": own.get(text, "")})
    crates = []
    for g in sorted(groups.values(), key=lambda g: g["users"][0]):
        name = keep("\n".join(f"[{n}]\n{text}\n" for n, text in g["texts"]))
        crates += [dict(u.package, text=name) for u in g["users"]]
    crates += [dict(u.package, text="") for u in lone]
    packages += sorted(crates, key=lambda c: (c["name"].lower(), c["version"]))
    return {"packages": packages}, files


def apache_text(groups):
    """The Apache License 2.0 as most crates ship it, for the libraries that name it and ship no file here."""
    seen = {}
    for g in groups.values():
        for name, text in g["texts"]:
            if "APACHE" in name.upper() and "Apache License" in text[:400] and "Version 2.0" in text[:400]:
                seen[text] = seen.get(text, 0) + 1
    return max(sorted(seen), key=lambda text: seen[text]) if seen else None


def index_files(index, files):
    """Every file of an index folder, by its path below the folder."""
    out = {"index.json": json.dumps(index, indent=1, sort_keys=True) + "\n"}
    out.update({f"texts/{name}": text for name, text in files.items()})
    return out


def read_tree(directory):
    """The index and the texts that are in a folder now."""
    have = {}
    for sub in ["", "texts"]:
        d = os.path.join(directory, sub)
        if not os.path.isdir(d):
            continue
        for name in sorted(os.listdir(d)):
            path = os.path.join(d, name)
            if os.path.isfile(path) and (sub == "texts" or name == "index.json"):
                with open(path, "r", encoding="utf-8", newline="") as f:
                    have[f"{sub}/{name}" if sub else name] = f.read()
    return have


def write_tree(directory, files):
    os.makedirs(os.path.join(directory, "texts"), exist_ok=True)
    for stale in set(read_tree(directory)) - set(files):
        os.remove(os.path.join(directory, stale))
    for name, text in files.items():
        with open(os.path.join(directory, name), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)


def write(path, out):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")


def android_text():
    groups, lone = collect(["srsendd-android"], "aarch64-linux-android")
    out = []
    out.append("srsendd\n=======\n" + MIT_LINE)
    out.append("JetBrains Mono (font)\n=====================\nCopyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono). SIL Open Font License 1.1.\n")
    with open(FONT_OFL, "r", encoding="utf-8") as f:
        out.append(f.read().strip("\n") + "\n")
    out.append("Android libraries\n=================\nAndroidX (core, activity, lifecycle, documentfile, camera, and WorkManager in the GitHub build), Jetpack Compose, Kotlin coroutines and ZXing core are used under the Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0). The Apache License text is included below with the Rust crates that use it.\n")
    out += crates_section(groups, lone, "the app")
    return out, len(groups), len(lone)


def android_index():
    groups, lone = collect(["srsendd-android"], "aarch64-linux-android")
    with open(FONT_OFL, "r", encoding="utf-8") as f:
        font = "Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono). SIL Open Font License 1.1.\n\n" + f.read()
    first = [
        ("srsendd", "MIT OR Apache-2.0", REPOSITORY, MIT_LINE),
        ("JetBrains Mono (font)", "OFL-1.1", "https://github.com/JetBrains/JetBrainsMono", font),
    ]
    apache = apache_text(groups)
    first += [(name, "Apache-2.0", url, apache) for name, url in ANDROID_LIBRARIES]
    return index_files(*index_of(groups, lone, first))


def cli_text(target):
    groups, lone = collect(["srsendd"], target)
    out = ["srsendd\n=======\n" + MIT_LINE,
           f"The crates below are linked into the srsendd program for {target}.\n"]
    out += crates_section(groups, lone, "this program")
    return out, len(groups), len(lone)


def web_text():
    groups, lone = {}, []
    for package in WEB_PACKAGES:
        g, l = collect([package], WEB_TARGET)
        for key, value in g.items():
            have = groups.setdefault(key, {"users": [], "texts": value["texts"]})
            have["users"] = sorted(set(have["users"]) | set(value["users"]))
        lone = sorted(set(lone) | set(l))
    out = ["srsendd\n=======\n" + MIT_LINE]
    for name, copyright, path in WEB_FONTS:
        out.append(f"{name} (font)\n{'=' * (len(name) + 7)}\n{copyright}. SIL Open Font License 1.1.\n")
        with open(os.path.join(ROOT, path), "r", encoding="utf-8") as f:
            out.append(f.read().strip("\n") + "\n")
    out += crates_section(groups, lone, "the WebAssembly files of the website and the web app")
    return out, len(groups), len(lone)


def web_index():
    groups, lone = {}, []
    for package in WEB_PACKAGES:
        g, l = collect([package], WEB_TARGET)
        for key, value in g.items():
            have = groups.setdefault(key, {"users": [], "texts": value["texts"]})
            have["users"] = sorted(set(have["users"]) | set(value["users"]))
        lone = sorted(set(lone) | set(l))
    first = [("srsendd", "MIT OR Apache-2.0", REPOSITORY, MIT_LINE)]
    for name, copyright, path in WEB_FONTS:
        with open(os.path.join(ROOT, path), "r", encoding="utf-8") as f:
            url = copyright[copyright.index("(") + 1:copyright.index(")")]
            first.append((f"{name} (font)", "OFL-1.1", url, f"{copyright}. SIL Open Font License 1.1.\n\n" + f.read()))
    return index_files(*index_of(groups, lone, first))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", nargs="?", default="android", choices=["android", "cli", "web", "check", "crates", "regenerate"])
    parser.add_argument("--target")
    parser.add_argument("--out")
    args = parser.parse_args()
    if args.mode == "android":
        out, groups, lone = android_text()
        write(args.out or ANDROID_OUT, out)
        print(f"wrote {args.out or ANDROID_OUT}: {groups} text groups, {lone} without a file", file=sys.stderr)
    elif args.mode == "cli":
        out, groups, lone = cli_text(args.target)
        write(args.out, out)
        print(f"wrote {args.out}: {groups} text groups, {lone} without a file", file=sys.stderr)
    elif args.mode == "web":
        out, groups, lone = web_text()
        write(args.out or WEB_OUT, out)
        print(f"wrote {args.out or WEB_OUT}: {groups} text groups, {lone} without a file", file=sys.stderr)
    elif args.mode == "crates":
        # The committed crate list of one command line target.
        lines = crate_lines(["srsendd"], args.target)
        write(args.out or os.path.join(ROOT, f"licenses/cli-{args.target}.crates"), lines)
    elif args.mode == "regenerate":
        # Everything that is committed.
        os.makedirs(os.path.join(ROOT, "licenses"), exist_ok=True)
        for target in CLI_TARGETS:
            write(os.path.join(ROOT, f"licenses/cli-{target}.crates"), crate_lines(["srsendd"], target))
        write(WEB_OUT, web_text()[0])
        write(ANDROID_OUT, android_text()[0])
        write_tree(WEB_INDEX, web_index())
        write_tree(ANDROID_INDEX, android_index())
    else:
        check()


def check():
    """Fails when a committed list is not what the lock file gives now."""
    stale = []
    os.makedirs(os.path.join(ROOT, "licenses"), exist_ok=True)
    for target in CLI_TARGETS:
        path = os.path.join(ROOT, f"licenses/cli-{target}.crates")
        want = "\n".join(crate_lines(["srsendd"], target)) + "\n"
        have = open(path, encoding="utf-8").read() if os.path.exists(path) else None
        if have != want:
            stale.append(f"licenses/cli-{target}.crates")
    out, _, _ = web_text()
    want = "\n".join(out) + "\n"
    have = open(WEB_OUT, encoding="utf-8").read() if os.path.exists(WEB_OUT) else None
    if have != want:
        stale.append("web/content/third-party-licenses.txt")
    out, _, _ = android_text()
    want = "\n".join(out) + "\n"
    have = open(ANDROID_OUT, encoding="utf-8").read() if os.path.exists(ANDROID_OUT) else None
    if have != want:
        stale.append("apps/android/app/src/main/assets/open-source-licenses.txt")
    for directory, want in [(WEB_INDEX, web_index()), (ANDROID_INDEX, android_index())]:
        if read_tree(directory) != want:
            stale.append(os.path.relpath(directory, ROOT) + "/ (index.json and texts)")
    if stale:
        print("out of date: " + ", ".join(stale), file=sys.stderr)
        print("regenerate them: python3 apps/android/scripts/licenses.py regenerate", file=sys.stderr)
        sys.exit(1)
    print("the licence lists are current", file=sys.stderr)


main()
