# Command line output

Human output is for people and may change between releases. Programs should use
`--json`.

## Human output

Sections: a title (`srsendd · Send` or `srsendd · Receive`), `Offer`,
`Transfer` and `Result`. A sender also shows the `Ticket`, a received text
message has a `Text` section.

![Sending](images/send.svg)

![Receiving](images/receive.svg)

In a narrow terminal, such as Termux on a phone, the bar is shorter and the
time left is dropped. Everything fits 40 columns except the ticket, which is
never wrapped or cut so that it can be copied.

![Receiving in 40 columns](images/receive-40.svg)

An offer of at most 10 files lists them all. A larger one shows the count, the
total size and the top-level names.

On a terminal the progress line redraws in place. Otherwise a line is printed
every 5 seconds. The speed is averaged over the last 5 seconds.

After 10 seconds without data the speed is replaced by the length of the
silence, as in `38%  stalled 10 s  relay`. When the output is not a terminal,
that is printed once, and `moving after 42 s` once when data flows again.

A sender counts bytes as it hands them to the connection, so its bar runs a few
megabytes ahead of the receiver. It stops at `99%  waiting` until the receiver
has verified everything.

`-v` adds the route (direct or relay), each finished file and notes about
ignored packets.

### Color

`--color auto` (default) colors only a terminal, and not when `NO_COLOR` is set
or `TERM=dumb`. `always` forces it, `never` turns it off. JSON is never
colored. Color carries meaning: gold for the title, gray for labels, green,
amber and red for status.

### Status words and exit codes

| Word | Meaning | Exit code |
|---|---|---|
| `SENT`, `RECEIVED` | The transfer finished | 0 |
| `VERIFIED` | BLAKE3 matched on the receiver | 0 |
| `CANCELLED` | Declined, or stopped with Ctrl+C or `kill` | 3 |
| `FAILED` | It could not finish | 1 |
| `FAILED` | Data did not match its hash | 4 |
| `REFUSED` | Another device is receiving, or the sender freed the transfer | 5 |

Wrong command line usage exits with 2.

### Stopping and resuming

Ctrl+C on the receiver does not cancel the transfer. It keeps the partial files
and resume records, and the same `recv` command continues where it stopped. The
sender waits 5 minutes for that, then fails. Data resumes in steps of 4 MiB.

Ctrl+C on the sender, or `n` at the question, cancels for both sides.

When a `recv` is not through after 5 seconds it prints `Trying through the
relay.` once and also dials the sender's relay alone. Whichever connects first is
used; if it is the relay one, the transfer stays on the relay. This reaches a
sender whose network lets UDP in and not out.

A `recv` that gets no answer either way tries again for about 90 seconds,
printing `Still trying to reach the sender.` each time, until Ctrl+C. The same
goes for a connection that is lost before the offer is shown. A failed
handshake or a wrong identity is not tried again, and a connection that is lost
while the question is open ends the `recv`.

### Relays

`--relay <url>` uses only that relay, `--relay off` none, and `--relay n0` adds
n0's public relays when neither srsendd relay answers within 5 seconds. Without
`--relay n0` a sender then warns that only direct connections work.

### Local discovery and port mapping

Local network discovery (mDNS) is off by default. `--mdns` turns it on: a
sender then announces itself on the local network and a receiver looks for it
there. `--no-mdns` is still accepted, hidden from `--help`, and does nothing.
By default both sides may ask the router to open a port (UPnP, NAT-PMP, PCP);
`--no-port-mapping` turns that off. Both flags work with `send` and `recv`. A
ticket carries the sender's addresses, so a transfer on one network works
without discovery. `--relay off` does not turn either of them on or off.

### Name

Each side tells the other what it calls itself: `Linux computer`, `Windows
computer` or `Mac` for this program, never the host name or the account.
`--name <text>` sets another one, at most 32 characters; control and text
direction characters are removed. A receiver shows it as `From` in the offer,
a sender prints `Connected to <name>.` Anybody can claim any name, so it says
nothing about who the other side is. 0.1.0 sends no name and ignores this one.

### Port

`send --port <udp>` listens on that port for IPv4 and IPv6, and fails if it is
taken. Without it the port is random. Allow the port in the sender's firewall
when receivers should connect to it directly; the receiver needs no open port.

### Questions

`recv` asks `Accept? [y/N]`. Only `y` or `yes` accepts; end of input declines.
`--yes` does not ask. With `--json` the question goes to stderr.

## JSON output

`--json` prints one JSON object per line. Every object has `schema_version`
(now 1, raised only on an incompatible change) and `event`. There are no ANSI
codes, and control and text direction characters are escaped as `\uXXXX`.
Warnings go to stderr as plain text.

| Event | Fields |
|---|---|
| `offer` | `role` (`send`, `receive`), `files`, `total_bytes`, `text`, `entries` (top level: `name`, `folder`, `files`, `bytes`), and for a sender `ticket` and `link`, the `https://srsendd.com/r/#` address that opens the ticket on a phone or in a browser |
| `peer` | `name`: what the other device calls itself, cleaned, at most 32 characters. Before `offer` on a receiver. Not sent for a device without a name (0.1.0) |
| `waiting` | `attempt`: the sender has not answered yet |
| `via_relay` | none: a second dial over the relay alone has started |
| `accepted` | `resumed_bytes` |
| `reconnecting` | `attempt`: a receiver lost the connection and tries again |
| `other_device_tried` | none: a sender turned another device away |
| `released` | none: a sender freed the transfer and waits for any device again |
| `progress` | `done_bytes`, `total_bytes`, `path` (`direct`, `relay` or `null`) |
| `file_done` | `path`, `size` |
| `verified` | `files`, `bytes` |
| `done` | `status` (`sent`, `received`), `files`, `bytes`, `moved_bytes`, `elapsed_ms`, and for a received text `text` |
| `error` | `status` (`cancelled`, `failed`, `refused` with exit code 5), `exit_code`, `message` |

`progress` comes at most twice a second.

## Where files go

Received files land in `--out` (default: the current folder). An existing file
is never replaced: the new one gets ` (1)`, ` (2)` and so on. A folder with an
existing name is merged into. While a file is incomplete it is called
`<name>.<six hex digits>.srsendd.part`; the digits come from the exact name, so
names that differ only in case never share one.

Resume records are kept in `SRSENDD_DATA_DIR`, else `~/.local/share/srsendd`
(Linux, Termux), `~/Library/Application Support/srsendd` (macOS) or
`%LOCALAPPDATA%\srsendd` (Windows).
