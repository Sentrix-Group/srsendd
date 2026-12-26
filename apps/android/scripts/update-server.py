#!/usr/bin/env python3
"""Plays GitHub's releases for update-test.sh: serves a folder, and answers
with an error when told to.

    update-server.py PORT FOLDER

The file FOLDER/.mode says how. Empty or missing: the files. "status 500":
every request gets that status. "fail 2 503": the next two requests get it,
then the files again. "cut 1 1000000": the next request for an APK gets the
first 1000000 bytes and then the connection ends, as a download does when the
network goes away.

A request with "Range: bytes=N-" gets the rest of the file from byte N (206).
"""
import functools
import http.server
import os
import sys


class Handler(http.server.SimpleHTTPRequestHandler):
    told = None  # the .mode file the count below belongs to
    left = 0

    def do_GET(self):
        mode = os.path.join(self.directory, ".mode")
        try:
            stamp = os.stat(mode).st_mtime_ns
            with open(mode) as f:
                words = f.read().split()
        except OSError:
            stamp, words = None, []
        if words[:1] == ["status"]:
            return self.send_error(int(words[1]))
        if words[:1] == ["fail"]:
            if Handler.told != stamp:
                Handler.told, Handler.left = stamp, int(words[1])
            if Handler.left > 0:
                Handler.left -= 1
                return self.send_error(int(words[2]))
        if os.path.basename(self.path).startswith("."):
            return self.send_error(404)
        if words[:1] == ["cut"] and self.path.endswith(".apk"):
            if Handler.told != stamp:
                Handler.told, Handler.left = stamp, int(words[1])
            if Handler.left > 0:
                Handler.left -= 1
                return self.part(0, int(words[2]))
        start = self.headers.get("Range", "")
        if start.startswith("bytes=") and start.endswith("-") and start[6:-1].isdigit():
            return self.part(int(start[6:-1]), None)
        return super().do_GET()

    def part(self, start, only):
        """The file from byte `start`. With `only`, that many bytes are sent
        although the whole file was promised, and the connection ends."""
        path = self.translate_path(self.path)
        try:
            size = os.path.getsize(path)
            f = open(path, "rb")
        except OSError:
            return self.send_error(404)
        with f:
            if start >= size:
                self.send_response(416)
                self.send_header("Content-Range", "bytes */%d" % size)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            self.send_response(206 if start else 200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(size - start))
            if start:
                self.send_header("Content-Range", "bytes %d-%d/%d" % (start, size - 1, size))
            self.end_headers()
            f.seek(start)
            left = size - start if only is None else min(only, size - start)
            while left > 0:
                block = f.read(min(65536, left))
                if not block:
                    break
                self.wfile.write(block)
                left -= len(block)
            if only is not None:
                self.wfile.flush()
                self.close_connection = True


if __name__ == "__main__":
    port, folder = int(sys.argv[1]), sys.argv[2]
    handler = functools.partial(Handler, directory=folder)
    http.server.ThreadingHTTPServer(("0.0.0.0", port), handler).serve_forever()
