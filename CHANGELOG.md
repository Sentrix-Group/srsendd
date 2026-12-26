# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Android: two sounds of its own, one when an offer comes in and one when a transfer is finished, with a switch "Sounds" in Settings. A phone on vibrate, silent or Do Not Disturb stays silent, and music goes on. While the app is not on screen a notification says that an offer came in, that a transfer finished or that it did not, with no file names. On the Incoming and Done screens the picture and its texts are centred, the parcel hops while it waits, and the box opens once.
- Android: when the phone falls from Wi-Fi to mobile data during a transfer, the transfer stops and the app asks first: "600 MB left. Continue on mobile data?". What already arrived is kept, and the transfer goes on by itself if Wi-Fi comes back within 5 minutes. A transfer that was started on mobile data is not asked about (#109).
- Both sides see a name for the other device, before a receiver accepts and while a sender waits: "From Google Pixel 8". The default says the kind of device and nothing about the owner: maker and model on Android, browser and system in the web app ("Chrome on Windows"), and "Windows computer", "Linux computer" or "Mac" for the program. It can be changed in Settings on Android and in the full screen, and with `--name`. Names are claims, at most 32 characters, cleaned on both sides; 0.1.0 sends none and still works both ways (#110).
- Android, check screen: a tap on a photo or a video opens a large preview inside the app, with the name and the size under it, "Close" and "Remove from the list". It works for every source (photo picker, file picker, camera, share) because the app reads the file itself and hands nothing to another app. A video shows one still picture with a play mark; other files open in the phone's own app as before (#144).
- Android: a receiver is told when the sender is already sending to another device ("The sender is busy") or gave the transfer to another device ("Taken by another device"), with what to do. A sender sees that another device tried and was turned away, and has a button "Let another device receive" that frees the transfer. While a transfer runs it asks first, because the transfer stops (#130).
- Android and the full screen: while a transfer goes through a relay or straight over the internet, one line says "Next to each other? Use the same Wi-Fi or a hotspot, it is much faster." It never shows on the same network. A narrow terminal says it in fewer words (#112).
- A short README in Chinese, Japanese, Spanish, Portuguese and Indonesian in `docs/readme`, and a line with the languages at the top of `README.md` (#166).
- macOS: `install.sh` installs the command line tool on a Mac, Apple silicon and Intel, from 0.1.1 on. 0.1.0 has no macOS build, and the script says so. An Intel shell under Rosetta gets the Apple silicon build. A new Mac has no `~/.zshrc`, and zsh does not read `~/.profile`: the script makes `~/.zshrc`, so a new terminal finds `srsendd`. The line about uninstalling names the files that carry the PATH lines. Built and tested on GitHub's Macs, not on a Mac of ours.
- Android: "Camera" on the Send screen takes a photo or a video with the phone's own camera app and puts it on the check screen. The shot is kept only for the transfer, in the app's cache, and is deleted with it; nothing goes to the gallery.

- Nightly builds: after every change to the programs on `develop`, a workflow builds Linux x86_64 and arm64, Windows, the Termux command line and the Android app and replaces the files of one pre-release, `nightly`. The Android app in it is "srsendd Nightly" (`id.sentrixgroup.srsendd.nightly`), signed with its own key: it installs beside the normal app and updates itself only from that pre-release. A nightly build shows its own version, `<version>-nightly.<build>+<commit>`, in `srsendd --version`, the full screen and the app.

- Website and README: one measured transfer, four screens of the Android app, a comparison with other tools, who makes srsendd, ten more questions, and links to the nightly builds, the changelog and a contact address. The README explains the Windows Firewall question and how to uninstall. The repository has a code of conduct and a pull request template.

### Changed

- Website: the message form is switched off until its server is live, and the home page shows the mail address. The texts about the web app's speed name no number, and the answer about how much can be sent is new.
- Relay files in `deploy/relay`: `LIMIT_BYTES=0` makes `budget.sh` count without stopping, it keeps a total since the count began, and `limit.nft` limits each address (optional).
- Website: a new home page. It starts with the device you use (Android, web, terminal), shows the recording and the three steps, and has a form to send us a message, with its part in the privacy text. Every page has the same language menu and footer, and the pictures of the site are files in `assets/web`. The comparison with other tools and the status part are gone.
- Web app: a new screen. Choosing files is one large button that also takes a drop, text has its own mode, two cards under the tool lead to the apps and to the common questions, the footer is one row, and the language is chosen from a small menu. Indonesian says "terputus" and the about part of the home page is called "About srsendd".
- Android, Settings: "Report a problem" is "Send feedback", for a problem or an idea. It asks how: by email, with your own mail app and a mail that starts with the app version, the Android version and the phone model, or on GitHub, where you pick a form. A phone with no mail app shows the address with a button to copy it. srsendd does not send the mail, you do, and the privacy text says so (#164).
- Web app page: the heading and the title of the browser tab say what the page does ("Send files straight to another device.", "Receive files on this device."). The two tabs that work come first. The limits (5 GiB, 1,000 files) stand under the choose buttons. The drop area shows only with a mouse. No focus is set when the page opens. The licences and "Made by" links stand in the footer only, the footer lines up with the app and sits at the bottom of a short page, and the mail address is no longer cut before ".id" on a phone. A file dropped anywhere on the page is taken, and text dragged into the message box still lands there (#168).
- Android, updates: when an update does not work, Settings says why: no connection, GitHub did not answer, too many requests, the file did not match, or the install was refused or cancelled. After a connection error or an error of GitHub's server (HTTP 5xx) the app tries again up to three times, a few seconds apart, before it says so.
- Website: the text about srsendd starts with what it is: from device to device, encrypted, checked, continues where it stopped, free and without ads.
- Android, the check screen before sending: a photo and a video show a small picture of themselves, other files an icon of their kind, and a tap on a file opens it in the phone's own app. The list stays light with hundreds of files.
- Android, Settings: the rows stand in groups (General, Files, Updates, More), with text, value, arrow and switch centred on each other and one line between rows. A switch no longer writes "On" or "Off"; a screen reader still says it. "Check for updates" checks for a new version and shows the result under it, also with "Update automatically" off, which then only stops the daily check. "About srsendd" is a screen of its own with the version, the website, the source code, the privacy text and the licences (#156).
- Android, a licence text: the lines of a paragraph are joined, so the screen wraps them once and no word stands alone on a line.
- Android, the licence list: a gap between the search box and the first row.
- Android, the scan screen: the hint stands under the gold corners with a gap, not on them.
- Website: the button in the header is "Download" and leads to the downloads, the Android section has a download button, and the note under the main buttons and the question about internet say that the web app always needs internet and is slower.
- Open source licences, website and Android app: the packages are a list with name, version and licence and a search, and a package opens its licence text. Before, both showed one text of about 25,000 lines. Every text is still included.
- The privacy text says from which version a thing holds: no announcing on the local network, "Send feedback" and the check you start yourself in Settings are from 0.1.1, and 0.1.0 announces itself unless `--no-mdns` is given.
- The sender no longer announces itself on the local network by default, and the receiver no longer looks for it there. `--mdns` turns local network discovery on. `--no-mdns` is still accepted and does nothing. The Android app no longer asks for the multicast permission.
- The three packages (`srsendd`, `srsendd-core`, `srsendd-proto`) carry the licence files and a readme. The README links and images are full addresses, so they show on crates.io as well as on GitHub.
- Exit code 5 (`REFUSED`) is in the exit code tables, and `SECURITY.md` says the latest release gets fixes.
- Website: the footer is four groups of links (product, project, legal, contact) with one link a line, on every page and in the app. On a narrow screen the comparison shows one card per tool instead of a table that scrolls. The "soon" label is gone from the command line example and from the caption of the app preview, which are released.
- Website: planned things are labelled "soon" ("segera") instead of a version that is already out, and the title and description of the app page say that it sends as well as receives.
- Android, home: the parcel moves slowly along the line from one phone to the other and repeats. It stays in the centre when animations are off in the system settings.
- Android, Settings: About starts with one line on what the app does, and "Made by Sentrix Group" is centred.
- The Android app and the full screen name the route of a transfer with the same words: "direct · same network", "direct · internet" or "relay". Android used to say "WiFi" also for a device on a cable.

### Fixed

- Android, sending: when the receiver goes away in the middle of a transfer, the screen says that it waits for it to come back. It kept saying "Sending".
- Android: a `https://srsendd.com/r/` link opens the app on Android 12 and newer, where it went to the browser. The app asks Android to check the site, and the site names the app and the nightly app in `/.well-known/assetlinks.json`. Where Android still opens the browser, the receive page asks on an Android phone: "Open in srsendd", "Open in srsendd Nightly" or "Continue in the browser". The same link opened a second time fills the field again. A link of the old address `srsendd.sentrixgroup.id` no longer opens the app directly: that address redirects, so it opens in the browser first.
- Android, found on two real phones: Cancel and the arrow on the "Contacting the sender" screen did nothing and now go back at once; the texts no longer promise that the app keeps running in the background and say to come back after sending the link, because some phones pause the sender; and when a transfer does not run inside one network while a VPN is on, the hint says to turn the VPN off (the VPN state is read on the phone and goes nowhere).
- A complete transfer no longer waits up to half a minute at its end when the other side does not answer the goodbye, as after a move away from a slow relay. Both sides give their connections two seconds to close once everything has arrived; after a stop, a cancel or an error the close takes the time it needs, as before.
- The program could end by itself in the middle of a transfer, now and then, most often when the path between the two devices changed (on Windows without a message). The cause is in the network library, in the request to answer less often, so that request is no longer made. A browser that receives over a fast relay of your own gets slower by it, about 13 to 27% in our measurement; over the public relays it makes no difference.
- Tests on macOS: the tests of `--mdns` run as root there, because macOS 15 lets no other program on a build machine reach the local network. A failing one prints what the program wrote and what a send to the group answers.
- Full screen, the screen with the link: when the device that connected goes away without accepting, Esc and Ctrl+C stop at once again instead of asking. The engine tells its front ends that nobody is connected any more (#134).
- A transfer that started through the relay because no direct path was there moves to a direct path when one opens, without showing a lost connection on either side. Until now it stayed on the relay to the end (#108).
- Tests, Android: the test that receives from the command line waits until the keyboard has gone and the buttons stand still before it taps, as the other tests on that screen did already. A tap now and then landed beside the button on Android 11 (#141).
- Android, updates: a download you started with "Check for updates" goes on when you leave the app, with a notification while it runs. A download that was cut short continues where it was the next time, and the whole file is still checked against its hash before anything is installed. On a phone that never ran the daily check, the app checks when it is opened and the last check is older than a day and a half, on Wi-Fi as before (#143).
- Android, updates: a full storage is no longer shown as "No connection". Settings says that there is not enough free storage, and the download is not tried again by itself.
- Android, sending: until the other device accepts, the screen says "Waiting for the other device to accept" and shows no percent. It said "Sending 0%" before (#116).
- Android, the Done screen after several files: the button is "Open folder" and opens Download/srsendd in the files app. It was "Open file" and opened the general list of downloads (#117).
- Full screen, the Send screen: a path that does not exist shows no parcel and no "Press Enter", and a folder shows the files in it and their size, for example "4 files · 994 MB", counted in the background.
- Full screen, the screen with the link: Esc and Ctrl+C stop at once while no device is connected. With a device connected they ask first, and the question and its keys are shown. `c` copies the link every time, also while the question is open.
- Android, scanning: on a wide screen the camera picture ran out of its box and behind the field for a link. It stays inside now, and the hint under the frame has a dark background, so it reads on a bright picture.

## [0.1.0] - 2026-12-24

First release.

There is no macOS program in 0.1.0: the builds need a macOS runner and GitHub has had none free (actions/runner#4833). It comes in 0.1.1. On a Mac, use the web app. `install.sh` says this on a Mac instead of failing to download.

### Changed

- The full screen paints the whole terminal in its background colour, also in a big window, and a problem on the receiving side is titled "Receive".
- The website and the web app move to https://srsendd.com, and links the apps make look like `https://srsendd.com/r/#ticket`. The command line and the apps still read links from the old address, and Android still opens them. The relays and the ticket format are unchanged.

### Added

- The main button of the landing page opens the web app ("Send from the browser" / "Kirim lewat browser"), with "How it works" as the second link. Texts that still called the browser "planned" or "soon" now say it exists; the command line tool and the Android app are still shown as not released, and no download is offered.
- The site remembers the language chosen with the language link (local storage) and opens every page with two languages in it, including `/r/`. With no choice, an English address goes to `/id/` when the browser's first language is Indonesian; nothing moves where storage is blocked. The link names the language it goes to, "Bahasa Indonesia" or "English". On `/r/`, changing the language while a transfer is open asks first and keeps the ticket.
- The web receiver offers Download all as one zip when it holds more than one file in the browser's private storage. The zip keeps the folders, stores the files without compressing them, and is written piece by piece from the stored files, so its memory use does not grow with the transfer. Single downloads stay. Checked against Python's zipfile, over 4 GiB and with 70000 entries, and through the real page in Chromium and Firefox.
- The web app pages (`/app/` and `/r/`, both languages) carry link preview tags (title, description, a 1200 by 630 picture made for a small thumbnail, Twitter card). `/r/` keeps noindex, the preview address is the page without any `#` part, and the footer says Made by Sentrix Group with the group's symbol, linking to sentrixgroup.id.
- `srsendd recv` also takes a full link (`https://srsendd.sentrixgroup.id/r/#srs2...`), with spaces, line breaks or quotes around it, not only the ticket.
- Android: the lost connection screen tells apart no network (opens the Wi-Fi settings), reconnecting, and the other device not answering, and every tap answers; the notification says the same. A receiver contacting the sender shows Contacting the sender, not Receiving 0 percent, and admits after 12 seconds that the sender may be done. The finished screen shows the route, the time taken and the average speed also when receiving. Settings has an About group (website, source code, report a problem, privacy, licences, one version) and Made by Sentrix Group with the group's symbol; values of Language and File location sit against their arrows.
- One transfer goes to one receiver. A device that is not the one receiving is turned away before it is shown what is offered, and the receiver that was killed or lost its network comes back as itself and resumes, with a 5 minute wait. The sender can free the transfer at once: type `f` and Enter. New events `OtherDeviceTried` and `Released`; docs/protocol.md and the threat model describe it. A build from before this keeps working on its own.
- `install.sh` and `install.ps1`: install srsendd for the current user with no admin rights, so that typing `srsendd` works in any folder. They download from a GitHub release over HTTPS, stop if the SHA-256 differs from SHA256SUMS, add the folder to the PATH once, update when run again, and print how to uninstall. Tested in CI on Linux and on Windows PowerShell 5.1 and 7 with a fake release.
- The GitHub build of the Android app can update itself: it asks once, checks daily, downloads on Wi-Fi, checks the hash and that the package, signing key and version are right, and installs when no transfer runs. The release workflow signs the APK from secrets of a protected environment, adds third-party licences and makes a draft release with generated notes; docs/releasing.md has the steps. The Play-style build has none of this code.
- A full screen for `srsendd` with no command in a terminal, replacing the small menu: home, send (drop a file or type a path, or a text), the link with a QR code where the window is big enough (the whole link is always shown and `c` copies it), receive, the offer, progress with the route and the lost-connection state, done, problems and settings (save folder, automatic or same network only, colours; kept per user and used only by this screen). It uses the same engine and events as `send` and `recv`, whose output, pipes and `--json` are unchanged. It asks before stopping a transfer, prints the result and the saved folder after quitting, follows `NO_COLOR` and resizing, and always restores the terminal. When it cannot start, or with `SRSENDD_PLAIN_MENU` set, the plain menu is used.
- A small menu when `srsendd` starts with no arguments in a terminal (a double click on Windows): send (type or drag a file in), receive (paste a ticket), quit. The window waits for Enter after the result, also after an error. With no terminal, or with `--json`, nothing changes: the help text is printed as before.
- `srsendd-core` for app front ends: `Content::Items` (files and folders a front end lists itself, each opened lazily when its turn comes, with the same name rules as a walked folder), `NetworkChanges` (a hook that tells the endpoint the network changed, for Android) and `Event::PeerNetwork` (whether a direct address is local or on the internet). The command line and its `--json` output are unchanged.
- `srsendd-android`, a JNI bridge for the Android app, and `apps/android`, a first app (Kotlin and Jetpack Compose, debug builds) that sends and receives files, folders and text. CI builds the APK and tests it on emulators against the command line.
- Project skeleton: workspace, crate stubs, documentation and CI.
- `srsendd-wasm`: the first piece of the browser engine. It binds a relay-only endpoint; CI builds it for `wasm32-unknown-unknown` and checks that ML-KEM is in the build and that no native networking crate is.
- Website in `web/`, in English and Indonesian.
- Website: canonical and language alternate links with full URLs, Open Graph
  and Twitter tags with a 1200 by 630 image (drawn by `web/design/render-og.sh`),
  `sitemap.xml`, `robots.txt`, `favicon.ico`, and font preload so text does not
  jump when the fonts arrive (layout shift on a slow link, desktop: 0.027 to
  0.020).
- `SECURITY.md`: what to include, what to expect, scope.
- `docs/devices.md`: systems, what tests each, and how a connection is made.
- Web app: send files, a folder or a text from a browser tab (`/app/` opens on Send). The page shows a link, a QR code and `Path: relay`, reads the files piece by piece and must stay open until the receiver has them. One transfer is limited to 5 GiB and 1000 files. Tested from Chromium to the program and to Chromium, Firefox and WebKit.
- Web app: receive files in a browser tab, `/app/` and `/r/#ticket`, through a relay (Chrome and Edge save to disk; Firefox and Safari use private browser storage). The privacy policy has a section on it.
- `srsendd send` and `srsendd recv`: files, folders and text over LAN and
  internet, resume after interruptions, BLAKE3 verification, JSON output.
- `send --port` for a fixed UDP port.
- The srsendd relays in Jakarta and Singapore are the default. A ticket names
  both, so it keeps working when one of them goes down.
- `--relay n0` also allows n0's public relays when neither of ours answers.
  Without it only direct connections work then, and `send` says so.
- `recv` tries again for about 90 seconds while the sender does not answer. A
  dial not through after 5 seconds is joined by one over the relay alone, which
  reaches a sender that can receive UDP and not send it.
- The ticket carries its own version (`srs2...`, about 90 characters instead of
  about 200), apart from the protocol version, which is checked in the
  handshake. New builds read `srs1` tickets too; an older build given an `srs2`
  ticket says it is from a newer srsendd and to update. The two srsendd relays
  are one flag in the ticket, so that list is part of the format. A ticket or a
  peer of another version stops with a message that says to update srsendd.
  Tickets made before tickets had a version no longer work.
- The sender shows what the receiver holds, not what it queued, when both sides
  are new enough: the receiver reports twice a second and the sender does not
  trust the number (never back, never past what was sent, rate limited). With an
  older peer the sender shows what it handed to the network, as before.
- `--no-mdns` and `--no-port-mapping` turn off local network discovery and the
  request to the router.
- Fuzzing of tickets, and a weekly longer run of every fuzz target.
- Third party licences: every release archive holds `THIRD-PARTY-LICENSES.txt` for the crates of that
  build, and the website has a licences page (English and Indonesian) for the crates and fonts of the
  WebAssembly build, linked from the footer and the web app. CI fails when a list is out of date.
- `release` workflow, by hand only: static Linux, macOS, Windows and Android
  binaries with `SHA256SUMS` and build attestations. Nothing is published.
- `deploy/relay/`: how to run your own relay.

### Changed

- The Android Device not found text now says first that the other device may be done or closed and a new code or link is needed, then gives the Wi-Fi or hotspot advice for when there is no internet. It says device, not phone, in both languages.
- The licence is MIT OR Apache-2.0, at the user's option, with the same copyright holder. `LICENSE` is now `LICENSE-MIT`, `LICENSE-APACHE` is new, and both are in every release archive. Contributions are accepted under both.
- The version is 0.1.0 everywhere (the Rust crates, the fuzz crate, the Android app). It is read from `[workspace.package]` in `Cargo.toml`; the Android `versionCode` is derived from it (`major * 1,000,000 + minor * 10,000 + patch * 100`), so it rises with every release by itself. CI checks both (`apps/android/scripts/version.py`). The wire protocol stays `srsendd/1`.
- The end-to-end tests wait up to 240 s per step instead of 120 s: the 10,500-file folder test is slow on Windows (noted in `docs/testing.md`).
- Speed in the browser: the receiving side of the program and both sides of the page now ask for ChaCha20-Poly1305 first (a browser has no AES hardware, and AES in software was about 40% of the time of a receiving page). The key exchange is still X25519MLKEM768 first, and AES-128 stays in the list because QUIC protects its first packets with it. The page gets the same 8 MB stream window as the program (it had the 1.25 MB default), and a sender asks the receiver to answer every 8th packet instead of every second, which saves messages to the relay.
- The page keeps what the two ends agreed in `data-negotiated` on the body, and tests check it.
- Web app: private-storage folders that closed tabs left behind are deleted when the app starts; the folders of tabs still open are kept (Web Locks).

### Fixed

- A receiver that accepts second no longer waits for ever: it kept no reader on the control stream after the offer, so the sender's refusal (busy, or released) was lost, and it dialled a sender that had already finished. It now ends at once with the refusal. This also applies to the Android app and the web receiver.
- A sender no longer waits 5 minutes for a receiver that has already verified and stored everything. The receiver now closes with its own code ("verified and stored", 3) after `Complete`; a sender that lost `Complete` but got that close counts the transfer as finished, only if all data was sent. A close with that code before the data was sent is an error. A receiver that is only stopped still gets the wait. Older builds keep working.
- The release workflow compares the signing certificate with `SRSENDD_CERT_SHA256` ignoring colons, spaces and capitals, so the fingerprint can be saved the way `keytool` prints it. `docs/releasing.md` now says a PKCS12 keystore has one password, and `docs/devices.md` says a browser can send and that the web receiver can make a zip.
- Two files whose names differ only in case, in one folder, shared a partial file on Windows and macOS, so one of them arrived empty. Found by the new test on Windows.
