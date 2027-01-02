# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Android: trusted devices. After you compare a code under Nearby, both phones offer "Trust this device". When both chose it, the next transfer between them under Nearby has no code. The receiver still taps Receive, unless "Accept automatically" is on for that device. Then what it sends is saved without a tap when the offer comes within half a minute, the app is in front and the phone is not on mobile data; otherwise the question shows as usual. The progress and Done pages, the notification and History say "accepted automatically" and the name you stored for the device. While a trusted device is about to send, the Receive page says whom it waits for. "Trusted devices" in Settings has the list, the switch and a way to remove a device. QR codes and links work as before.
- Android: send to several devices nearby. After you picked one under Nearby, "Add a receiver" opens the list again, while the first transfer goes on. Each receiver, at most 8, has a row with its name, its percentage and a way to stop it, and one that stops or fails does not disturb the others. The receivers need nothing new. QR codes and links stay for one receiver.
- Full screen: send through Nearby. With the link on the screen, `n` lists the devices on the same network that have their Receive screen open: another computer or a phone. Pick one, compare the code, and the transfer starts without the link. The QR code and the link are still there.
- Full screen: trusted devices, as in the Android app. After you compared a code, both sides offer "Trust this device", and the next transfer between them under Nearby has no code. "Trusted devices" in Settings has the list, "Accept automatically" for each device, off at first, and a way to remove one. With it on, what that device sends is saved without a question when the offer comes within half a minute, and the screens and the history say "accepted automatically" and the name you stored. `send`, `recv` and `--json` work as before.
- Full screen: send to several devices nearby. After one device got the transfer under Nearby, `a` adds another while the first goes on, up to 8. Each has a row with its name, how far it is and how it ended, and `s` stops one of them. The QR code and the link are for one receiver, as before.
- Android: "No shared Wi-Fi?" under Nearby and on the Receive page. It shows in three steps how two phones connect through the hotspot of one of them, without internet, and opens the hotspot and Wi-Fi settings.

### Security

- Nearby: a device shows at most two codes that nobody confirmed, and then no new one for about a minute and a half. A device that asks and goes away before a code is shown counts too. Before, it showed a new code every few seconds to whoever asked, which gave somebody on the same network who sat between two devices more than one try at the code. The Receive page says when this happens. Trusted devices, the QR code and the link are not held up by it. Compare the code as before, and if a code changes while you compare, say "Different".
- Nearby: a sender no longer asks a device a second time by itself after that device left in the middle. It does so only when the device could not be reached.
- Full screen: on "Trusted devices", a click on a device only marks it, and the next click on it turns "Accept automatically" on or off. Before, one click on the device that was marked when the screen opened turned it on.
- A receiver no longer keeps more in memory than an offer sends while it checks the names in it, before you are asked.

### Changed

- Android: received files go straight into Download/srsendd again, so a gallery shows photos and videos in one album, "srsendd". Version 0.2.1 made a folder, and so an album, for each day. The switch "A folder for each day" is gone. Files that are already in such a folder stay there and open from History.

### Fixed

- While the device has no network at all, a receive does not use up its attempts: it looks again every few seconds and waits as long as the sender does, 5 minutes. Before, it gave up after 8 attempts. This is so in the Android app, the full screen and the command line. The Android app also dials again the moment Android reports a network.
- Android: when the phone falls from Wi-Fi to mobile data during a transfer, the question whether to go on shows. Before, the transfer stopped to ask, but the question stayed hidden behind the page of the transfer.
- Android: a link that was shown, or handed to a device under Nearby that did not answer, is not given to the next device you pick. That one gets a new link.
- Android: the details of one received file in History have an "Open file" button. Before, only a tap on its name in the list opened it, and nothing said so.
- A transfer that is running goes on when both devices move to another network without internet, such as the hotspot of one of them. The sender says where it is now on that network, under a name only the two devices know and with a check only they can make, and the receiver finds it. Before, the transfer could only meet again over the internet, and hung without it. When the addresses of a device change while data moves and nothing arrives for 8 seconds, it no longer waits half a minute to call the connection lost. This works in the Android app, the full screen and the command line, when both sides have this version.
- A sender whose receiver went away ends the transfer after its wait of 5 minutes, whoever else is connected to it by then, and a device that connects has 15 seconds to say who it is, and makes room for the next one when all eight places are taken and it has not. Before, a device that connected and said nothing could keep the sender waiting, and after the wait the transfer could go to another device.
- Android: after you said yes to mobile data, a receive is not asked about it again. Before, the question could come back while the transfer was still stopping, or after you continued it by hand without mobile data, and the yes was lost.
- Android: when the phone loses every network during a transfer, the page says so at once. Before, it showed the old speed, then "Waiting for the other device", and named the network only after half a minute.
- Android: a transfer under Nearby also works when you switch on a hotspot or change Wi-Fi while the list of devices is open. Before, the device could get a link with only the old address, and without internet the transfer could fail.
- Android: a receive that is continued asks only for the room it still needs. Before, it asked for the room of the whole offer again and could decline, for lack of room, a transfer whose bytes were mostly on the phone already.
- Android: a file whose name has a character that other systems do not allow, such as `Report: Q3?.pdf`, can be sent. It is sent under a name with `_` in place of such a character; the file on the phone keeps its name. Before, one such name failed the whole send.
- Android: a finished receive puts only its own files into Download/srsendd, not what an earlier transfer that was stopped had left behind.
- Android: the files that a receive had finished before it was stopped or lost go into Download/srsendd when you leave it. Files that were only partly received stay in the app for a later try.
- Android: a second tap on the offer while the transfer gets ready changes nothing. Before, a tap on Decline after Receive marked a running transfer as declined, and it could not be continued.
- Android: a file that another app hands over as a stream is copied before it is sent, also when that app says its size. Before, the transfer failed after the receiver had accepted.
- Android: opening the app from the list of recent apps does not send an old share again.
- Android: a share that arrives while another pick is still read no longer loses files.
- Android: empty folders of a received folder are in Download/srsendd too, on Android 11 and later.
- Android: a text that is too long to send says so. Before, the send failed without a reason.
- Android: an offer from a trusted device that was declined for lack of room is no longer recorded as "accepted automatically".
- Android: turning the phone while a code under Nearby is compared keeps the code.
- Android: the names of the notification channels and the notification about a new version follow the language chosen in the app.
- Full screen: a ticket from a newer or an older srsendd says so, and what to update. Before, the screen said that the link was not complete.
- Full screen: a folder typed under "Save files to" as `~/name`, or without its start, is stored as the whole path. Before, `~/name` made a folder called `~` in the folder srsendd was started in, and the screen showed it as if it were the home folder.
- Full screen: when something other than the screen fails inside the program, the screen stays. Before, the terminal was put back while the screen still ran, and every key needed Enter.
- Full screen: after you declined an offer, the screen you open next stays open. Before, you could be sent back to the home screen a moment later.
- Full screen: a transfer that you stop by quitting is in History.
- Full screen: when two srsendd end a transfer at the same moment, both are in History.
- Full screen: copying goes on to the next clipboard program when one is installed but cannot copy, such as `wl-copy` without Wayland. Before, the screen said "Copied" and nothing was copied.
- Full screen: a file whose name is not valid text keeps its real path in the folder list.
- Linux and macOS: `kill`, or closing the terminal, stops a transfer as Ctrl+C does, and the full screen puts the terminal back first. Before, the program ended at once.
- `--json`: a warning does not end the program when nothing reads its error output any more, as after `2>&1 | head -1`.
- install.sh: with the wget of BusyBox and no curl (Alpine), it says to install curl. Before, it printed the help of wget and "cannot download".
- Two folders whose names differ only in capital letters, each with a file of the same name, both arrive whole on a disk that ignores capital letters (Windows, macOS, Android). Before, one file could get the content of the other and the transfer failed.
- A large file that is continued from a slow disk (an SD card, a USB stick, a network folder) goes on. Before, the receiver could take the time the sender needs to read the part that is already there for a lost connection, every time, and give up.
- A file from a sender that gives no date for it (some Android apps) is received again when another sender offers a file with the same name and size into the same folder after a transfer that was not finished. Before, the receiver could call it received and keep the older file.
- When a folder that is sent has the name of a file you already have, the receiver says so at once and nothing of the transfer is written. Before, it failed in the middle, after other files had arrived.
- A file that could not get its final name leaves no empty file with that name. Before, an empty file could stay, and the real one came later as ` (1)`.
- A file that is refused because it is not what the sender said leaves no partial file (`.srsendd.part`) behind. Before, that file stayed in the folder and nothing could continue it.
- A second file with the same name also gets its ` (1)` when the part of the name after the last dot is very long. Before, that transfer failed with "file name too long".
- A receive goes on when the connection is lost just after it came up, before the offer is shown, for example because the sending phone changes from mobile data to Wi-Fi at that moment. The receiver tries again for about 90 seconds. Before, it ended with "connection lost".
- A receiver sees that the sender cancelled or failed also when the end of the data arrives a moment before the reason. Before, it could try to reach that sender again.

## [0.2.1] - 2026-12-31

### Added

- Android: received files go into a folder for the day, such as Download/srsendd/2026-12-30, and "Open folder" opens it, also from History. "A folder for each day" in Settings turns it off. Files that are already there are not moved.
- Windows: `srsendd.exe` has the srsendd logo as its icon, purple in the nightly build. Not when built with `cargo install`.
- The nightly build of the command line has its own install command and installs as `srsendd-nightly`, beside `srsendd`, on Linux and Windows. See docs/install.md.

### Changed

- A received file has the date it was received, on every system, so it stands with the newest files. Before, it kept the date it had on the sender. The content is not touched: a date stored inside the file stays.
- The Indonesian text of the Android app, the web app and the website reads more naturally and uses the same words for the same thing.
- Full screen: the QR code on the Send screen also shows in smaller windows, such as the first size of Windows Terminal and 80 by 24. It is drawn smaller, or below the link in a narrow window.

### Fixed

- Command line: `srsendd send ... &` goes on in the background on Linux and macOS. Before, it stopped before there was a link.
- Android: a receive that was stopped to ask about mobile data goes on after a quick answer, or when Wi-Fi is back at once. Before, it could stay stopped.
- Android: "Done" comes when the received files are in Download, not before. When some could not be put there, for example because the storage is full, the screen says how many and offers to try again. Before, nothing said so.
- Android: "Open file" gives a picture, a video or a sound to other apps with the address they expect. On a Xiaomi phone the gallery showed another picture.
- Android: two picked files with one name no longer make the send fail. The same file is in the list once, and another file with a taken name gets a new one, such as "photo (1).jpg".
- Web app: a file name or a text that no receiver takes is refused before there is a link. Before, the page kept saying that it tried again.
- The route shown during and after a transfer follows a move between the internet and the local network. Before, it could say "internet" to the end on one Wi-Fi network.
- Web app: a transfer stays with the device that accepted it when that device loses the connection. Before, another device with the link could take it. After 5 minutes any device may have it, as with the other apps.
- Android: a file that arrives while Android looks through the storage, as after a restart, can be opened from the app. Before, the file was in Download but the app could not open it.

## [0.2.0] - 2026-12-30

### Added

- Android: "See all versions" on the What's new page lists every release with its lines. It works without internet.
- Full screen: while the Receive screen is open, a phone on the same network can pick this computer under "Nearby". Both show a code to compare, then the transfer starts without a link.
- Full screen: "History" lists past transfers: which way, the name, the size, the day and how it ended. Never a ticket or the content of a text. At most 100, in a file only you can read; Settings turns it off and clears it.
- Full screen: the Send screen lists the folder. Arrows move, Enter or Right opens a folder, Backspace or Left goes up, Space chooses, and a path can still be typed. Clicks and the wheel work; "Mouse" in Settings turns them off.
- Command line: `srsendd check-update`, and an "Updates" row in the Settings of the full screen, ask GitHub whether a newer version is out. Only when you ask, and nothing is installed.
- Android, the build from GitHub: "Apps" on the Home page and "+ Add an app" on the check page send an installed app as its APK. An app made of several parts is sent as one `.apks` file.
- Android: for a received app (`.apk` or `.apks`), "Open" shows the folder Download/srsendd, and you install it from there.
- Android: Nearby. A phone with the Receive page open shows itself to senders on the same Wi-Fi or hotspot. The sender picks it from a list, both compare a four digit code, and the transfer starts without a QR code or a link.
- Command line: `srsendd completions <shell>` prints completions for bash, zsh, fish, elvish and powershell, and the Linux and macOS archives carry man pages.
- Command line: with `--json` the sender's `offer` also has `link`, the address that opens the ticket on a phone or in a browser.
- Website: four guide pages in English and Indonesian, linked from the footer.
- Website: the home page describes the app for search engines.
- Website: the picture shown when a link is shared names srsendd.com.
- The command line tool is on crates.io: `cargo install srsendd --locked`.
- Website: `/llms.txt`, an Atom feed of the releases at `/feed.xml`, and the list of pages is sent to IndexNow after each deployment.
- Web app: speed and time left are shown, and the screen stays on while it receives.
- Android: a page "What's new" opens once after an update to a new release, and any time from Settings. `check-update` and the "Updates" row give the address of the release notes, and a release starts with what is new.

### Changed

- Android: when the photo picker gave back as many items as Android lets you pick at once, the check screen says so and that + adds more.
- Android, History: the entries stand under their day, with the first name, how many more files there are, the time and how it ended. A tap opens a page with the details and the files; a received file opens from there. The X asks before it deletes.
- Android: after several files were received, the Done screen lists them, and a tap opens one.
- Android: the question about updates is shorter: "Tell you about new versions?".
- Full screen: the Nearby code is shown in large digits, with the question whether the other device shows the same.
- Website and README: the relay is named without its cities, and the address in the shared picture sits higher.
- The relay example answers 410 to a name that is not its own.
- Android: the APK is much smaller. It carries only the code for 64-bit ARM phones (arm64), and the code and resources nothing uses are left out.
- Android: Receive starts with a choice, "Scan QR code" or "Paste a link". The camera is on only while scanning.
- Android: the Scan page reads a code from a picture in the gallery, zooms with two fingers and says when a code is not from srsendd. The Paste page has a "Paste" button.
- Android, the build from GitHub: the app installs nothing any more and no longer has the permission to install apps. The daily check and "Check for updates" only look; a newer version is shown with a notification, a line on Home and an "Update" button in Settings, which opens the APK of that version in the browser. The switch is now "Tell me about updates".
- Android, the build from GitHub: the list of apps shows at once. Icons come in as the rows appear, and opening the page again does not read everything anew.
- On Linux, macOS and Android, only the owner can read the token a receiver keeps for a transfer.
- Receiving many small files is faster.

### Fixed

- Full screen: when "Stop this transfer?" is open and the offer arrives, Y stops the transfer. Before, the question went away and Y accepted the files. Ctrl+C on the offer now shows that question too.
- Web app: when the sender stops or fails while a browser receives, the page says so. Before, it tried to connect again until you pressed Stop.
- Android: a transfer no longer gets slow when a phone locks its screen. While data moves the app keeps the phone awake, and the Wi-Fi too below Android 14, and the transfer page keeps the screen on. When the connection is lost, the phone stays awake while the app tries to connect again, and the screen may go off. All of it ends with the transfer. New permission: WAKE_LOCK.
- Command line: with `--json` a receiver that lost the connection says `reconnecting` for each new attempt. Before, it said nothing.
- Nearby keeps working when the Wi-Fi changes or a hotspot is switched on while its page is open. Before, the device was listed and a tap on it failed, or it was not found, until the app was started again. A tap that fails is tried once more.
- Android, History: the number after a name is the number of files. Before, 16 files could show as "+3 more".
- Android: "Open folder" opens Download/srsendd. Before, it opened the list of downloads.
- Android: "Let another device receive" is not shown when the device was picked under Nearby.
- Full screen: a text you receive can be read whole. It has a screen of its own with its line breaks, Up and Down scroll, `c` copies it and `s` saves it as a .txt in the receive folder. History opens it again until srsendd is closed.
- Full screen: after a send is done, the Send screen starts with nothing chosen. Before, the old files were still ticked.
- Android: the blinking cursor stands right after the last word of a title, and the QR code has sharp edges.
- Nearby finds the other device also when a VPN or Cloudflare WARP is on, and when the Wi-Fi changes while the page is open. Before, only the network of the default route was asked.
- A device that only looked at the offer and said no does not end a transfer that another device is receiving.
- Windows: a received file keeps the date of the original. Before, it got the date of the day it arrived.
- macOS: receiving many small files no longer stops with "Too many open files".
- The web app: a transfer of more than about 1500 files goes on after the connection was lost. Before, it ended for good.
- A second file with a very long name gets a name that fits. Before, the transfer stopped with "cannot write".
- A received text that was written on Windows is shown without "\u{d}" at the end of each line.
- Android: what the engine has to say during a transfer is in the app's own words and language. Without internet the log says "No internet: direct connection only". Before, it showed an English line of the command line.
- Android: with the phone in light mode, the clock and the icons of the status bar are light on the dark app. Before, they were black on black.
- Android: an update that an older version of the app downloaded is deleted. Before, the files stayed in the cache.
- Web app: when the connection is lost while it receives, the page connects again and goes on from what it has.
- "Let another device receive" now also works when a browser is receiving.
- Receiving: a sender that says nothing after a reconnect, or sends no data after the offer was accepted, is given up after 30 seconds and the transfer connects again. Before, the receiver waited without a limit.
- Android: after ten seconds without data the app says that it waits for the other device, not a speed and a time left.
- Android and the full screen: the line about the same Wi-Fi now says to use the app on both devices.
- Website: `favicon.ico` holds 32 and 48 pixels, as the pages say, and there is a 96 pixel icon.

## [0.1.1] - 2026-12-27

### Added

- Android: when the phone falls from Wi-Fi to mobile data during a transfer, the app stops and asks before it goes on. What already arrived is kept (#109).
- Both sides see a name for the other device, such as "From Google Pixel 8". It can be changed in Settings, in the full screen and with `--name` (#110).
- Android, check screen: a tap on a photo or a video opens a large preview inside the app (#144).
- Android: a receiver is told when the sender is busy or gave the transfer to another device. A sender can free the transfer with "Let another device receive" (#130).
- Android and the full screen: while a transfer goes through a relay or over the internet, one line says that the same Wi-Fi or a hotspot is much faster (#112).
- A short README in Chinese, Japanese, Spanish, Portuguese and Indonesian in `docs/readme` (#166).
- macOS: `install.sh` installs the command line tool on a Mac, Apple silicon and Intel. Built and tested on GitHub's Macs, not on a Mac of ours.
- Android: "Camera" on the Send screen takes a photo or a video for the transfer. Nothing goes to the gallery.
- Android: a sound for an incoming offer and one for a finished transfer, with a switch "Sounds" in Settings, and a notification while the app is not on screen. The Incoming and Done screens are centred (#186).
- Nightly builds: every change to the programs on `develop` is built and put in the pre-release `nightly`. Its Android app is "srsendd Nightly", which installs beside the normal app.
- Website and README: one measured transfer, screens of the Android app, more questions, and links to the nightly builds and the changelog. The repository has a code of conduct and a pull request template.

### Changed

- Website: the message form is switched off until its server is live, and the home page shows the mail address. The texts about the web app's speed name no number, and the answer about how much can be sent is new.
- Relay files in `deploy/relay`: `LIMIT_BYTES=0` makes `budget.sh` count without stopping, it keeps a total since the count began, and `limit.nft` limits each address (optional).
- Website: a new home page that starts with the device you use. Every page has the same language menu and footer.
- Web app: a new screen with one large button to choose files, a mode for text, and a small language menu.
- Android, Settings: "Report a problem" is "Send feedback", by email from your own mail app or on GitHub (#164).
- Web app page: the heading says what the page does, and the limits (5 GiB, 1,000 files) stand under the choose buttons. A file dropped anywhere on the page is taken (#168).
- Android, updates: when an update does not work, Settings says why. After a connection error the app tries again up to three times.
- Android, the check screen before sending: photos and videos show a small picture, and a tap on a file opens it.
- Android, Settings: the rows stand in groups, "Check for updates" shows its result, and "About srsendd" is a screen of its own (#156).
- Android: small layout fixes in the licence texts, the licence list, the scan screen and About.
- Website: the button in the header is "Download", and the texts say that the web app always needs internet and is slower.
- Open source licences, website and Android app: the packages are a list with a search, and a package opens its licence text.
- The privacy text says from which version a thing holds.
- The sender no longer announces itself on the local network by default, and the receiver no longer looks for it there. `--mdns` turns it on; `--no-mdns` is still accepted and does nothing.
- The three packages (`srsendd`, `srsendd-core`, `srsendd-proto`) carry the licence files and a readme.
- Exit code 5 (`REFUSED`) is in the exit code tables, and `SECURITY.md` says the latest release gets fixes.
- Android, home: the parcel moves slowly from one phone to the other. It stays still when animations are off in the system settings.
- The Android app and the full screen name the route of a transfer with the same words: "direct · same network", "direct · internet" or "relay".

### Fixed

- Android, sending: when the receiver goes away in the middle of a transfer, the screen says that it waits for it to come back.
- Android: a `https://srsendd.com/r/` link opens the app on Android 12 and newer. Where Android still opens the browser, the receive page offers to open the app.
- Android: Cancel and the arrow on the "Contacting the sender" screen go back at once. The texts no longer promise that the app keeps running in the background, and a hint says to turn a VPN off when it blocks a transfer inside one network.
- A complete transfer no longer waits up to half a minute at its end when the other side does not answer the goodbye.
- The program could end by itself in the middle of a transfer, most often when the path between the devices changed. The cause is in the network library, and the request that triggers it is no longer made.
- Full screen, the screen with the link: Esc and Ctrl+C stop at once when no device is connected, and ask first when one is (#134).
- A transfer that started through the relay moves to a direct path when one opens. Until now it stayed on the relay to the end (#108).
- Android, updates: a download you started goes on when you leave the app, and one that was cut short continues where it was. The whole file is still checked against its hash before anything is installed (#143).
- Android, updates: a full storage is no longer shown as "No connection".
- Android, sending: until the other device accepts, the screen says "Waiting for the other device to accept" and shows no percent (#116).
- Android, the Done screen after several files: the button is "Open folder" and opens Download/srsendd (#117).
- Full screen, the Send screen: a path that does not exist shows no "Press Enter", and a folder shows its files and their size.
- Android, scanning: on a wide screen the camera picture stays inside its box.
- Tests: the `--mdns` tests run as root on macOS, and the Android test that receives from the command line waits until the buttons stand still before it taps (#141).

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
