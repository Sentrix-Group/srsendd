<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

<h3 align="center">Send files straight to another device. No cloud, no account.</h3>

<p align="center">
  <a href="https://github.com/Sentrix-Group/srsendd/releases/latest"><img src="https://img.shields.io/github/v/release/Sentrix-Group/srsendd?style=flat" alt="Latest release"></a>
  <a href="https://crates.io/crates/srsendd"><img src="https://img.shields.io/crates/v/srsendd?style=flat" alt="crates.io version"></a>
  <a href="https://github.com/Sentrix-Group/srsendd/actions/workflows/ci.yml"><img src="https://github.com/Sentrix-Group/srsendd/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat" alt="License: MIT OR Apache-2.0"></a>
  <a href="https://rustyard.store/apps/srsendd/"><img src="https://rustyard.store/badge.svg" alt="Listed on Rustyard"></a>
</p>

<p align="center">
  <a href="https://srsendd.com">Website</a> ·
  <a href="https://srsendd.com/app/">Web app</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/releases/latest">Download</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/discussions">Discussions</a>
</p>

<p align="center">
  <a href="https://github.com/Sentrix-Group/srsendd#readme">English</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md">Bahasa Indonesia</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md">简体中文</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md">日本語</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md">Español</a> ·
  <a href="https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md">Português</a>
</p>

<img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/demo.gif" width="880" alt="A Windows terminal sends a 994 MB folder to an Android phone, sped up">

- **Works on the same Wi-Fi without internet**, and between two cities.
- **End-to-end encrypted.** If the devices cannot connect directly, a relay passes the data on and cannot read it.
- **You see what is coming first.** Nothing is saved until you accept.
- **Picks up where it stopped**, and checks every file when it arrives.
- **Free and open source.** No ads, no tracking.

## Install

**Web:** open [srsendd.com/app](https://srsendd.com/app/). Nothing to install.

**Android:** download the `.apk` from the [latest release](https://github.com/Sentrix-Group/srsendd/releases/latest) and open it.

**Linux and macOS:**

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows**, in PowerShell:

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**With Rust:** this way does not update itself, run it again for a newer version.

```sh
cargo install srsendd --locked
```

Only use the commands on this page and on srsendd.com. Checksums, the Windows Firewall question, nightly builds and uninstall: [docs/install.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/install.md).

## Use

**On a phone:** choose what to send, then let the other phone scan the QR code or open the link. From 0.2.0 you can also pick the other phone under Nearby, when it has the Receive page open on the same Wi-Fi. Nearby is in the nightly build now.

<p align="center">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-home.png" width="24%" alt="Choose what to send.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-incoming.png" width="24%" alt="See what is coming before you accept.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-receiving.png" width="24%" alt="Speed and time left while the files arrive.">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/web/screens/android-done.png" width="24%" alt="Done: complete and checked.">
</p>

**In a terminal:** type `srsendd` for the menu, or use the two commands:

```sh
srsendd send photos/     # shows a QR code and a ticket, then waits
srsendd recv <ticket>    # shows what is coming, asks, receives
```

All options and exit codes: [docs/usage.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/usage.md).

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/how-it-works-en-dark.svg">
  <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/how-it-works-en-light.svg" alt="Two ways a file travels: directly between the two devices, or through a relay that only carries encrypted bytes and cannot read them" width="880">
</picture>

Free relay included, or [run your own](https://github.com/Sentrix-Group/srsendd/blob/main/deploy/relay/README.md). More detail: [protocol](https://github.com/Sentrix-Group/srsendd/blob/main/docs/protocol.md), [threat model](https://github.com/Sentrix-Group/srsendd/blob/main/docs/threat-model.md), [tested devices](https://github.com/Sentrix-Group/srsendd/blob/main/docs/devices.md).

## Good to know

- The web app always uses a relay. The Android app and the terminal can connect directly, which is faster.
- There is no iPhone app and no desktop app with a window yet.
- srsendd is young. [Known issues](https://github.com/Sentrix-Group/srsendd/blob/main/docs/usage.md#known-issues).

## Contributing

Ideas and bug reports are welcome, in [Discussions](https://github.com/Sentrix-Group/srsendd/discussions) or [Issues](https://github.com/Sentrix-Group/srsendd/issues). For code, start with [CONTRIBUTING.md](https://github.com/Sentrix-Group/srsendd/blob/main/CONTRIBUTING.md). Report security problems [privately](https://github.com/Sentrix-Group/srsendd/blob/main/SECURITY.md).

Built with [iroh](https://github.com/n0-computer/iroh), [BLAKE3](https://github.com/BLAKE3-team/BLAKE3), [redb](https://github.com/cberner/redb), [Ratatui](https://ratatui.rs) and [reliakit](https://reliakit.satyakwok.dev/).

## License

[MIT](https://github.com/Sentrix-Group/srsendd/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/Sentrix-Group/srsendd/blob/main/LICENSE-APACHE), at your option.
