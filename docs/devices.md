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
| iPhone and iPad | no | no | A web receiver is planned; there is no app yet. |

There is no release yet. Install from source, see the README.

## Browsers

There is no web app yet. The website only describes srsendd. A browser
receiver is planned; it can only use a relay, never a direct connection, and
will say so on screen.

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
