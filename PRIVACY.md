# Privacy

Last updated: 30 December 2026

PT Sentrix Teknologi Digital ("we") is the controller for srsendd, its relays and
<https://srsendd.com>. Contact: <hello@sentrixgroup.id>.

## In short

- No account, no ads, no analytics, no crash reports. The only update checks
  are the one in the GitHub build of the Android app, and only if you say yes
  (see The Android app), and the one of the command line tool, which runs only
  when you start it.
- Files and messages go to the person you send them to, encrypted end to end. We
  do not store them.
- Relays help two devices connect. They see IP addresses and connection details,
  not what is inside your files.

## The command line tool

The receiver gets the names, sizes and modification times of what you offer, and
the content once they accept. Both sides can learn each other's IP addresses.
From 0.1.1 each side also sees the name the other device gives itself. By
default that is the kind of device, such as the maker and model of a phone,
"Chrome on Windows" or "Linux computer", never your own name or the name you
gave the device. You can set another name; 0.1.0 sends none.

A ticket holds a random ID made for that run, the relay addresses and your IP
addresses, including your public and local network addresses. Anyone who has the
ticket can receive what it offers. Share it like a password.

srsendd does not announce itself on the local network (mDNS), and does not look
for senders there, unless you start the command line with `--mdns`. This is so
from version 0.1.1. Version 0.1.0 announces itself on the local network while
sending, and looks for the sender there while receiving; `--no-mdns` turns that
off on the command line. One exception, from version 0.2.0: while the
Receive screen of the full screen is open, it shows its device name and local
addresses to the same network, so that a phone there can pick it. A second
exception, from version 0.3.0: when a transfer that was accepted loses its
connection, the sender says its local addresses to the same network until the
receiver is back or the transfer ends, at most 5 minutes, and the receiver
listens there. It says them under a name that only the two devices can work
out, with no device name. That name stays the same for as long as the
transfer lasts, so somebody who is on both networks can tell that it is the
same transfer. There is no switch for this.
It may ask
your router to open a port (UPnP, NAT-PMP, PCP); `--no-port-mapping` turns that
off. `--relay off` changes neither.

From version 0.3.0: when a trusted device sent something that the full screen
accepted automatically, the history on your computer says so for that transfer,
with the name you stored for the device. The history is a file in the settings
folder of srsendd. You can turn it off in Settings.

`srsendd check-update`, and the "Updates" row in the Settings of the full
screen when you press Enter there, ask github.com which release is the newest.
GitHub sees your IP address and the name "srsendd" in the request. Nothing else
is sent, nothing is downloaded or installed, and srsendd never asks by itself.

srsendd uses your system's DNS servers. If they all fail, it can ask the public
DNS services of Cloudflare, Google or Quad9.

While receiving, srsendd records its progress on your device, including file
paths, so that an interrupted transfer can continue. The record is removed when
the transfer completes. After an interruption it stays, with the partial files.

## The Android app

The app uses the same engine as the command line tool, so the sections above and
below apply to it too.

The build published on GitHub can look for a newer version of itself. It asks
once, and it does nothing until you say yes. You can turn it off in Settings at
any time. When it is on, once a day and only on an unmetered network (Wi-Fi), the
app asks GitHub for the latest release of srsendd (api.github.com). GitHub sees
your IP address and an app name in the request, as for any download; the app
sends no device id, no account and no list of your files.

Versions 0.1.0 and 0.1.1 also downloaded the newer APK from GitHub, checked it
against the published SHA-256 hash, its signing key and its version number, and
installed it when no transfer was running.

From version 0.1.1, "Check for updates" in Settings asks GitHub in the same
way, at once, also on mobile data and also when updates are off.

The app only tells you. The daily check and "Check for updates" ask GitHub in
the same way and download nothing. When there is a newer version the app shows a
notification, a line on its first page and an Update button in Settings. Update
opens the APK of that version in your browser, and you install it there. The app
installs nothing and has no permission to install apps.

Builds made for an app store have no update check.

Nearby, from version 0.2.0: while the Receive page is open, the phone shows
its device name and local addresses to the devices on the same Wi-Fi or hotspot,
and the page where you choose a receiver listens for such phones. This stops
when you leave the page or the app. From version 0.3.0, when a transfer that
was accepted loses its connection, the sending phone also says its local
addresses there, under a name that only the two phones can work out, until the
other phone is back or the transfer ends, at most 5 minutes. That name stays
the same for as long as the transfer lasts, so somebody who is on both
networks can tell that it is the same transfer. Nothing of it goes to a
server.

From version 0.3.0: when a trusted device sent something that the app accepted
automatically, History on your phone says so for that transfer, with the name
you stored for the device. History stays on the phone and is in no backup. You
can clear it or turn it off in Settings.

"Add an app", in the build published on GitHub, reads the list of apps that have
an icon on your home screen, so that you can pick one to send. The list stays on
the phone. Builds made for an app store do not have it.

A received app (a file ending in `.apk` or `.apks`) is never installed by
srsendd. "Open" shows the folder Download/srsendd, and you install it from there.

## Relays

By default srsendd uses our relays in Jakarta (server from VPSHosting.ID) and
Singapore (DigitalOcean). A relay carries the data when the two devices cannot
reach each other directly, and helps them find a direct path.

A relay sees your IP address and port, your ID for that run, which ID you
exchange data with, when, and how many bytes. It cannot read the data.

VPSHosting.ID and DigitalOcean can see network traffic to our servers, under
their own privacy policies.

What we keep:

- The relay software records warnings and errors, without IP addresses or IDs.
- Server firewall logs can hold IP addresses of blocked connections and of
  addresses that exceed our limits.
- Byte totals for the whole server, not per person.
- To prevent abuse, the relay keeps addresses and their amount of data in
  memory for up to one day.
- The system journal is kept for 30 days, and text log files for about five
  weeks.

## Other relays

If neither of our relays answers, only direct connections work. With
`--relay n0` you allow srsendd to then use the public relays of Number Zero (n0),
the makers of iroh, the library srsendd is built on. They are in the United
States, Europe and Asia. We do not control them and found no privacy policy for
them.

`--relay <URL>` uses only the relay you name. `--relay off` uses none. A ticket
you receive can name any relay, and srsendd will connect to it.

## This website

The site is static and hosted on GitHub Pages. It sets no cookies, has no
analytics and loads nothing from other sites. If you pick a light or dark theme,
or a language with the language link, your browser remembers it (local storage). GitHub logs visitors' IP addresses
for security; it does not say for how long.

## The web app

The web app (the pages /app/ and /r/) runs in your browser. A transfer in the
browser always goes through a relay, so the relay sees what it sees for the
command line tool: both endpoint ids, IP addresses, times and the amount of
data, and it carries data it cannot read. A link carries the ticket after the #
sign, which a browser never sends to a server, and the page removes it from the
address bar at once. The page sends nothing else anywhere, sets no cookies and
uses local storage only to remember the language you picked with the language
link (the page /app/, not /r/). Files you accept go to the place you choose. In a
browser that cannot write to your disk they are held in the browser's private
storage until you press Delete or close the tab; if the tab is closed in the
middle, what was already written can stay in the site's data until you clear it.
When you send from the page, the files you choose stay on your device and are
read piece by piece as the other side takes them; nothing is uploaded to us. The
link the page shows is made on your device and is the only way to reach that
transfer, so share it only with the person you mean to.

## Email

If you write to hello@sentrixgroup.id, we get your address and what you wrote.
From 0.1.1, "Send feedback" in the Android app opens your own mail app with a
mail to that address. The text starts with the app version, the Android version
and the phone model, which you see and can delete before you send it. srsendd
does not send the mail, you do.
Cloudflare Email Routing forwards the mail to a Gmail account. We keep it as
long as needed to answer and follow up, and delete it when it is no longer
needed or when you ask.

## Legal basis

We run the relays and keep security logs on the basis of our legitimate
interest.

## Outside Indonesia

DigitalOcean (Singapore), Cloudflare, GitHub, Google and, when the fallback is used, Number
Zero may process data outside Indonesia.

## Your rights

Under Indonesia's Personal Data Protection Law (Law 27 of 2022), you can ask to
access and get a copy of your data, correct it, delete it, stop or limit its
processing, withdraw your consent, and move it to another party. Some rights
have exceptions set by law.

Send your request to the address above. We reply by email within the time limits
set by law: 3 × 24 hours for access, correction, stopping and limiting.

Our logs are not linked to names or accounts, so we may not be able to tell
which entries are yours.

## Changes

We will update this page and its date when something changes.
