#!/usr/bin/env python3
"""Checks that the code of an APK still has what the Rust library calls by name.

    dex-check.py DEXDUMP APK NATIVE_FUNCTION...

The library calls onEvent of Native.Listener and open of Native.Opener, and the
app calls the native functions of Native. A shrinker that removed or renamed
one of them would break the app only when it runs.
"""
import re
import subprocess
import sys
import tempfile
import zipfile

NATIVE = "Lid/sentrixgroup/srsendd/Native;"
CALLED = {
    "Lid/sentrixgroup/srsendd/Native$Listener;": ("onEvent", "(JILjava/lang/String;Ljava/lang/String;JJ)V"),
    "Lid/sentrixgroup/srsendd/Native$Opener;": ("open", "(I)I"),
}


def classes(dexdump, apk):
    """Each class: its interfaces and its methods as (name, type) -> access."""
    out = {}
    with zipfile.ZipFile(apk) as z, tempfile.TemporaryDirectory() as tmp:
        for dex in [n for n in z.namelist() if re.fullmatch(r"classes\d*\.dex", n)]:
            text = subprocess.run([dexdump, z.extract(dex, tmp)], capture_output=True, text=True, check=True).stdout
            cls = name = kind = None
            for line in text.splitlines():
                line = line.strip()
                if m := re.match(r"Class descriptor\s*: '(.+)'", line):
                    cls = out.setdefault(m[1], {"interfaces": set(), "methods": {}})
                elif cls is None:
                    continue
                elif m := re.match(r"#\d+\s*: '(L.+;)'", line):
                    cls["interfaces"].add(m[1])
                elif m := re.match(r"name\s*: '(.+)'", line):
                    name = m[1]
                elif m := re.match(r"type\s*: '(.+)'", line):
                    kind = m[1]
                elif (m := re.match(r"access\s*: \S+ \((.*)\)", line)) and name:
                    cls["methods"][(name, kind)] = m[1]
                    name = None
    return out


def main():
    dexdump, apk, natives = sys.argv[1], sys.argv[2], sys.argv[3:]
    found = classes(dexdump, apk)
    bad = []
    if not natives:
        bad.append("no native function was named")
    for f in natives:
        if not any(n == f and "NATIVE" in access for (n, _), access in found.get(NATIVE, {"methods": {}})["methods"].items()):
            bad.append(f"Native.{f} is not a native function in the APK")
    for interface, method in CALLED.items():
        if method not in found.get(interface, {"methods": {}})["methods"]:
            bad.append(f"{interface} has no {method[0]}{method[1]}")
        users = [c for c, v in found.items() if interface in v["interfaces"]]
        if not users:
            bad.append(f"nothing implements {interface}")
        for c in users:
            if method not in found[c]["methods"]:
                bad.append(f"{c} has no {method[0]}{method[1]}")
    for line in bad:
        print("dex-check:", line)
    if bad:
        sys.exit(1)
    print(f"dex-check: {len(natives)} native functions, onEvent and open are in the APK")


main()
