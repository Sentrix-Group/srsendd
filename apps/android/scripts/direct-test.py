#!/usr/bin/env python3
"""Real transfers between two emulators over a Wi-Fi Direct group of their own.

    direct-test.py <serial a> <serial b> <out folder>

Needs the debug app and its test APK on both (DirectTransferTest). The code is
carried from one to the other in files and never printed. No address is either.
"""
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

APP = "id.sentrixgroup.srsendd.debug"
RUNNER = f"{APP}.test/androidx.test.runner.AndroidJUnitRunner"
TEST = "id.sentrixgroup.srsendd.DirectTransferTest"
MB = 1_000_000
LARGE, SMALL = 200 * MB, 20 * MB
# Numbers of Native.kt.
DONE, FAILED, PATH, PEER_NETWORK, ACCEPTED, RECONNECTING, LEFT = 20, 21, 5, 6, 4, 10, 17
DECLINED = 1
OUT = Path(sys.argv[3])
LOGS = OUT.parent / "logs"
STUCK = re.compile(r"(isn.t responding|keeps stopping|has stopped)", re.I)
MISSED = "NOT REACHED"
# What both ends get in every transfer.
ALWAYS = {}


class Failed(Exception):
    pass


def boots():
    """How often the two emulators have started: one that starts anew in a case has broken down."""
    return sum(p.read_text(errors="replace").count("Boot completed") for p in LOGS.glob("emulator-?.txt"))


def radio_dead():
    """The simulated Wi-Fi of the emulator can break down for good. That says nothing about the app."""
    return any("Netsim Wifi" in t and "is gone" in t for t in (p.read_text(errors="replace") for p in LOGS.glob("emulator-?.txt")))


def plain(line):
    """A log line without anything that names a device, a network or a secret. None: not to be kept at all."""
    if re.search(r"pass|psk|pin\b|key|hexdump|ssid|token|DIRECT1|srs\d*endpoint", line, re.I):
        return None
    line = re.sub(r"(?i)\b(?:[0-9a-f]{2}:){5}[0-9a-f]{2}\b", "<addr>", line)
    line = re.sub(r"(?i)(?<![\w:])[0-9a-f]{0,4}(?::[0-9a-f]{0,4}){3,}", "<ip6>", line)
    line = re.sub(r"DIRECT-\S*", "<group>", line)
    line = re.sub(r"'[^']*'|\"[^\"]*\"", "<text>", line)
    line = re.sub(r"(?i)(name|device|model|serial|manufacturer)\s*[=:].*", r"\1=<cut>", line)
    line = re.sub(r"\b\d+\.\d+\.\d+\.\d+\b", "<ip>", line)
    line = re.sub(r"(?i)\b(0x)?[0-9a-f]{8,}\b", "<hex>", line)
    return re.sub(r"\d{5,}", "#", line)[:170]


def kernel(name):
    """The last words of a kernel that broke down, and what came before them."""
    for p in LOGS.glob("emulator-?.txt"):
        lines = p.read_text(errors="replace").splitlines()
        at = [i for i, x in enumerate(lines) if re.search(r"Kernel panic|\bBUG:|Oops|general protection|RIP:", x)]
        keep = sorted({j for i in at[-12:] for j in range(max(0, i - 25), min(len(lines), i + 45))})
        if keep:
            (OUT / f"kernel-{name}-{p.stem}.txt").write_text("\n".join(x for x in (plain(lines[j]) for j in keep) if x) + "\n")


class Phone:
    def __init__(self, serial, name):
        self.serial, self.name = serial, name
        self.api = int(self.sh("getprop ro.build.version.sdk"))
        self.running = None

    def sh(self, command, data=None, timeout=60):
        r = subprocess.run(["adb", "-s", self.serial, "shell", command], input=data, capture_output=True, timeout=timeout)
        return r.stdout.decode(errors="replace").strip()

    def read(self, name):
        return self.sh(f"run-as {APP} sh -c 'cat files/direct/{name} 2>/dev/null'")

    def put(self, name, text):
        self.sh(f"run-as {APP} sh -c 'mkdir -p files/direct; cat > files/direct/{name}.new; mv files/direct/{name}.new files/direct/{name}'", data=text.encode())

    def remove(self, *names):
        self.sh(f"run-as {APP} sh -c 'cd files/direct 2>/dev/null && rm -f {' '.join(names)}'")

    def settle(self, limit=300):
        """Until the start page of the system has been in front, with nothing over it, for a while."""
        end, calm = time.time() + limit, 0
        while time.time() < end and calm < 4:
            self.sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; rm -f /sdcard/w.xml; uiautomator dump /sdcard/w.xml")
            text = self.sh("cat /sdcard/w.xml 2>/dev/null")
            try:
                nodes = list(ET.fromstring(text[text.index("<?xml"):]).iter("node"))
            except (ET.ParseError, ValueError):
                nodes = []
            stuck = any(STUCK.search(n.get("text", "")) for n in nodes)
            if stuck:
                hit = next((n for w in ("Wait", "Close app", "OK") for n in nodes if n.get("text") == w), None)
                if hit is not None:
                    x1, y1, x2, y2 = map(int, re.findall(r"\d+", hit.get("bounds")))
                    self.sh(f"input tap {(x1 + x2) // 2} {(y1 + y2) // 2}")
            good = nodes and not stuck and "auncher" in self.sh("dumpsys window | grep mCurrentFocus")
            calm = calm + 1 if good else 0
            if not good:
                self.sh("input keyevent KEYCODE_HOME")
            time.sleep(5)
        return calm >= 4

    def start(self, role, **args):
        extra = "".join(f" -e {k} {v}" for k, v in args.items())
        self.sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")
        log = open(OUT / f"instrument-{self.name}.txt", "w")
        self.running = subprocess.Popen(
            ["adb", "-s", self.serial, "shell", f"am instrument -w -e class {TEST} -e direct_role {role}{extra} {RUNNER}"],
            stdout=log, stderr=subprocess.STDOUT)

    def finish(self):
        if self.running:
            try:
                self.running.wait(60)
            except subprocess.TimeoutExpired:
                self.kill()
                self.running.kill()

    def kill(self):
        self.sh(f"am force-stop {APP}")

    def group(self):
        """Whether there is a group: its network card has an address."""
        return bool(re.search(r"^\d+: p2p\S*\s+inet ", self.sh("ip -4 -o addr show"), re.M))

    def cards(self):
        """Bytes in and out of each network card so far."""
        text = self.sh("cat /proc/net/dev 2>/dev/null")
        if ":" not in text:
            text = self.sh("su 0 cat /proc/net/dev")
        found = {}
        for line in text.splitlines():
            m = re.match(r"\s*([\w.-]+):\s*(.*)", line)
            if m and m.group(1) != "lo":
                n = m.group(2).split()
                found[m.group(1)] = int(n[0]) + int(n[8])
        return found

    def default_network(self):
        m = re.search(r"Active default network: (\w+)", self.sh("dumpsys connectivity"))
        return m and m.group(1)

    def networks(self, wifi, mobile):
        """Which networks there are beside the group. Wi-Fi itself stays on, without it there is no Wi-Fi Direct."""
        self.sh(f"svc data {'enable' if mobile else 'disable'}")
        if wifi:
            self.sh("cmd wifi connect-network AndroidWifi open || su 0 cmd wifi connect-network AndroidWifi open")
        else:
            for su in ("", "su 0 "):
                for n in re.findall(r"^(\d+)\s", self.sh(f"{su}cmd wifi list-networks"), re.M):
                    self.sh(f"{su}cmd wifi forget-network {n}")
        end = time.time() + 60
        while time.time() < end:
            if (self.default_network() not in (None, "none")) == (wifi or mobile):
                break
            time.sleep(2)
        time.sleep(5)

    def system_log(self, name):
        tags = "wpa_supplicant:I WifiP2pService:I Tethering:I AndroidRuntime:E TestRunner:I *:S"
        text = self.sh(f"logcat -d -v time -s {tags} | tail -n 1500", timeout=120)
        keep = [x for x in map(plain, text.splitlines()) if x and re.search(r"GROUP|AP-STA|IpServer|INVITATION|Exception|Error|started|failed|CTRL-EVENT", x)]
        (OUT / f"{name}-{self.name}-log.txt").write_text("\n".join(keep[-300:]) + "\n")


class Notes:
    """What one end wrote down."""

    def __init__(self, text):
        self.events = []
        self.all = {}
        for line in text.splitlines():
            k, _, v = line.partition("=")
            if k == "event":
                self.events.append(tuple(map(int, v.split())))
            else:
                # The first one counts: a group may be ready twice.
                self.all.setdefault(k, v)

    def get(self, name):
        return self.all.get(name)

    def num(self, name):
        v = self.all.get(name, "")
        return int(v) if re.fullmatch(r"-?\d+", v) else None

    def count(self, kind, a=None):
        return sum(k == kind and (a is None or a == x) for _, k, x in self.events)


class Report:
    def __init__(self):
        self.lines, self.bad = [], 0

    def say(self, name, ok, text):
        word = ok if isinstance(ok, str) else "MEASURED" if ok is None else "PASS" if ok else "FAIL"
        self.bad += ok is False or isinstance(ok, str)
        line = f"{word}: {name}: {text}"
        print(line, flush=True)
        self.lines.append(line)
        (OUT / "summary.md").write_text("### srsendd over Wi-Fi Direct\n\n" + "\n".join(f"- {x}" for x in self.lines) + "\n")


class Transfer:
    """One transfer from x to y, as far as its two ends wrote it down."""

    def __init__(self, x, y, name, size, host=None, guest=None, limit=700, on_data=None, at=0.0):
        self.x, self.y, self.name, self.size = x, y, name, size
        for p in (x, y):
            p.remove("result.txt", "notes.txt", "step.txt", "code.txt", "code.txt.new", "scan.txt")
            p.sh("logcat -c")
        self.before = {p.name: p.cards() for p in (x, y)}
        self.seen = {p.name: {} for p in (x, y)}
        y.start("guest", size=size, **ALWAYS, **(guest or {}))
        x.start("host", size=size, **ALWAYS, **(host or {}))
        self.wait(150, lambda: x.read("code.txt") or x.read("result.txt"), "the sender has no code")
        code = x.read("code.txt")
        if not code:
            self.keep()
            raise Failed(f"no code: {x.read('result.txt').splitlines()[-3:]}")
        self.wait(90, lambda: y.read("step.txt"), "the receiver does not start")
        x.remove("code.txt")
        y.put("scan.txt", code)
        self.hit = False
        end = time.time() + limit
        while time.time() < end and not radio_dead():
            self.look()
            if on_data and not self.hit:
                m = re.match(r"data (\d+)", y.read("step.txt"))
                if m and int(m.group(1)) >= at * size:
                    self.hit = True
                    # False: the rest is for the caller.
                    if on_data() is False:
                        return
            if x.read("result.txt") and y.read("result.txt"):
                break
            time.sleep(0.3 if on_data and not self.hit else 1.5)
        self.close()

    def wait(self, seconds, found, what):
        end = time.time() + seconds
        while not found():
            if time.time() > end or radio_dead():
                self.keep()
                raise Failed(what)
            time.sleep(0.5)

    def look(self):
        """The card of the group goes with the group, so it is read on the way."""
        for p in (self.x, self.y):
            for card, n in p.cards().items():
                n -= self.before[p.name].get(card, 0)
                self.seen[p.name][card] = max(n, self.seen[p.name].get(card, 0))

    def close(self):
        for p in (self.x, self.y):
            p.finish()
        self.y.remove("scan.txt")
        self.keep()

    def keep(self):
        for p, role in ((self.x, "host"), (self.y, "guest")):
            text = p.read("result.txt") or p.read("notes.txt")
            (OUT / f"{self.name}-{role}-{p.name}.txt").write_text(text + "\n\ncards " + str(self.seen[p.name]) + "\n")
            setattr(self, role, Notes(text))
            p.system_log(self.name)

    def same(self):
        return bool(self.host.get("sha")) and self.host.get("sha") == self.guest.get("sha")

    def good(self):
        return self.same() and self.host.count(DONE) == 1 and self.guest.count(DONE) == 1

    def way(self):
        """Which kind of card carried the data, seen from the receiver, and what the engine calls the path."""
        mine = self.seen[self.y.name]
        group = sum(n for c, n in mine.items() if "p2p" in c)
        other = sum(n for c, n in mine.items() if "p2p" not in c)
        app = sum(self.guest.num(k) or 0 for k in self.guest.all if k.startswith("card_") and "p2p" in k)
        relay = self.host.count(PATH, 1) + self.guest.count(PATH, 1)
        self.by_group = max(group, app) > 0.9 * self.size and not relay
        return f"{max(group, app) / MB:.0f} MB over the group, {other / MB:.1f} MB over all others, relay used: {bool(relay)}, local peer: {self.guest.count(PEER_NETWORK, 1) > 0}"

    def times(self):
        g = self.guest.num
        t = [g(k) for k in ("start", "ready", "offer", "answer", "first_progress", "end_ms")]
        if None in t:
            return f"times missing: {t}"
        start, ready, offer, answer, first, end = t
        speed = self.size / MB / max(0.001, (end - first) / 1000)
        return (f"scan to group {(ready - start) / 1000:.1f} s, to offer {(offer - ready) / 1000:.1f} s, accept to first byte {(first - answer) / 1000:.1f} s, "
                f"scan to first byte without the wait for the person {(first - start - (answer - offer)) / 1000:.1f} s, {speed:.1f} MB/s")

    def groups(self):
        return f"group made or joined again: {self.host.num('group_redone')} and {self.guest.num('group_redone')}"


def gone(*phones):
    for _ in range(20):
        if not any(p.group() for p in phones):
            return True
        time.sleep(1)
    return False


def prepare(p):
    p.sh("settings put global hide_error_dialogs 1; settings put system screen_off_timeout 1800000; svc power stayon true; logcat -G 8M; "
         "svc wifi enable; locksettings set-disabled true; cmd location set-location-enabled true; settings put secure location_mode 3")
    p.kill()
    return p.settle()


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    a, b = Phone(sys.argv[1], "a"), Phone(sys.argv[2], "b")
    report = Report()
    for p in (a, b):
        if "true" not in p.sh("pm has-feature android.hardware.wifi.direct"):
            report.say("start", False, f"emulator {p.name} has no Wi-Fi Direct")
            return 1
        report.say(f"settled-{p.name}", None, f"{prepare(p)}")

    def case(name, work):
        for _ in range(3):
            at, bad, up = len(report.lines), report.bad, boots()
            try:
                work(name)
            except (Failed, subprocess.TimeoutExpired) as e:
                report.say(name, False, str(e)[:300] if isinstance(e, Failed) else "adb did not answer")
            for p in (a, b):
                try:
                    p.kill()
                    p.remove("code.txt", "code.txt.new", "scan.txt")
                except subprocess.TimeoutExpired:
                    pass
            if not radio_dead():
                if boots() > up:
                    kernel(name)
                    why = [p.sh("getprop sys.boot.reason; getprop ro.boot.bootreason; cut -d. -f1 /proc/uptime").split() for p in (a, b)]
                    report.say(f"{name}-restart", None, f"an emulator started itself anew in this case: reason and seconds since the start: {why}")
                    for p in (a, b):
                        p.sh("true", timeout=60)
                        prepare(p)
                return
            # What came out of it counts for nothing, good or bad.
            del report.lines[at:]
            report.bad = bad
            report.say(f"{name}-radio", None, "the simulated radio broke down, both emulators are started anew")
            again = subprocess.run([str(Path(__file__).with_name("direct-emulators.sh")), str(a.api), str(LOGS), "again"], capture_output=True, timeout=1500)
            if again.returncode:
                raise SystemExit("the emulators do not start again")
            for p in (a, b):
                prepare(p)
        report.say(name, MISSED, "the simulated radio broke down three times")

    def large(x, y):
        def work(name):
            t = Transfer(x, y, name, LARGE, guest={"hold": 10})
            way = t.way()
            before = [t.guest.get(f"before_accept_{k}") for k in ("out", "data", "bytes")]
            nothing = before[0] == before[1] == "0 0"
            clean = gone(x, y)
            report.say(name, t.good() and t.by_group and nothing and clean,
                       f"same SHA-256: {t.same()}, {way}; {t.times()}; 10 s without an answer: files and bytes in the folder {before[0]}, in the app data {before[1]}, over the group {before[2]}; "
                       f"reconnects: {t.guest.count(RECONNECTING)}, {t.groups()}, networks: {t.guest.get('networks')}, group gone: {clean}")
        return work

    def tcp(x, y):
        def work(name):
            t = Transfer(x, y, name, LARGE, host={"tcp": 1}, guest={"tcp": 1})
            ms = t.guest.num("tcp_ms")
            t.way()
            report.say(name, t.guest.get("tcp_same") == "true" and t.host.get("tcp_same") == "true" and bool(ms),
                       f"plain TCP over the same kind of group: {LARGE / MB / (ms or 1) * 1000:.1f} MB/s" if ms else "no time")
        return work

    if a.api == 32:
        # This version breaks down here: once as it is, then all without batches of packets.
        case("large-with-batches", large(a, b))
        ALWAYS["batches"] = 0
    case("large-a-to-b", large(a, b))
    case("tcp-a-to-b", tcp(a, b))
    case("large-b-to-a", large(b, a))
    case("tcp-b-to-a", tcp(b, a))

    def refused(name):
        t = Transfer(a, b, name, SMALL, guest={"refuse": 1})
        ok = t.host.count(FAILED, DECLINED) == 1 and t.guest.count(FAILED, DECLINED) == 1 and t.guest.get("out") == "0 0" and t.guest.get("before_accept_data") == "0 0"
        clean = gone(a, b)
        report.say(name, ok and clean, f"the sender is told: {t.host.count(FAILED, DECLINED) == 1}, files and bytes of the receiver: {t.guest.get('out')}, group gone: {clean}")

    case("refused", refused)

    def receiver_killed(name):
        t = Transfer(a, b, name, LARGE, host={"quiet": 240}, on_data=lambda: b.kill() or False, at=0.45)
        if not t.hit:
            return report.say(name, MISSED, "never in the data")
        t.keep()
        b.finish()
        moved_before = a.read("step.txt")
        b.remove("result.txt", "notes.txt")
        # The same code again, as the person would scan it or the app would remember it.
        b.start("guest", size=LARGE, keep=1, **ALWAYS)
        end = time.time() + 400
        while time.time() < end and not (a.read("result.txt") and b.read("result.txt")) and not radio_dead():
            t.look()
            time.sleep(1.5)
        t.name += "-again"
        t.close()
        had = next((x for _, k, x in t.guest.events if k == ACCEPTED), None)
        clean = gone(a, b)
        way = t.way()
        report.say(name, t.good() and bool(had) and clean,
                   f"same SHA-256 after the resume: {t.same()}, sent before the kill: {moved_before}, kept by the receiver: {had}, moved after it: {t.guest.get('moved')}, "
                   f"the sender saw it leave: {t.host.count(LEFT) > 0}, {t.times()}, {way}, group gone: {clean}")

    case("receiver-killed-and-resumed", receiver_killed)

    def sender_killed(name):
        t = Transfer(a, b, name, LARGE, guest={"quiet": 60}, on_data=lambda: a.kill() or False, at=0.3)
        if not t.hit:
            return report.say(name, MISSED, "never in the data")
        killed = time.time()
        time.sleep(5)
        left = a.group()
        t.wait(300, lambda: b.read("result.txt"), "the receiver does not end")
        took = time.time() - killed
        t.close()
        clean = gone(b)
        next_one = Transfer(a, b, name + "-next", SMALL)
        report.say(name, t.guest.count(DONE) == 0 and not t.guest.get("sha") and clean and next_one.good() and gone(a, b),
                   f"the receiver ended after {took:.0f} s, because of: {t.guest.get('stopped_because')}, as: {t.guest.get('ended')}, no finished file: {not t.guest.get('sha')}, "
                   f"group of the killed one still there after 5 s: {left}, group gone: {clean}, next transfer good: {next_one.good()}")

    case("sender-killed", sender_killed)

    def dark(name):
        def sleep():
            for p in (a, b):
                p.sh("input keyevent KEYCODE_SLEEP")
        t = Transfer(a, b, name, LARGE, on_data=sleep, at=0.02)
        off = min(t.host.num("dark_bytes") or 0, t.guest.num("dark_bytes") or 0)
        way = t.way()
        report.say(name, MISSED if off < LARGE / 2 else t.good() and t.by_group and gone(a, b), f"same SHA-256: {t.same()}, moved with both screens off: {off / MB:.0f} MB, {way}; {t.times()}")

    case("screens-off", dark)

    def only(x, y, wifi, mobile, want):
        def work(name):
            try:
                for p in (x, y):
                    p.networks(wifi, mobile)
                t = Transfer(x, y, name, SMALL)
            finally:
                for p in (x, y):
                    p.networks(True, True)
            have = [t.host.get("default_network"), t.guest.get("default_network")]
            way = t.way()
            report.say(name, MISSED if have != [want, want] else t.good() and t.by_group and gone(x, y),
                       f"default network before: {have}, all: {t.host.get('networks')} and {t.guest.get('networks')}, same SHA-256: {t.same()}, {way}; {t.times()}; {t.groups()}")
        return work

    case("only-the-group-a-to-b", only(a, b, False, False, "none"))
    case("only-the-group-b-to-a", only(b, a, False, False, "none"))
    case("mobile-data-and-the-group", only(a, b, False, True, "mobile"))
    return 1 if report.bad else 0


if __name__ == "__main__":
    sys.exit(main())
