#!/usr/bin/env python3
"""Runs the trial app on two emulators against each other and says how it went.

    run.py <serial a> <serial b> <out folder>

Needs the APK built with -PemulatorTest on both. The code of a QR page is never
printed and never in a screenshot.
"""
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

APP = "id.sentrixgroup.srsendd.trial"
HOST, GUEST = "Kirim lewat QR", "Scan QR dari HP lain"
FIND, SEEN = "Cari di sekitar", "Terlihat di sekitar"
SMALL, LARGE = 20_000_000, 200_000_000


class Failed(Exception):
    pass


class Phone:
    def __init__(self, serial, name):
        self.serial, self.name = serial, name
        self.api = int(self.sh("getprop ro.build.version.sdk"))

    def adb(self, *args, data=None, timeout=60):
        r = subprocess.run(["adb", "-s", self.serial, *args], input=data, capture_output=True, timeout=timeout)
        return r.stdout

    def sh(self, command, data=None, timeout=60):
        return self.adb("shell", command, data=data, timeout=timeout).decode(errors="replace").strip()

    def read(self, name):
        return self.sh(f"run-as {APP} sh -c 'cat files/{name} 2>/dev/null'")

    def put(self, name, text):
        self.sh(f"run-as {APP} sh -c 'mkdir -p files; cat > files/{name}'", data=text.encode())

    def nodes(self):
        self.sh("rm -f /sdcard/w.xml; uiautomator dump /sdcard/w.xml")
        return nodes_of(self.sh("cat /sdcard/w.xml 2>/dev/null"))

    def tap(self, what, wait=30):
        """Taps the first node whose text or resource id is, or begins with, one of [what]."""
        what = (what,) if isinstance(what, str) else what
        end = time.time() + wait
        turn = 0
        while time.time() < end:
            hit = find(self.nodes(), what)
            if hit:
                self.sh(f"input tap {hit[0]} {hit[1]}")
                return True
            turn += 1
            if turn % 3 == 0:
                # It may be below the edge, or above it.
                y = (1500, 600) if turn % 6 else (600, 1500)
                self.sh(f"input swipe 500 {y[0]} 500 {y[1]} 300")
            time.sleep(0.5)
        return False

    def need(self, what, wait=30):
        if not self.tap(what, wait):
            raise Failed(f"{self.name}: not on the screen: {what}")

    def fresh(self, size=SMALL, allow=True):
        self.sh(f"am force-stop {APP}")
        self.sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        for p in permissions(self.api):
            self.sh(f"pm {'grant' if allow else 'revoke'} {APP} {p}")
            if not allow:
                self.sh(f"pm clear-permission-flags {APP} {p} user-set user-fixed")
        self.sh(f"run-as {APP} sh -c 'rm -f files/*.txt'")
        self.put("bytes.txt", str(size))
        self.sh(f"am start -W -n {APP}/.MainActivity")

    def location(self, on):
        self.sh(f"cmd location set-location-enabled {'true' if on else 'false'}")
        self.sh(f"settings put secure location_mode {3 if on else 0}")

    def shot(self, out, name):
        if "Meet" in self.read("step.txt") and self.read("ticket.txt"):
            return
        png = self.adb("exec-out", "screencap", "-p")
        (out / f"{name}-{self.name}.png").write_bytes(png)

    def group(self):
        """Whether there is a group: its network card has an address."""
        return bool(re.search(r"p2p[^\n]*inet |^\d+: p2p\S*\s+inet ", self.sh("ip -4 -o addr show"), re.M))


def permissions(api):
    if api >= 33:
        return ["android.permission.NEARBY_WIFI_DEVICES"]
    return ["android.permission.ACCESS_FINE_LOCATION", "android.permission.ACCESS_COARSE_LOCATION"]


def nodes_of(text):
    at = text.find("<?xml")
    try:
        return list(ET.fromstring(text[at:]).iter("node")) if at >= 0 else []
    except ET.ParseError:
        return []


def find(nodes, what):
    for w in what:
        for n in nodes:
            text, rid = n.get("text", ""), n.get("resource-id", "")
            if text.lower() == w.lower() or rid.endswith(":id/" + w) or len(w) > 12 and text.startswith(w):
                x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds")))
                if x2 > x1 and y2 > y1:
                    return (x1 + x2) // 2, (y1 + y2) // 2
    return None


def good(result):
    m = re.search(r"Berhasil: (\d+) dari (\d+)", result)
    return (int(m.group(1)), int(m.group(2))) if m else (0, 0)


def start(a, b, way, five):
    """[a] is the one that counts the rounds."""
    if five:
        a.need("Ulangi 5 kali")
    if way == "qr":
        a.need(HOST)
        end = time.time() + 90
        while "Meet" not in a.read("step.txt"):
            if time.time() > end or a.read("result.txt"):
                return
            time.sleep(0.5)
        b.need(GUEST)
        b.put("scan.txt", a.read("ticket.txt"))
    else:
        for phone, button in ((b, SEEN), (a, FIND)):
            phone.need(button)
            # Only before Android 13, with Location off.
            if phone.api < 33 and "0" == phone.sh("settings get secure location_mode"):
                phone.need("Tetap coba")


def follow(a, b, way, limit, answer=("Accept", "Terima"), on_data=None, ends=None):
    """Until both, or the ones in [ends], have a result. Answers the invitation of the system on the way."""
    ends = ends or (a, b)
    tapped = False
    done = False
    end = time.time() + limit
    while time.time() < end:
        if all(p.read("result.txt") for p in ends):
            return True
        step = a.read("step.txt")
        if on_data and not done and "Data" in step:
            on_data()
            done = True
        if way == "list":
            if not tapped and "Search" in step:
                # The button with the name: the model of the other emulator and a number.
                model = b.sh("getprop ro.product.model")
                hit = next((n for n in a.nodes() if re.fullmatch(re.escape(model) + r" \d\d", n.get("text", ""))), None)
                if hit is not None:
                    x1, y1, x2, y2 = map(int, re.findall(r"\d+", hit.get("bounds")))
                    a.sh(f"input tap {(x1 + x2) // 2} {(y1 + y2) // 2}")
                    tapped = True
            if "Invite" in step or "Wait" in b.read("step.txt"):
                hit = find(b.nodes(), answer)
                if hit:
                    b.sh(f"input tap {hit[0]} {hit[1]}")
        time.sleep(0.2 if on_data and not done else 1)
    return False


class Report:
    def __init__(self, out):
        self.out, self.lines, self.bad = out, [], 0

    def say(self, name, ok, text):
        """[ok]: None for what is only measured."""
        word = "MEASURED" if ok is None else "PASS" if ok else "FAIL"
        self.bad += ok is False
        line = f"{word}: {name}: {text}"
        print(line, flush=True)
        self.lines.append(line)
        (self.out / "summary.md").write_text("### Two emulators\n\n" + "\n".join(f"- {x}" for x in self.lines) + "\n")

    def keep(self, name, *phones):
        for p in phones:
            (self.out / f"{name}-{p.name}.txt").write_text(p.read("result.txt") + "\n")
            p.shot(self.out, name)


def gone(*phones):
    for _ in range(20):
        if not any(p.group() for p in phones):
            return True
        time.sleep(1)
    return False


def main():
    a, b = Phone(sys.argv[1], "a"), Phone(sys.argv[2], "b")
    out = Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    report = Report(out)
    for p in (a, b):
        p.sh("settings put global hide_error_dialogs 1; svc wifi enable; locksettings set-disabled true")
        p.location(True)
        if "true" not in p.sh("pm has-feature android.hardware.wifi.direct"):
            report.say("start", False, f"emulator {p.name} has no Wi-Fi Direct: nothing can be proven here")
            return 1

    def case(name, work):
        try:
            work(name)
        except (Failed, subprocess.TimeoutExpired) as e:
            report.say(name, False, str(e)[:200])
            report.keep(name, a, b)
        for p in (a, b):
            p.location(True)

    def five(x, y, way):
        def work(name):
            x.fresh()
            y.fresh()
            start(x, y, way, True)
            time.sleep(3)
            x.shot(out, name + "-running")
            y.shot(out, name + "-running")
            ended = follow(x, y, way, 1200)
            report.keep(name, x, y)
            n, of = good(x.read("result.txt"))
            clean = gone(x, y)
            report.say(name, ended and n == of == 5 and clean, f"{n} of 5 good, both ended: {ended}, group gone: {clean}")
        return work

    for way in ("qr", "list"):
        case(f"{way}-a-to-b", five(a, b, way))
        case(f"{way}-b-to-a", five(b, a, way))

    def refused(name):
        a.fresh(allow=False)
        a.need(FIND)
        a.need(("permission_deny_button", "Don’t allow", "Deny"))
        time.sleep(1)
        said = find(a.nodes(), ("Izin ditolak",)) is not None
        a.shot(out, name)
        report.say(name, said, f"the app says it in words: {said}")

    case("permission-refused", refused)

    def declined(name):
        a.fresh()
        b.fresh()
        start(a, b, "list", False)
        ended = follow(a, b, "list", 400, answer=("Decline", "Tolak"), ends=(a,))
        text = a.read("result.txt")
        b.tap("Batal", 15)
        time.sleep(5)
        report.keep(name, a, b)
        clean = gone(a, b)
        why = re.search(r"Percobaan 1: (.*)", text)
        report.say(name, ended and good(text)[0] == 0 and clean, f"ended: {ended}, it says: {why and why.group(1)}, group gone: {clean}")

    case("invitation-declined", declined)

    for way in ("qr", "list"):
        def dark(name, way=way):
            for p in (a, b):
                p.fresh()
                p.location(False)
            start(a, b, way, False)
            ended = follow(a, b, way, 500, ends=(a,))
            b.tap("Batal", 5)
            time.sleep(5)
            report.keep(name, a, b)
            clean = gone(a, b)
            # Whether it works is what we want to know. That it ends and clears up is a must.
            report.say(name, None if ended and clean else False, f"good: {good(a.read('result.txt'))[0]} of 1, ended: {ended}, group gone: {clean}")
        case(f"location-off-{way}", dark)

    for way in ("qr", "list"):
        def vanish(name, way=way):
            a.fresh(LARGE)
            b.fresh(LARGE)
            start(a, b, way, False)
            hit = []

            def kill():
                b.sh(f"am force-stop {APP}")
                hit.append(1)

            ended = follow(a, b, way, 500, on_data=kill, ends=(a,))
            text = a.read("result.txt")
            report.keep(name, a)
            failed = good(text)[0] == 0
            clean = gone(a)
            # What the killed one left behind is cleared up at its next start.
            a.fresh()
            b.fresh()
            start(a, b, "qr", False)
            again = follow(a, b, "qr", 400) and good(a.read("result.txt"))[0] == 1
            report.keep(name + "-again", a, b)
            report.say(name, bool(hit) and ended and failed and clean and again,
                       f"killed in the data: {bool(hit)}, the other ended: {ended}, as a failure: {failed}, group gone: {clean}, next run good: {again}")
        case(f"peer-vanishes-{way}", vanish)

    def dark_screen(name):
        a.fresh(LARGE)
        b.fresh(LARGE)
        start(a, b, "qr", False)
        ended = follow(a, b, "qr", 900, on_data=lambda: (a.sh("input keyevent KEYCODE_SLEEP"), b.sh("input keyevent KEYCODE_SLEEP")))
        for p in (a, b):
            p.sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        report.keep(name, a, b)
        text = a.read("result.txt")
        off = "Layar mati selama data: ya" in text
        report.say(name, ended and off and good(text)[0] == 1, f"ended: {ended}, screen was off: {off}, good: {good(text)[0]} of 1")

    case("screen-off", dark_screen)
    return 1 if report.bad else 0


if __name__ == "__main__":
    sys.exit(main())
