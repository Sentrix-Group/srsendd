#!/usr/bin/env python3
"""A real transfer between two copies of the full screen, each in its own
terminal (a pty), driven by keys. Linux and macOS.

    python3 tests/tui/transfer.py target/debug/srsendd

Checks: the sender shows the link and copies it whole, the receiver pastes it,
accepts, the file arrives byte for byte, and after quitting each program prints
its result. Also checks that Ctrl+C on the home screen leaves the terminal in
the state it was found in (alternate screen left, cursor shown), and that
`kill` does the same.
"""
import base64, fcntl, hashlib, os, pty, re, select, shutil, signal, struct, subprocess, sys, tempfile, termios, time

BIN = os.path.abspath(sys.argv[1])


class Term:
    def __init__(self, env, cols=120, rows=40):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.proc = subprocess.Popen([BIN], stdin=slave, stdout=slave, stderr=slave, env=env, close_fds=True, start_new_session=True)
        os.close(slave)
        self.buf = b""

    def pump(self, seconds=0.2):
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([self.master], [], [], 0.05)
            if r:
                try:
                    data = os.read(self.master, 65536)
                except OSError:
                    return
                if not data:
                    return
                self.buf += data

    def send(self, data):
        os.write(self.master, data if isinstance(data, bytes) else data.encode())

    def wait_for(self, pattern, timeout=60):
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.2)
            if re.search(pattern, self.buf):
                return
            if self.proc.poll() is not None:
                self.pump(0.3)
                if re.search(pattern, self.buf):
                    return
                break
        tail = re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", self.buf[-3000:]).decode(errors="replace")
        raise SystemExit(f"timed out waiting for {pattern!r}; the screen ended with:\n{tail}")

    def mark(self):
        self.buf = b""


def env_for(home, extra=None):
    env = {"PATH": os.environ["PATH"], "HOME": home, "TERM": "xterm-256color", "COLORTERM": "truecolor", "SRSENDD_CALM": "1"}
    env.update(extra or {})
    return env


def main():
    work = tempfile.mkdtemp(prefix="srsendd-tui-")
    try:
        send_home, recv_home = os.path.join(work, "s"), os.path.join(work, "r")
        for h in (send_home, recv_home):
            os.makedirs(os.path.join(h, ".config", "srsendd"))
            # Same network only: no relay, so the test needs no internet.
            open(os.path.join(h, ".config", "srsendd", "tui.conf"), "w").write("connection=lan\ncolors=on\n")
        os.makedirs(os.path.join(recv_home, "Downloads"))
        src = os.path.join(work, "my holiday photo.bin")
        data = os.urandom(3 * 1024 * 1024 + 123)
        open(src, "wb").write(data)

        # A stray Ctrl+C on the home screen leaves cleanly.
        t = Term(env_for(recv_home))
        t.wait_for(rb"Settings")
        t.send(b"\x03")
        t.wait_for(rb"\x1b\[\?1049l")
        t.proc.wait(timeout=10)
        assert t.proc.returncode == 0, t.proc.returncode
        assert b"\x1b[?25h" in t.buf, "cursor shown again"
        print("ok  Ctrl+C on the home screen restores the terminal")

        # So does `kill`.
        t = Term(env_for(recv_home))
        t.wait_for(rb"Settings")
        t.proc.send_signal(signal.SIGTERM)
        t.wait_for(rb"\x1b\[\?1049l")
        t.proc.wait(timeout=10)
        assert t.proc.returncode == 0, t.proc.returncode
        assert b"\x1b[?25h" in t.buf, "cursor shown again"
        print("ok  kill on the home screen restores the terminal")

        sender = Term(env_for(send_home))
        sender.wait_for(rb"Settings")
        sender.send(b"\r")  # Send
        sender.wait_for(rb"Drop files here")
        # A path with spaces, as a terminal pastes it: quoted, in a bracketed paste.
        sender.send(b"\x1b[200~'" + src.encode() + b"'\x1b[201~")
        sender.wait_for(rb"1 file")
        sender.send(b"\r")
        sender.wait_for(rb"Waiting for the other device")
        sender.mark()
        sender.send(b"c")
        sender.wait_for(rb"\x1b\]52;c;[A-Za-z0-9+/=]+\x07")
        link = base64.b64decode(re.search(rb"\x1b\]52;c;([A-Za-z0-9+/=]+)\x07", sender.buf).group(1)).decode()
        assert link.startswith("https://srsendd.com/r/#srs"), link[:40]
        print("ok  the sender shows a link and copies it whole (%d characters)" % len(link))

        recv = Term(env_for(recv_home))
        recv.wait_for(rb"Settings")
        recv.send(b"\x1b[B\r")  # Down, Enter: Receive
        recv.wait_for(rb"Paste the link")
        recv.send(b"\x1b[200~" + link.encode() + b"\x1b[201~")
        recv.send(b"\r")
        recv.wait_for(rb"Accept these files\?", timeout=90)
        recv.mark()
        recv.send(b"y")
        recv.wait_for(rb"Received", timeout=120)
        sender.wait_for(rb"Sent", timeout=60)
        got = os.path.join(recv_home, "Downloads", os.path.basename(src))
        assert os.path.exists(got), os.listdir(os.path.join(recv_home, "Downloads"))
        assert hashlib.sha256(open(got, "rb").read()).digest() == hashlib.sha256(data).digest()
        print("ok  the file arrived byte for byte")

        for who, term in (("receiver", recv), ("sender", sender)):
            term.mark()
            term.send(b"q")
            term.wait_for(rb"\x1b\[\?1049l")
            term.proc.wait(timeout=15)
            out = re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07", b"", term.buf).decode(errors="replace")
            assert term.proc.returncode == 0, (who, term.proc.returncode)
            if who == "receiver":
                assert "Received:" in out and "Saved in:" in out and "Downloads" in out, out
            else:
                assert "Sent:" in out, out
        print("ok  both print the result after quitting")
    finally:
        shutil.rmtree(work, ignore_errors=True)


main()
