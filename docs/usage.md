# Use srsendd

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

`srsendd` alone opens the full screen. Its Send screen lists the folder you
are in: the arrows move, Enter or Right opens a folder, Backspace or Left goes
up, Space chooses files and folders, Enter sends them. You can still type or
drop a path. Clicks and the mouse wheel work; while they do, most terminals
select text only with Shift held. "Mouse" in Settings turns them off.

While the Receive screen is open, a phone or another computer on the same Wi-Fi
or hotspot finds this computer under "Nearby". Both show a four digit code, here
in large digits; when the sender says it is the same, the transfer starts
without a link. Windows may ask once whether
srsendd may use the network: allow it for private networks, or paste the link
as before.

To send that way, choose the files or type the text as usual, and press `n` when
the link is on the screen. It lists the devices that have their Receive screen
open, and looks for them only while the list is open. Enter picks one, `y` says
that the code is the same and sends, `n` that it is different. Esc goes back to
the QR code and the link.

To send the same to more devices, press `a` ("Add a receiver") once the transfer
to the first one runs or is done, and pick the next. At most 8 can get it. Each
device has its own row and its own transfer: when one declines, fails or goes
away, the others go on. Up and Down mark a row and `s` stops that one; Esc stops
all, after a question. One that failed can be picked again. All share the speed
of the network, so four devices take about four times as long. A QR code or a
link is still for one receiver.

Two devices can skip the code: phones with the Android app, and computers with
the full screen. After the codes were compared, both offer "Trust this device"
with the transfer (`t` here); choose it on both. The receiver still accepts each
transfer, unless "Accept automatically" is on for that device, and its Receive
screen must be open. "Trusted devices" in Settings has the list, at most 32:
Enter turns "Accept automatically" on or off, `r` removes a device. Removing it
on one of the two is enough. If a trusted device asks for a code again, compare
it carefully. The list is in the file `trusted` in the settings folder and only
you can read it. Do not copy it: whoever has it passes for your devices. `send`
and `recv` do not use it.

On Android one send can go to several devices nearby. Pick the first one under
"Nearby", then "Add a receiver" opens the list again while the first transfer
goes on. Each of them, at most 8, compares its own code and has its own row, and
can be stopped alone. One that declined or failed can be picked again. They share
the speed of the Wi-Fi: 4 receivers take about 4 times as long as one. A QR code
or a link is for one receiver.

A text you receive gets a screen of its own: Up and Down scroll, `c` copies all
of it, `s` saves it as `srsendd-text.txt` in the receive folder, with a number
when that name is taken. Enter on its row in History opens it again until you
close srsendd.

"History" on its first screen lists the last 100 transfers made in the full
screen: which way, the first name, the size, the day (UTC) and how it ended. It
never holds a ticket or the content of a text. The file is in the settings
folder and only you can read it. Settings turns it off and clears it. `send`
and `recv` write nothing there.

`srsendd check-update` asks GitHub once whether a newer version is out, and
prints the command that installs it. It installs nothing. srsendd never checks
by itself: only this command and the "Updates" row in the Settings of the full
screen do, when you press Enter there.

`srsendd completions <shell>` prints the completions for bash, zsh, fish,
elvish or powershell. Save them where your shell looks for them:

```sh
srsendd completions bash > ~/.local/share/bash-completion/completions/srsendd
srsendd completions zsh > ~/.zfunc/_srsendd    # with fpath+=~/.zfunc before compinit
srsendd completions fish > ~/.config/fish/completions/srsendd.fish
srsendd completions powershell >> $PROFILE
```

The Linux and macOS archives carry man pages (`srsendd.1` and one for each
command). Copy them to a folder `man` reads, `~/.local/share/man/man1` for
example, then `man srsendd`.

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

- The macOS programs are built and tested on GitHub's Macs, not on a Mac of ours.
- A transfer can rarely stall when the connection moves from a direct path to the relay in the middle of a transfer (we saw it once in about 250 test transfers on an emulator). The percentage stops and nothing moves. If nothing has moved for a minute, press Ctrl+C on the receiver (or close the transfer in the app) and run the same `srsendd recv <ticket>` again, or open the same link again: it continues from where it stopped. The cause is not found yet. Since 0.2.0, two waits of the receiver that had no limit (for the offer after a reconnect, and for the first data after accepting) end after 30 seconds of silence and the transfer connects again; we do not know whether one of them was the cause.
- A browser cannot connect directly; it always uses a relay. When the connection is lost while it receives, the page keeps what arrived, connects again by itself and goes on, also when the tab is seen again or the network comes back. A tab that is refreshed or closed during a transfer loses it, and the sender waits 5 minutes for a receiver to come back.
- No Windows, macOS or Linux app with a window, and no iPhone app yet. The web app works in Safari, tested in WebKit only, not on a real iPhone.

## Run your own relay

When two devices cannot reach each other directly, the data goes through a
relay. srsendd uses two of its own, `relay-jkt.sentrixgroup.id` (Jakarta) and
`relay.sentrixgroup.id` (Singapore), and takes the nearest one that answers. If
neither does, only direct connections work; `--relay n0` also allows
[n0](https://n0.computer)'s public relays. To run your own, follow
[deploy/relay/README.md](https://github.com/Sentrix-Group/srsendd/blob/main/deploy/relay/README.md).

## Measurement

One machine, loopback, 1 GB of random data, release build, with verification and
fsync on, five runs: 181 to 239 MB/s (median 209). This says nothing about a
real LAN or the internet.

On real devices: 994 MB (one folder, 4 files) from a Windows 11 laptop to an Android phone on the same Wi-Fi took 48 seconds, 20.8 MB/s on average, over a direct connection. One run, on 25 December 2026. Your network decides the number.
