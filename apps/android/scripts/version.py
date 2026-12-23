#!/usr/bin/env python3
"""The version of a release, from one place: [workspace.package] in Cargo.toml.

    python3 apps/android/scripts/version.py name     prints 0.1.0
    python3 apps/android/scripts/version.py code     prints the Android versionCode
    python3 apps/android/scripts/version.py check    fails when a manifest disagrees
    python3 apps/android/scripts/version.py test     checks that versionCode always rises

The Android versionCode must grow with every release, and Android refuses an
update whose code is not higher. It is derived from the version so that nobody
has to remember to bump it: major * 1,000,000 + minor * 10,000 + patch * 100 +
build, where build is 0 for a release and 1 to 99 for a pre-release or a
rebuild of the same version. build.gradle.kts computes the same number from the
same file (and the release workflow compares it with the APK it built).
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))


def workspace_version():
    text = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    block = text.split("[workspace.package]", 1)[1].split("\n[", 1)[0]
    return re.search(r'^version\s*=\s*"([^"]+)"', block, re.M).group(1)


def code(version, build=0):
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", version)
    if not m:
        raise SystemExit(f"not a plain MAJOR.MINOR.PATCH version: {version}")
    major, minor, patch = map(int, m.groups())
    if minor > 99 or patch > 99 or build > 99 or major > 2000:
        raise SystemExit(f"{version} does not fit the versionCode scheme")
    return major * 1_000_000 + minor * 10_000 + patch * 100 + build


def check():
    version = workspace_version()
    bad = []
    for path in ("fuzz/Cargo.toml",):
        text = open(os.path.join(ROOT, path), encoding="utf-8").read()
        found = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M).group(1)
        if found != version:
            bad.append(f"{path} has {found}, the workspace has {version}")
    top = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    for name, found in re.findall(r'^(srsendd-[a-z]+)\s*=\s*\{[^}]*version\s*=\s*"([^"]+)"', top, re.M):
        if found != version:
            bad.append(f"Cargo.toml depends on {name} {found}, the workspace has {version}")
    if bad:
        raise SystemExit("\n".join(bad))
    print(f"all manifests say {version}, versionCode {code(version)}")


def test():
    order = ["0.0.0", "0.1.0", "0.1.1", "0.2.0", "0.10.0", "0.99.99", "1.0.0", "1.2.3", "2.0.0"]
    codes = [code(v) for v in order]
    assert codes == sorted(set(codes)), codes
    assert code("0.1.0") == 10_000 and code("1.2.3") == 1_020_300
    assert code("0.1.0") < code("0.1.0", 1) < code("0.1.1")
    print("versionCode rises with the version")


if __name__ == "__main__":
    {"name": lambda: print(workspace_version()), "code": lambda: print(code(workspace_version())),
     "check": check, "test": test}[sys.argv[1]]()
