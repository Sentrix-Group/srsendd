#!/usr/bin/env python3
"""A real transfer into the full screen on Windows, in a ConPTY (pywinpty).

    py -m pip install pywinpty
    py tests/tui/transfer_windows.py target\\debug\\srsendd.exe

The sender is the command line; the receiver is the full screen, and the link is
typed as key presses, which is what a paste is on Windows (no bracketed paste).
Checks the file arrives byte for byte and the result is printed after quitting.
"""
import hashlib, os, re, shutil, subprocess, sys, tempfile, threading, time

from winpty import PtyProcess

BIN = os.path.abspath(sys.argv[1])


class Term:
    def __init__(self, env, cols=120, rows=40):
        self.buf = ""
        self.lock = threading.Lock()
        self.proc = PtyProcess.spawn([BIN], env=env, dimensions=(rows, cols))
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        while True:
            try:
                data = self.proc.read(65536)
            except Exception:
                return
            if not data:
                return
            with self.lock:
                self.buf += data

    def text(self):
        with self.lock:
            return self.buf

    def wait_for(self, pattern, timeout=90):
        end = time.time() + timeout
        while time.time() < end:
            if re.search(pattern, self.text()):
                return
            time.sleep(0.2)
        tail = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", " ", self.text()[-3000:])
        raise SystemExit(f"timed out waiting for {pattern!r}; the screen ended with:\n{tail}")

    def send(self, s):
        self.proc.write(s)


def main():
    work = tempfile.mkdtemp(prefix="srsendd-tui-")
    try:
        home = os.path.join(work, "home")
        appdata = os.path.join(home, "AppData", "Roaming")
        local = os.path.join(home, "AppData", "Local")
        downloads = os.path.join(home, "Downloads")
        for d in (os.path.join(appdata, "srsendd"), local, downloads):
            os.makedirs(d, exist_ok=True)
        # Same network only: no relay, so the test needs no internet.
        open(os.path.join(appdata, "srsendd", "tui.conf"), "w").write("connection=lan\ncolors=on\n")
        env = {k: v for k, v in os.environ.items()}
        env.update({"USERPROFILE": home, "APPDATA": appdata, "LOCALAPPDATA": local, "SRSENDD_CALM": "1", "TERM": "xterm-256color"})
        src = os.path.join(work, "my holiday photo.bin")
        data = os.urandom(3 * 1024 * 1024 + 123)
        open(src, "wb").write(data)

        sender_env = dict(env, LOCALAPPDATA=os.path.join(work, "sender-data"))
        os.makedirs(sender_env["LOCALAPPDATA"])
        sender = subprocess.Popen([BIN, "send", "--relay", "off", src], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=sender_env)
        ticket = None
        for line in sender.stdout:
            if line.startswith("srs2endpoint"):
                ticket = line.strip()
                break
        assert ticket, "the sender printed no ticket"
        threading.Thread(target=lambda: [None for _ in sender.stdout], daemon=True).start()

        term = Term(env)
        term.wait_for(r"Settings")
        term.send("\x1b[B\r")  # Down, Enter: Receive
        term.wait_for(r"Paste the link")
        for ch in "https://srsendd.com/r/#" + ticket:  # key presses, one by one
            term.send(ch)
        term.send("\r")
        term.wait_for(r"Accept these files\?", timeout=120)
        term.send("y")
        term.wait_for(r"Received", timeout=120)
        got = os.path.join(downloads, os.path.basename(src))
        for _ in range(50):
            if os.path.exists(got):
                break
            time.sleep(0.2)
        assert os.path.exists(got), os.listdir(downloads)
        assert hashlib.sha256(open(got, "rb").read()).digest() == hashlib.sha256(data).digest()
        print("ok  the file arrived byte for byte")
        term.send("q")
        term.wait_for(r"Saved in:", timeout=30)
        term.wait_for(r"Downloads", timeout=5)
        print("ok  the result and the saved folder are printed after quitting")
        sender.wait(timeout=60)
    finally:
        shutil.rmtree(work, ignore_errors=True)


main()
