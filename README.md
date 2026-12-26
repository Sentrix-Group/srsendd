<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

<p align="center">
  <a href="https://github.com/Sentrix-Group/srsendd/releases/latest"><img src="https://img.shields.io/github/v/release/Sentrix-Group/srsendd?style=flat" alt="Latest release"></a>
  <a href="https://github.com/Sentrix-Group/srsendd/actions/workflows/ci.yml"><img src="https://github.com/Sentrix-Group/srsendd/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat" alt="License: MIT OR Apache-2.0"></a>
  <a href="https://github.com/Sentrix-Group/srsendd/graphs/contributors"><img src="https://img.shields.io/github/contributors/Sentrix-Group/srsendd?style=flat" alt="Contributors"></a>
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/devices.md"><img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20Android%20%7C%20Web-informational?style=flat" alt="Platforms: Linux, Windows, Android, Web"></a>
</p>

<p align="center">
  Built with <a href="https://github.com/n0-computer/iroh">iroh</a>, <a href="https://github.com/BLAKE3-team/BLAKE3">BLAKE3</a>, <a href="https://github.com/cberner/redb">redb</a>, <a href="https://ratatui.rs">Ratatui</a> and <a href="https://reliakit.satyakwok.dev/">reliakit</a>
</p>

# srsendd

Send files straight to another device. No cloud. No account. End-to-end encrypted.

Two devices, one ticket. The files go straight from one to the other.
When no direct path exists, the data goes through a relay, encrypted, so the relay cannot read it.

<img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/demo.gif" width="830" alt="A Windows terminal sends a 994 MB folder to an Android phone, sped up">

<p>
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-home.png" width="200" alt="Choose what to send.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-incoming.png" width="200" alt="See what is coming. Nothing is saved until you accept.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-receiving.png" width="200" alt="Speed and time left while the files arrive.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-done.png" width="200" alt="Done: complete, checked, saved in Download/srsendd.">
</p>

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/how-it-works-en-dark.svg">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/how-it-works-en-light.svg" alt="Two ways a file travels: directly between the two devices, or through a relay that only carries encrypted bytes and cannot read them" width="880">
</picture>

## Install

**In a browser, nothing to install:** open https://srsendd.com/app/ to send, or open the link the sender gives you to receive. Chrome, Edge, Firefox and Safari work; the page says `Path: relay` because a browser has no UDP, so it is slower than the programs.

**Command line.** On Linux:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**macOS:** there is no macOS program in 0.1.0. From 0.1.1 the line above installs it on a Mac too, Apple silicon and Intel. Until 0.1.1 is out, use the web app above in Safari, Chrome or Firefox; it sends and receives with the programs and with other browsers.

On Windows (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

Both install for the current user without admin rights, check the download against `SHA256SUMS`, and update when run again. You can also download an archive from the [releases page](https://github.com/Sentrix-Group/srsendd/releases), check it with `sha256sum -c SHA256SUMS` (the archives and the APK carry a build attestation: `gh attestation verify <file> -R Sentrix-Group/srsendd`) and put `srsendd` anywhere in your `PATH`.

These commands, and the ones on srsendd.com, are the only official ones. We never ask you to run a command from an issue comment, a chat message or an email.

**Android.** Download the `.apk` file from the latest release on the releases page and open it (allow installs from your browser when Android asks). This build checks for updates itself. In Termux, the `srsendd-aarch64-linux-android` archive is the command line.

**Nightly.** A build of `develop` after every change, for testing, which may be broken: the [nightly pre-release](https://github.com/Sentrix-Group/srsendd/releases/tag/nightly). Its Android app installs beside the normal one.

To build from source instead (Rust 1.91 or newer):

```sh
cargo install --locked --git https://github.com/Sentrix-Group/srsendd srsendd
```

What was tested, and on what, is in [docs/devices.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/devices.md). Short version: the command line in CI on Linux and Windows (macOS is built and tested on GitHub's Macs only, and no macOS program is released yet); the Android app on emulators with Android 10, 11 and 16; the web app in Chromium, Firefox and WebKit.

### The Windows Firewall question

The first time srsendd runs, Windows asks whether it may accept connections from the network. Windows asks this for any program that does so. It lets the other device reach yours directly.

Allow it on private networks, such as your home Wi-Fi. If you chose Cancel, Windows does not ask again. Change it under Windows Security > Firewall & network protection > Allow an app through firewall.

The publisher shows as "Unknown" because the Windows program is not code signed yet. To check a download yourself, compare it with `SHA256SUMS` on the release page. The install command does this for you.

### Uninstall

- **Linux:** `rm ~/.local/bin/srsendd`. If that folder was not in your `PATH`, the installer added two lines for it to `~/.profile`, and to `~/.bashrc` or `~/.zshrc` if you use them. Remove them if you like.
- **Windows:** delete the folder `%LOCALAPPDATA%\Programs\srsendd` and remove it from your user `PATH`.
- **Android:** uninstall the app. Received files stay in `Download/srsendd`.

Resume data for unfinished transfers is kept in `~/.local/share/srsendd` on Linux (or `$XDG_DATA_HOME/srsendd`) and `%LOCALAPPDATA%\srsendd` on Windows. Delete that folder too.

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
<url>` uses only that relay, `--relay off` none. The other side sees a name for
your device, "Linux computer" for example; `--name "Desk"` sets another. An interrupted transfer resumes
when the same `recv` command runs again, also after the sender was restarted
and gave a new ticket. Ctrl+C on the receiver keeps what it has, and the sender
waits 5 minutes for it to come back. Ctrl+C on the sender cancels.

`send --port <udp>` listens on a fixed UDP port. On a server behind a firewall,
allow that port (`sudo ufw allow 47900/udp`, then `send --port 47900`) so that
receivers can connect directly instead of through a relay.

Details and more screenshots:
[docs/cli-output.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/cli-output.md).

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | Failed |
| 2 | Wrong usage |
| 3 | Cancelled or declined |
| 4 | Data failed verification |
| 5 | Refused: another device is receiving, or the sender freed the transfer |

## Known issues

- No macOS program in 0.1.0: GitHub has had no macOS runners to build it on. It comes in 0.1.1. Mac users can use the web app now. The macOS builds are made and tested on GitHub's Macs, not on a Mac of ours.
- A transfer can rarely stall when the connection moves from a direct path to the relay in the middle of a transfer (we saw it once in about 250 test transfers on an emulator). The percentage stops and nothing moves. If nothing has moved for a minute, press Ctrl+C on the receiver (or close the transfer in the app) and run the same `srsendd recv <ticket>` again, or open the same link again: it continues from where it stopped. The cause is not found yet.
- A browser cannot connect directly; it always uses a relay. A tab that is refreshed or closed during a transfer loses it, and the sender waits 5 minutes for a receiver to come back.
- No Windows, macOS or Linux app with a window, and no iPhone app yet. The web app works in Safari, tested in WebKit only, not on a real iPhone.

## Run your own relay

When two devices cannot reach each other directly, the data goes through a
relay. srsendd uses two of its own, `relay-jkt.sentrixgroup.id` (Jakarta) and
`relay.sentrixgroup.id` (Singapore), and takes the nearest one that answers. If
neither does, only direct connections work; `--relay n0` also allows
[n0](https://n0.computer)'s public relays. To run your own, follow
[deploy/relay/README.md](https://github.com/Sentrix-Group/srsendd/blob/main/deploy/relay/README.md).

## What it is

srsendd moves files directly between two devices. It is written in Rust, built on
[iroh](https://github.com/n0-computer/iroh) 1.7 (QUIC), and uses its own transfer
protocol, `srsendd/1`. When no direct path exists, traffic goes through a relay. It uses the
[reliakit](https://reliakit.satyakwok.dev/) crates (`reliakit-*`) for encoding, retries, timeouts and limits.

### How it compares

- **LocalSend** sends between devices on the same local network, with no internet, and has apps for Windows, macOS, Linux, Android and iPhone. If everything you own is on one Wi-Fi, it is a good choice. srsendd also works when the devices are on different networks.
- **croc** is a command line tool that connects any two computers, directly or through a relay, with a short code phrase and end-to-end encryption. If you want short codes today, use croc. srsendd has tickets, links and QR codes instead, an Android app and a web app. Short codes are planned.

srsendd has no iPhone app and no desktop window yet.

## Planned features

- Short codes with a PAKE, a self-hostable rendezvous server and relay
- Apps for Windows, macOS and Linux, and later iOS. The Android app and the web app (send and receive in the browser, see [docs/devices.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/devices.md)) exist
- Nearby: find a device close to you without a link or a QR code, on Android first

The order is in [docs/architecture.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/architecture.md).

What runs on which system, and how the connection is made: [docs/devices.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/devices.md).

## Measurement

One machine, loopback, 1 GB of random data, release build, with verification and
fsync on, five runs: 181 to 239 MB/s (median 209). This says nothing about a
real LAN or the internet.

On real devices: 994 MB (one folder, 4 files) from a Windows 11 laptop to an Android phone on the same Wi-Fi took 48 seconds, 20.8 MB/s on average, over a direct connection. One run, on 25 December 2026. Your network decides the number.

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

See [CONTRIBUTING.md](https://github.com/Sentrix-Group/srsendd/blob/main/CONTRIBUTING.md). Report vulnerabilities as described in
[SECURITY.md](https://github.com/Sentrix-Group/srsendd/blob/main/SECURITY.md), not in public issues.

## Contributors

Thank you to everyone who has helped build srsendd.

<a href="https://github.com/Sentrix-Group/srsendd/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=Sentrix-Group/srsendd" alt="Contributors">
</a>

## License

Licensed under either of [MIT](https://github.com/Sentrix-Group/srsendd/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/Sentrix-Group/srsendd/blob/main/LICENSE-APACHE), at your option.

Unless you say otherwise, any contribution you submit is licensed as above, with no additional terms. See [CONTRIBUTING.md](https://github.com/Sentrix-Group/srsendd/blob/main/CONTRIBUTING.md).

## Star History

<a href="https://star-history.com/#Sentrix-Group/srsendd&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Sentrix-Group/srsendd&type=date&legend=top-left&theme=dark">
    <img src="https://api.star-history.com/chart?repos=Sentrix-Group/srsendd&type=date&legend=top-left" alt="Star history chart of Sentrix-Group/srsendd">
  </picture>
</a>
