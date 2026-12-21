# Privacy

Draft, 22 December 2026. Not in force until the TODOs are resolved.

PT Sentrix Teknologi Digital ("we") is the controller for srsendd, its relays and
<https://srsendd.sentrixgroup.id>. Contact: <hello@sentrixgroup.id>.

## In short

- No account, no ads, no analytics, no crash reports, no update checks.
- Files and messages go to the person you send them to, encrypted end to end. We
  do not store them.
- Relays help two devices connect. They see IP addresses and connection details,
  not what is inside your files.

## The command line tool

**What the other side gets.** The receiver gets the names, sizes and
modification times of what you offer, and the content once they accept. Both
sides can learn each other's IP addresses.

**Tickets.** A ticket holds a random ID made for that run, the relay addresses
and your IP addresses, including your public and local network addresses. Anyone
who has the ticket can receive what it offers. Share it like a password.

**Your local network.** While sending, srsendd announces itself on the local
network (mDNS). It may also ask your router to open a port (UPnP, NAT-PMP, PCP).
`--relay off` does not turn these off.

**DNS.** srsendd uses your system's DNS servers. If they all fail, it can ask the
public DNS services of Cloudflare, Google or Quad9.

**On your device.** While receiving, srsendd records its progress, including file
paths, so that an interrupted transfer can continue. The record is removed when
the transfer completes. After an interruption it stays, with the partial files.

## Relays

By default srsendd uses our relays in Jakarta (server from VPSHosting.ID) and
Singapore (DigitalOcean). A relay carries the data when the two devices cannot
reach each other directly, and helps them find a direct path.

**What a relay sees:** your IP address and port, your ID for that run, which ID
you exchange data with, when, and how many bytes. It cannot read the data.

**What we keep:**

- The relay software records warnings and errors, without IP addresses or IDs.
- Server firewall logs can hold IP addresses of blocked connections and of
  addresses that exceed our limits.
- Byte totals for the whole server, not per person.
- Text log files are deleted after about five weeks. The system journal has no time
  limit yet. TODO: set one, then state it here.

Our hosting providers see the network traffic of their servers. TODO: check what
VPSHosting.ID and DigitalOcean record and for how long.

**Other relays.** If neither of our relays answers within 5 seconds, srsendd uses
the public relays of Number Zero (n0), the makers of iroh, the library srsendd is
built on. They are in the United States, Europe and Asia. We do not control them
and found no privacy policy for them. TODO: decide whether to keep this fallback.

`--relay <URL>` uses only the relay you name. `--relay off` uses none. A ticket
you receive can name any relay, and srsendd will connect to it.

## Website

The site is static and hosted on GitHub Pages. It sets no cookies, has no
analytics and loads nothing from other sites. If you pick a light or dark theme,
your browser remembers it (local storage). GitHub logs visitors' IP addresses for
security; it does not say for how long.

## Email

If you write to us, we get your address and what you wrote. TODO: mail provider
and how long mail is kept.

## Your rights

You can ask what we hold about you, and ask us to correct or delete it, at
<hello@sentrixgroup.id>. Our logs are not linked to names or accounts, so we may
not be able to tell which entries are yours.

TODO (legal review): legal basis, rights and response times under Indonesia's
Law 27 of 2022 on Personal Data Protection, transfers outside Indonesia, and
users under 18.

## Changes

We will update this page and its date when something changes.
