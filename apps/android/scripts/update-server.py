#!/usr/bin/env python3
"""Plays GitHub's releases for update-test.sh: serves a folder, and answers
with an error when told to.

    update-server.py PORT FOLDER

The file FOLDER/.mode says how. Empty or missing: the files. "status 500":
every request gets that status. "fail 2 503": the next two requests get it,
then the files again.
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
        return super().do_GET()


if __name__ == "__main__":
    port, folder = int(sys.argv[1]), sys.argv[2]
    handler = functools.partial(Handler, directory=folder)
    http.server.ThreadingHTTPServer(("0.0.0.0", port), handler).serve_forever()
