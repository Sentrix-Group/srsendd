# Devices

What runs where today, and how a transfer reaches the other device. "Tested"
says what checks it, so a row never claims more than that.

## Programs

| System | Builds | Tested | Notes |
| --- | --- | --- | --- |
| Linux x86_64 | yes | CI on every pull request, end to end, and a real transfer through the full screen in a pseudo terminal | The main development system. |
| Linux aarch64 | yes (release workflow) | built only | Static musl binary. |
| macOS (Apple silicon, Intel) | yes (release workflow), from 0.1.1 | Only on GitHub's Macs (macos-15, Apple silicon), never on a Mac of ours. The tests are started by hand on `main` before a release (the `macos` workflow), not by a push. A pull request that changes the installer builds both, checks their signatures after stripping, starts the Apple silicon build, starts the Intel build under Rosetta, and runs `install.sh` with an empty home folder and a new zsh | No real Intel Mac was tried, and no transfer was made by hand on a Mac. |
| Windows x86_64 | yes | CI on every pull request, end to end, and a transfer into the full screen in a ConPTY | Reserved names (`CON`, `NUL`), trailing dots and long paths are covered by `names.rs`. |
| Android app (`apps/android`) | yes, a debug APK in CI (a GitHub build that checks for updates and a store build) | CI on emulators with Android 10 (API 29), 11 (API 30) and 16 (API 36), against the command line; the update check on API 36; [by hand](#tested-by-hand), not in CI | Minimum Android 10. Sends and receives files, folders and text. |
| Android with Termux | yes (aarch64 build in the release workflow) | by hand on a phone, not in CI | Narrow terminals get a shorter progress bar. |
| iPhone and iPad | no | no | The web app sends and receives in Safari (tested in WebKit only, see below); there is no iOS app yet. |

`install.sh` and `install.ps1` install from the GitHub release (v0.1.0 is the first).

## Tested by hand

| What | Result | When |
| --- | --- | --- |
| Huawei tablet to Xiaomi phone, same Wi-Fi, direct | 994.4 MB in 14 s, 72 MB/s | 27 Dec 2026 |
| Received on an Android phone, Wi-Fi | 1.1 GB in 26 s, 41 MB/s | 26 Dec 2026 |
| Windows laptop to Android phone, same Wi-Fi, direct | 994 MB in 48 s | |
| From one Wi-Fi to another during a transfer | it went on | 25 Dec 2026, 0.1.0 |
| From mobile data to Wi-Fi during a transfer | did not work in 0.1.0, not tested again since | |
| Over a phone's hotspot | works (tested by the owner, no speed noted) | |
| Xiaomi phone to Huawei tablet with Nearby, same Wi-Fi, direct, codes compared, sender's screen off | 1.1 GB in 24 s, 45 MB/s | 28 Dec 2026, nightly build |
| Nearby over a hotspot, and from a phone to a laptop | not tested yet | |

## Browsers

A browser tab can send files, a folder or a text, and receive what the
program sends, at `/app/` or from a link (`/r/#ticket`). It never connects
directly: a browser has no UDP, so the path is always the relay, and the page
says `Path: relay`. A page sends up to 5 GiB and 1000 files in one transfer, and
the tab must stay open until the receiver has everything.

| Browser | Where the file goes | Tested |
| --- | --- | --- |
| Chrome, Edge (desktop) | straight to the file or folder you pick, as a stream | Chromium in CI, with the folder picker replaced by a folder of the browser's own storage, because a test cannot click a system dialog |
| Firefox | held in the browser's private storage by a worker, then one download link per file, and a button that deletes the copy | Firefox in CI |
| Safari (Mac, iPhone, iPad) | same as Firefox | WebKit in CI, which is not Safari itself; no real iPhone was tried |

Things to know: keep the tab open until it says VERIFIED; the private storage
path needs free space for the whole offer (the page checks); with more than one
file the page offers Download all as one zip (the files are stored without
compression, folders kept, written piece by piece from the private storage),
and each file can still be downloaded alone; a browser without the file pickers
(Firefox, Safari and, as far as we know, Chrome on Android) uses the private
storage path. Sending from a browser is tested from Chromium to the program and
to Chromium, Firefox and WebKit.

## How the connection is made

| Situation | Path | What to expect |
| --- | --- | --- |
| Same network | direct through the ticket's addresses, or relay | Fastest. Works with no internet access when the ticket carries a reachable address. |
| Same Wi-Fi or hotspot, with Nearby in the app | direct, found on the LAN | From 0.2.0. The sender picks the receiver from a list and both compare a four digit code. Tested from phone to tablet on the same Wi-Fi. Not tested yet over a hotspot or from a phone to a laptop. |
| Same network, with `--mdns` on both sides, mDNS allowed | direct, found on the LAN | The ticket's addresses are not needed. mDNS is off by default. |
| Different networks, one side with an open NAT | direct after hole punching | The relay is only used to start. |
| Both sides behind strict or double NAT | relay | Tested with two NATs in `crates/srsendd-e2e/net/cgnat.sh`. Slower than direct. |
| UDP blocked in one direction | relay, after about 8 seconds | Measured on a half-blocked link: 33 s before, 8 s now. |
| UDP blocked completely | relay over HTTPS | Works, slowest. |

The ticket names srsendd's own relays. n0's public relays are used only with
`--relay n0`.

Direct speed on one machine (loopback, 1 GB) is in [usage.md](usage.md#measurement). Speed through a
relay depends on the relay's link and has not been published here yet.
