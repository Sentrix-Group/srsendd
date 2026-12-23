# srsendd

P2P file transfer: on a LAN, offline, and over long distances.

**Status: pre-release.** `send` and `recv` work and are tested on one machine
per platform in CI; nothing is released or published yet, and the protocol may
still change.

![srsendd receiving a folder](docs/images/receive.svg)

## Install

There is no release yet. Build it from source (Rust 1.91 or newer):

```sh
cargo install --locked --git https://github.com/Sentrix-Group/srsendd srsendd
```

A `release` workflow that builds static Linux (x86_64, aarch64), macOS (Intel,
Apple silicon), Windows and Android/Termux binaries, with `SHA256SUMS` and build
attestations, is in the repository and is started by hand. Its output is not
published anywhere yet.

## Use

Two commands, on two devices:

```sh
srsendd send photos/            # prints a ticket and waits
srsendd recv <ticket>           # shows the offer, asks, receives
```

More:

```sh
srsendd send photos/ report.pdf      # several files and folders
srsendd recv <ticket> --out inbox    # into a folder
srsendd send --text "hello"          # or: echo hello | srsendd send
```

`recv --yes` skips the question. `--json` prints one event per line. `--relay
<url>` uses only that relay, `--relay off` none. An interrupted transfer resumes
when the same `recv` command runs again, also after the sender was restarted
and gave a new ticket. Ctrl+C on the receiver keeps what it has, and the sender
waits 5 minutes for it to come back. Ctrl+C on the sender cancels.

`send --port <udp>` listens on a fixed UDP port. On a server behind a firewall,
allow that port (`sudo ufw allow 47900/udp`, then `send --port 47900`) so that
receivers can connect directly instead of through a relay.

Details and more screenshots:
[docs/cli-output.md](docs/cli-output.md).

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | Failed |
| 2 | Wrong usage |
| 3 | Cancelled or declined |
| 4 | Data failed verification |

## Run your own relay

When two devices cannot reach each other directly, the data goes through a
relay. srsendd uses two of its own, `relay-jkt.sentrixgroup.id` (Jakarta) and
`relay.sentrixgroup.id` (Singapore), and takes the nearest one that answers. If
neither does, only direct connections work; `--relay n0` also allows
[n0](https://n0.computer)'s public relays. To run your own, follow
[deploy/relay/README.md](deploy/relay/README.md).

## What it is

srsendd moves files directly between two devices. It is written in Rust, built on
[iroh](https://github.com/n0-computer/iroh) 1.7 (QUIC), and uses its own transfer
protocol, `srsendd/1`. When no direct path exists, traffic goes through a relay. It uses the
[reliakit](https://reliakit.satyakwok.dev/) crates (`reliakit-*`) for encoding, retries, timeouts and limits.

## Planned features

- Short codes with a PAKE, a self-hostable rendezvous server and relay
- Apps for Windows, macOS and Linux, and later iOS. The Android app and the web app (send and receive in the browser, see [docs/devices.md](docs/devices.md)) exist

The order is in [docs/architecture.md](docs/architecture.md).

What runs on which system, and how the connection is made: [docs/devices.md](docs/devices.md).

## Measurement

One machine, loopback, 1 GB of random data, release build, with verification and
fsync on, five runs: 181 to 239 MB/s (median 209). This says nothing about a
real LAN or the internet.

## Build

Needs Rust 1.91 or newer. With rustup, the version pinned in
`rust-toolchain.toml` is installed automatically.

```sh
git clone https://github.com/Sentrix-Group/srsendd
cd srsendd
cargo build --release
cargo test --workspace
```

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities as described in
[SECURITY.md](SECURITY.md), not in public issues.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Unless you say otherwise, any contribution you submit is licensed as above, with no additional terms. See [CONTRIBUTING.md](CONTRIBUTING.md).
