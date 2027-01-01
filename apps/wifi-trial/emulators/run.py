#!/usr/bin/env python3
"""Runs the trial app on two emulators against each other and says how it went.

    run.py <serial a> <serial b> <out folder>

Needs the APK built with -PemulatorTest on both. The code of a QR page is never
printed and never in a screenshot.
"""
import collections
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

APP = "id.sentrixgroup.srsendd.trial"
HOST, GUEST = "Kirim lewat QR", "Scan QR dari HP lain"
FIND, SEEN = "Cari di sekitar", "Terlihat di sekitar"
SMALL, LARGE = 5_000_000, 200_000_000


class Failed(Exception):
    pass


LOGS = Path(sys.argv[3]).parent / "logs" if len(sys.argv) > 3 else None


def radio_dead():
    """The simulated Wi-Fi of the emulator can break down for good. That says nothing about the app."""
    return any("Netsim Wifi" in t and "is gone" in t for t in (p.read_text(errors="replace") for p in LOGS.glob("emulator-?.txt")))


STUCK = re.compile(r"(isn.t responding|keeps stopping|has stopped)", re.I)
LOG_TAGS = "wpa_supplicant:V WifiP2pService:V WifiP2pNative:V WifiP2pMonitor:V SupplicantP2pIfaceHal:V SupplicantP2pIfaceCallback:V SupplicantP2pIfaceCallbackHidlImpl:V SupplicantP2pIfaceCallbackAidlImpl:V *:S"


def plain(line):
    """A log line without anything that names a device, a network or a secret. None: not to be kept at all."""
    if re.search(r"pass|psk|pin\b|key|hexdump|ssid|token", line, re.I):
        return None
    line = re.sub(r"(?i)\b(?:[0-9a-f]{2}:){5}[0-9a-f]{2}\b", "<addr>", line)
    line = re.sub(r"(?i)(?<![\w:])[0-9a-f]{0,4}(?::[0-9a-f]{0,4}){3,}", "<ip6>", line)
    line = re.sub(r"DIRECT-\S*", "<group>", line)
    line = re.sub(r"'[^']*'|\"[^\"]*\"", "<text>", line)
    line = re.sub(r"(?i)(name|device|model|serial|manufacturer)\s*[=:].*", r"\1=<cut>", line)
    line = re.sub(r"\b\d+\.\d+\.\d+\.\d+\b", "<ip>", line)
    line = re.sub(r"(?i)\b(0x)?[0-9a-f]{8,}\b", "<hex>", line)
    line = re.sub(r"(?i)(android_\w+|sdk_gphone\w*)", "<name>", line)
    return re.sub(r"\d{5,}", "#", line)[:160]


class Phone:
    def __init__(self, serial, name):
        self.serial, self.name = serial, name
        self.stuck = 0
        self.api = int(self.sh("getprop ro.build.version.sdk"))

    def adb(self, *args, data=None, timeout=60):
        r = subprocess.run(["adb", "-s", self.serial, *args], input=data, capture_output=True, timeout=timeout)
        return r.stdout

    def sh(self, command, data=None, timeout=60):
        return self.adb("shell", command, data=data, timeout=timeout).decode(errors="replace").strip()

    def read(self, name):
        return self.sh(f"run-as {APP} sh -c 'cat files/{name} 2>/dev/null'")

    def put(self, name, text):
        # In one go: the app looks for it all the time and must not read half of it.
        self.sh(f"run-as {APP} sh -c 'mkdir -p files; cat > files/{name}.new; mv files/{name}.new files/{name}'", data=text.encode())

    def nodes(self):
        self.sh("rm -f /sdcard/w.xml; uiautomator dump /sdcard/w.xml")
        nodes = nodes_of(self.sh("cat /sdcard/w.xml 2>/dev/null"))
        texts = [n.get("text", "") for n in nodes]
        if "No location access" in texts:
            # Android 16 says so over the app when Location goes off.
            hit = find(nodes, ("Close",))
            if hit:
                self.sh(f"input tap {hit[0]} {hit[1]}")
            return []
        if not any(STUCK.search(t) for t in texts):
            return nodes
        # A slow emulator, not the app: the window of the system lies over everything.
        self.stuck += 1
        hit = find(nodes, ("Wait", "aerr_wait", "Close app", "aerr_close", "OK"))
        if hit:
            self.sh(f"input tap {hit[0]} {hit[1]}")
        return []

    def settle(self, limit=300):
        """Until the start page of the system has been in front, with nothing over it, for a while."""
        end = time.time() + limit
        calm = 0
        while time.time() < end and calm < 4:
            self.sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
            nodes = self.nodes()
            front = self.sh("dumpsys window | grep mCurrentFocus")
            calm = calm + 1 if nodes and "auncher" in front else 0
            if not calm:
                self.sh("input keyevent KEYCODE_HOME")
            time.sleep(5)
        return calm >= 4

    def log(self, out, name):
        """How often the Wi-Fi Direct of the system said what, without names, addresses or secrets."""
        text = self.adb("logcat", "-d", "-v", "tag", "-s", *LOG_TAGS.split()).decode(errors="replace")
        count = collections.Counter(x for x in map(plain, text.splitlines()) if x and "p2p" in x.lower() and not re.search(r"P2P: ( ?\*|Attribute|Parsing|Config Methods|Primary Device)|radio.?work|WifiP2pService:  ", x))
        (out / f"{name}-{self.name}-log.txt").write_text("".join(f"{n}x {x}\n" for x, n in count.most_common(150)))
        return count

    def network(self, out, name):
        """In the order of time: what the system did with the address of the group, beside the steps of the app."""
        lines = self.read("steps.txt").splitlines()
        tags = "Tethering:V IpServer:V WifiP2pService:I wpa_supplicant:I *:S"
        log = self.adb("logcat", "-d", "-v", "time", "-s", *tags.split()).decode(errors="replace").splitlines()
        # Without the day, as the app writes it.
        lines += [re.sub(r"^\d\d-\d\d ", "", x) for x in log if re.search(r"GROUP-|AP-STA|ether|IpServer|owner address|INVITATION", x)]
        dump = self.sh("dumpsys tethering 2>/dev/null") or self.sh("dumpsys connectivity tethering")
        text = [x for x in map(plain, sorted(lines)) if x] + ["", "dumpsys"] + [x for x in map(plain, dump.splitlines()[-250:]) if x]
        (out / f"{name}-{self.name}-net.txt").write_text("\n".join(text) + "\n")

    def cards(self):
        """The network cards of Wi-Fi Direct right now, without addresses."""
        found = []
        for line in self.sh("ip -o link show").splitlines():
            m = re.match(r"\d+: (p2p[^:@]*)\S* <([^>]*)>", line)
            if m:
                n = len(re.findall(r"inet ", self.sh(f"ip -4 -o addr show dev {m.group(1)}")))
                found.append(f"{m.group(1)} [{m.group(2)}] IPv4: {n}")
        return "; ".join(found) or "no card"

    def remade(self):
        """How often the system made the page of the app anew since the log was cleared."""
        text = self.adb("logcat", "-d", "-b", "events").decode(errors="replace")
        return sum("relaunch" in x and APP in x for x in text.splitlines())

    def state(self):
        """For a page that hangs: what the system thinks of it, without texts."""
        page = re.search(r"state=(\w+)", self.sh(f"dumpsys activity activities | grep -A40 '{APP}/.MainActivity' | grep -m1 'state='"))
        crash = re.findall(r"\b[\w.]+(?:Exception|Error)\b", self.sh("logcat -d -b crash"))
        front = APP in self.sh("dumpsys window | grep mCurrentFocus")
        return f"process: {bool(self.sh(f'pidof {APP}'))}, page: {page and page.group(1)}, in front: {front}, crashes: {sorted(set(crash))[:4]}"

    def forget_log(self):
        self.sh("logcat -b all -c")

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
        self.sh(f"run-as {APP} sh -c 'rm -f files/*.txt files/*.new'")
        self.put("bytes.txt", str(size))
        self.forget_log()
        self.sh(f"am start -W -n {APP}/.MainActivity")
        end = time.time() + 120
        turn = 0
        while not find(self.nodes(), (HOST,)):
            if time.time() > end:
                raise Failed(f"{self.name}: the app does not open")
            turn += 1
            if turn % 5 == 0:
                # A system that is still busy with its own start may have put its start page in front.
                self.sh(f"am start -W -n {APP}/.MainActivity")
            time.sleep(1)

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

    def press(phone, button):
        phone.need(button)
        # Only before Android 13, with Location off.
        if phone.api < 33 and "0" == phone.sh("settings get secure location_mode"):
            phone.need("Tetap coba")

    if way == "qr":
        press(a, HOST)
        end = time.time() + 90
        while "Meet" not in a.read("step.txt"):
            if time.time() > end or a.read("result.txt"):
                raise Failed("the one that sends never showed its code")
            time.sleep(0.5)
        press(b, GUEST)
        b.put("scan.txt", a.read("ticket.txt"))
        end = time.time() + 60
        while not b.read("step.txt"):
            if time.time() > end:
                raise Failed(f"the one that scans never began: {b.state()}")
            time.sleep(1)
    else:
        for phone, button in ((b, SEEN), (a, FIND)):
            press(phone, button)


def follow(a, b, way, limit, answer=("Accept", "Terima"), on_data=None, ends=None):
    """Until both, or the ones in [ends], have a result. Answers the invitation of the system on the way."""
    ends = ends or (a, b)
    tapped = False
    done = False
    follow.answered = 0
    follow.data = False
    follow.cards = []
    since = {}
    end = time.time() + limit
    while time.time() < end:
        if all(p.read("result.txt") for p in ends):
            return True
        if radio_dead():
            return False
        step = a.read("step.txt")
        for p in (a, b) if a.api < 33 else ():
            now = p.read("step.txt")
            if "Address" not in now:
                since.pop(p.name, None)
            elif time.time() - since.setdefault(p.name, time.time()) > 2 and len(follow.cards) < 12:
                follow.cards.append(f"{p.name} {now}: {p.cards()}")
        follow.data = follow.data or "Data" in step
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
                    follow.answered += 1
        time.sleep(0.2 if on_data and not done else 1)
    return False


class Report:
    def __init__(self, out):
        self.out, self.lines, self.bad = out, [], 0

    def say(self, name, ok, text):
        """[ok]: None for what is only measured, a word for what the test never got to. That is never good."""
        word = ok if isinstance(ok, str) else "MEASURED" if ok is None else "PASS" if ok else "FAIL"
        self.bad += ok is False or isinstance(ok, str)
        line = f"{word}: {name}: {text}"
        print(line, flush=True)
        self.lines.append(line)
        (self.out / "summary.md").write_text("### Two emulators\n\n" + "\n".join(f"- {x}" for x in self.lines) + "\n")

    def keep(self, name, *phones):
        for p in phones:
            (self.out / f"{name}-{p.name}.txt").write_text(p.read("result.txt") + "\n")
            p.shot(self.out, name)
            p.log(self.out, name)
            p.network(self.out, name)


MISSED = "NOT REACHED"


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
        p.sh("settings put global hide_error_dialogs 1; settings put system screen_off_timeout 1800000; svc power stayon true; logcat -G 16M; svc wifi enable; locksettings set-disabled true")
        p.location(True)
        if "true" not in p.sh("pm has-feature android.hardware.wifi.direct"):
            report.say("start", False, f"emulator {p.name} has no Wi-Fi Direct: nothing can be proven here")
            return 1
        calm = p.settle()
        report.say(f"settled-{p.name}", None if calm else False, f"start page in front: {calm}, windows of a stuck system closed: {p.stuck}")
    if a.api < 32:
        for p in (a, b):
            p.fresh()
    else:
        # The first start of the app falls into the work that the system does after its own start.
        for p in (a, b):
            p.fresh()
        time.sleep(30)
        for p in (a, b):
            p.sh("input keyevent KEYCODE_HOME")
            report.say(f"still-settled-{p.name}", None if p.settle() else False, f"page made anew meanwhile: {p.remade()}, {p.state()}")

    def case(name, work):
        for turn in range(3):
            at, bad = len(report.lines), report.bad
            try:
                work(name)
            except (Failed, subprocess.TimeoutExpired) as e:
                report.say(name, False, str(e)[:200])
                try:
                    report.keep(name, a, b)
                except subprocess.TimeoutExpired:
                    pass
            if not radio_dead():
                break
            # What came out of it counts for nothing, good or bad.
            del report.lines[at:]
            report.bad = bad
            report.say(f"{name}-radio", None, "the simulated radio of the emulators broke down, both are started anew")
            again = subprocess.run([str(Path(__file__).with_name("start.sh")), str(a.api), str(LOGS), "again"], capture_output=True, timeout=1500)
            if again.returncode:
                raise SystemExit("the emulators do not start again")
            for p in (a, b):
                p.sh("settings put global hide_error_dialogs 1; svc power stayon true; logcat -G 16M; svc wifi enable")
                p.settle()
        else:
            report.say(name, MISSED, "the simulated radio broke down three times")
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
            other = y.read("result.txt")
            # Both have to tell the same: as many good rounds, each with the number that the sender gave it.
            rounds = [int(k) for k in re.findall(r"Putaran di HP pengirim: (\d+)", other)]
            same = n == good(other)[0] and rounds == sorted(rounds)
            again = sum(map(int, re.findall(r"grup diulang (\d+) kali", x.read("result.txt") + other)))
            clean = gone(x, y)
            text = f"{n} of 5 good, the other one says {good(other)[0]} in rounds {rounds}, in step: {same}, groups made or joined again: {again}, both ended: {ended}, group gone: {clean}, page made anew: {x.remade()} and {y.remade()}"
            unnamed = (x.read("result.txt") + other).count("Sistem tidak menyebut alamat grup")
            if unnamed:
                text += f", address not named by the system: {unnamed} times"
            if follow.cards:
                text += ", no address yet: " + " | ".join(follow.cards)
            report.say(name, MISSED if way == "list" and not follow.answered else ended and n == of == 5 and same and clean, text)
        return work

    def remade(name):
        """An overlay comes on, like the colours after the start of Android 12: the page is made anew, and the run has to go on."""
        bars = "com.android.internal.systemui.navbar.threebutton"
        a.fresh()
        b.fresh()
        before = a.remade() + b.remade()
        start(a, b, "qr", False)
        for p in (a, b):
            p.sh(f"cmd overlay enable {bars}")
        ended = follow(a, b, "qr", 400)
        count = a.remade() + b.remade() - before
        report.keep(name, a, b)
        for p in (a, b):
            p.sh(f"cmd overlay disable {bars}; cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.gestural")
        report.say(name, MISSED if not count else ended and good(a.read("result.txt"))[0] == 1, f"page made anew: {count}, ended: {ended}, good: {good(a.read('result.txt'))[0]} of 1")

    if a.api < 32:
        # These images lose Wi-Fi Direct for good as soon as the app was closed once: only one try, of the way that tells more.
        def old(name):
            start(a, b, "list", False)
            ended = follow(a, b, "list", 400)
            report.keep(name, a, b)
            saw = [re.findall(r"terlihat: (\d+), jawaban layanan: (\d+)", p.read("result.txt")) for p in (a, b)]
            report.say(name, None, f"good: {good(a.read('result.txt'))[0]} of 1, both ended: {ended}, devices and answers seen: {saw}, invitation answered: {follow.answered}")
        case("list-once", old)
        return 1 if report.bad else 0

    for way in ("qr", "list"):
        case(f"{way}-a-to-b", five(a, b, way))
        case(f"{way}-b-to-a", five(b, a, way))

        if way == "qr" and not any(re.search(r": [1-5] of 5 good", x) for x in report.lines):
            report.say("rest", MISSED, "these two emulators do not reach each other at all")
            return 1

    case("page-made-anew", remade)

    if a.api == 32:
        # Here the address of the group was missing in some rounds: many more of them.
        for n in (2, 3):
            case(f"list-a-to-b-{n}", five(a, b, "list"))
            case(f"list-b-to-a-{n}", five(b, a, "list"))

    for way in ("qr", "list"):
        def blind(name, way=way):
            """The network card of the group looks empty once: both have to do the round again."""
            for p in (a, b):
                p.fresh()
                p.put("blind.txt", "1")
            start(a, b, way, False)
            ended = follow(a, b, way, 400)
            report.keep(name, a, b)
            text = a.read("result.txt") + b.read("result.txt")
            hit = "tidak punya alamat" in text
            good_ones = [good(p.read("result.txt"))[0] for p in (a, b)]
            report.say(name, MISSED if not hit else ended and good_ones == [1, 1], f"no address once: {hit}, both ended: {ended}, good: {good_ones}")
        case(f"no-address-{way}", blind)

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
        answered = follow.answered
        text = a.read("result.txt")
        b.tap("Batal", 15)
        time.sleep(5)
        report.keep(name, a, b)
        clean = gone(a, b)
        why = re.search(r"Percobaan 1: (.*)", text)
        report.say(name, MISSED if not answered else ended and good(text)[0] == 0 and clean, f"invitation refused: {answered}, ended: {ended}, it says: {why and why.group(1)}, group gone: {clean}")

    case("invitation-declined", declined)

    for way in ("qr", "list"):
        def dark(name, way=way):
            for p in (a, b):
                p.fresh()
                p.location(False)
            try:
                start(a, b, way, False)
            except Failed:
                # No group without Location: an answer too, if the app says so.
                if not a.read("result.txt"):
                    raise
            ended = follow(a, b, way, 500, ends=(a,))
            b.tap("Batal", 5)
            time.sleep(5)
            report.keep(name, a, b)
            clean = gone(a, b)
            # Whether it works is what we want to know. That it ends and clears up is a must.
            report.say(name, False if not (ended and clean) else None, f"good: {good(a.read('result.txt'))[0]} of 1, ended: {ended}, group gone: {clean}")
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
            report.say(name, MISSED if not hit else ended and failed and clean and again,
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
        report.say(name, MISSED if not off else ended and good(text)[0] == 1, f"ended: {ended}, screen was off: {off}, good: {good(text)[0]} of 1")

    case("screen-off", dark_screen)
    return 1 if report.bad else 0


if __name__ == "__main__":
    sys.exit(main())
