# srsendd

P2P file transfer: on a LAN, offline, and over long distances.

**Status: pre-alpha, not usable yet.** The repository holds the project skeleton.
The `srsendd` binary only prints that it is not implemented.

## What it is

srsendd moves files directly between two devices. It is written in Rust, built on
[iroh](https://github.com/n0-computer/iroh) 1.7 (QUIC), and uses its own transfer
protocol, `srsendd/1`. When no direct path exists, traffic goes through a relay.

## Planned features

- Send and receive with a ticket, over a LAN or the internet
- Files, folders and text
- Resume after an interruption, with BLAKE3 verification
- Short codes with a PAKE, a self-hostable rendezvous server and relay
- Apps for Android, Windows, macOS, Linux and later iOS, and a web receiver

The order is in [docs/architecture.md](docs/architecture.md).

## Early measurements

These come from a throwaway prototype, not from the code in this repository.
Each is a **spike measurement** on a single VPS over loopback, so it says nothing
about a real LAN or the internet.

| Spike measurement | Result |
|---|---|
| Throughput, 1 GB, loopback, median of 3 runs | 167.5 MB/s |
| Time to first byte at the receiver, 10 GB, loopback, 1 run | 63 ms |
| Resume after `kill -9` of the receiver, 1 GB | 20 of 20 files byte-identical |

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

[MIT](LICENSE).
