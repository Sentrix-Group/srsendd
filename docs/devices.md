# Devices

What runs where today, and how a transfer reaches the other device. "Tested"
says what checks it, so a row never claims more than that.

## Programs

| System | Builds | Tested | Notes |
| --- | --- | --- | --- |
| Linux x86_64 | yes | CI on every pull request, end to end | The main development system. |
| Linux aarch64 | yes (release workflow) | built only | Static musl binary. |
| macOS (Apple silicon, Intel) | yes (release workflow) | CI tests on each push to `main` | No pull request runs them. |
| Windows x86_64 | yes | CI on every pull request, end to end | Reserved names (`CON`, `NUL`), trailing dots and long paths are covered by `names.rs`. |
| Android with Termux | yes (aarch64 build in the release workflow) | by hand on a phone, not in CI | Narrow terminals get a shorter progress bar. |
| iPhone and iPad | no | no | The web app runs in Safari (tested in WebKit only, see below); there is no iOS app yet. |

There is no release yet. Install from source, see the README.

## Browsers

A browser tab can receive what the program sends, at `/app/` or from a link
(`/r/#ticket`). It never connects directly: a browser has no UDP, so the path
is always the relay, and the page says `Path: relay`. Sending from a browser
is not built yet.

| Browser | Where the file goes | Tested |
| --- | --- | --- |
| Chrome, Edge (desktop) | straight to the file or folder you pick, as a stream | Chromium in CI, with the folder picker replaced by a folder of the browser's own storage, because a test cannot click a system dialog |
| Firefox | held in the browser's private storage by a worker, then one download link per file, and a button that deletes the copy | Firefox in CI |
| Safari (Mac, iPhone, iPad) | same as Firefox | WebKit in CI, which is not Safari itself; no real iPhone was tried |

Things to know: keep the tab open until it says VERIFIED; the private storage
path needs free space for the whole offer (the page checks); one file at a
time can be downloaded, there is no zip; a browser without the file pickers
(Firefox, Safari and, as far as we know, Chrome on Android) uses the private
storage path.

## How the connection is made

| Situation | Path | What to expect |
| --- | --- | --- |
| Same network, mDNS allowed | direct, found on the LAN | Fastest. Works with no internet access. |
| Same network, mDNS blocked | direct through the ticket's addresses, or relay | Works when the ticket carries a reachable address. `--no-mdns` turns mDNS off on purpose. |
| Different networks, one side with an open NAT | direct after hole punching | The relay is only used to start. |
| Both sides behind strict or double NAT | relay | Tested with two NATs in `crates/srsendd-e2e/net/cgnat.sh`. Slower than direct. |
| UDP blocked in one direction | relay, after about 8 seconds | Measured on a half-blocked link: 33 s before, 8 s now. |
| UDP blocked completely | relay over HTTPS | Works, slowest. |

The ticket names srsendd's own relays. n0's public relays are used only with
`--relay n0`.

Direct speed on one machine (loopback, 1 GB) is in the README. Speed through a
relay depends on the relay's link and has not been published here yet.
