# Install srsendd

**Command line.** On Linux and macOS:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

With Homebrew, on macOS or Linux:

```sh
brew install sentrix-group/tap/srsendd
```

The two scripts install for the current user without admin rights, check the download against `SHA256SUMS`, and update when run again. You can also download an archive from the [releases page](https://github.com/Sentrix-Group/srsendd/releases), check it with `sha256sum -c SHA256SUMS` (the archives and the APK carry a build attestation: `gh attestation verify <file> -R Sentrix-Group/srsendd`) and put `srsendd` anywhere in your `PATH`.

These commands, and the ones on srsendd.com, are the only official ones. We never ask you to run a command from an issue comment, a chat message or an email.

**Android.** Download the `.apk` file from the latest release on the releases page and open it (allow installs from your browser when Android asks). It needs a phone with a 64-bit ARM processor (arm64). This build checks for updates itself. In Termux, the `srsendd-aarch64-linux-android` archive is the command line.

**Nightly.** A build of `develop` after every change, for testing, which may be broken: the [nightly pre-release](https://github.com/Sentrix-Group/srsendd/releases/tag/nightly). It installs beside the normal one: the Android app as "srsendd Nightly", the command line as `srsendd-nightly`. Run the command again for a newer build. On Linux (there is no nightly build for macOS yet):

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/download/nightly/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/download/nightly/install.ps1 | iex
```

## The Windows Firewall question

The first time srsendd runs, Windows asks whether it may accept connections from the network. Windows asks this for any program that does so. It lets the other device reach yours directly.

Allow it on private networks, such as your home Wi-Fi. If you chose Cancel, Windows does not ask again. Change it under Windows Security > Firewall & network protection > Allow an app through firewall.

The publisher shows as "Unknown" because the Windows program is not code signed yet. To check a download yourself, compare it with `SHA256SUMS` on the release page. The install command does this for you.

## Uninstall

- **Linux and macOS:** `rm ~/.local/bin/srsendd`. If that folder was not in your `PATH`, the installer added two lines for it to `~/.profile`, and to `~/.bashrc` or `~/.zshrc` if you use them. Remove them if you like.
- **Windows:** delete the folder `%LOCALAPPDATA%\Programs\srsendd` and remove it from your user `PATH`.
- **Nightly:** `rm ~/.local/bin/srsendd-nightly`, or on Windows the folder `%LOCALAPPDATA%\Programs\srsendd-nightly`. It uses the same lines in your `PATH` as `srsendd` on Linux.
- **Homebrew:** `brew uninstall srsendd`.
- **Android:** uninstall the app. Received files stay in `Download/srsendd`.

Resume data for unfinished transfers is kept in `~/.local/share/srsendd` on Linux (or `$XDG_DATA_HOME/srsendd`), `~/Library/Application Support/srsendd` on macOS and `%LOCALAPPDATA%\srsendd` on Windows. Delete that folder too.

## Build from source

Needs Rust 1.91 or newer. With rustup, the version pinned in
`rust-toolchain.toml` is installed automatically.

```sh
git clone https://github.com/Sentrix-Group/srsendd
cd srsendd
cargo build --release
cargo test --workspace
```

Or install the published version from crates.io. This way does not update itself: run the command again for a newer version.

```sh
cargo install srsendd --locked
```
