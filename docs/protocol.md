# Protocol `srsendd/1`

The version is 1. A change that older builds cannot read raises the number.

## Connection

QUIC through iroh, ALPN `srsendd/1`. The receiver dials the sender named in the
ticket and checks that the endpoint id it reaches is that one. 0-RTT is not
used.

Streams:

- one bidirectional control stream, opened by the receiver
- one unidirectional data stream, opened by the sender after `Accept`, carrying
  all files in offer order

## Versions

The protocol version is 1. It appears in two places:

- the ALPN `srsendd/1`. A sender refuses a handshake for any ALPN it does not
  speak with the TLS alert `no_application_protocol`, after checking that the
  name starts with `srsendd/`; a receiver reports that as "update srsendd"
  instead of waiting. Packets that are not ours are still dropped without a reply.
- `Hello { version }`. A different number ends the session with a message that
  says which side is newer.

A change of either that older builds cannot read raises the number in both.

The ticket has its own version, because what it holds can change without the
protocol changing. See [Tickets](#tickets). Builds from before progress messages
(below) speak the same protocol and work with current ones.

## Tickets

A ticket is `srs<version>endpoint<body>`. The word `endpoint` stays in front of
every body, so that a build that only knows version 1 still sees the shape and
says "newer srsendd" instead of "not a ticket". A receiver stops before dialling
if it reads another number, or a ticket of the first builds with no number, and
says to update srsendd.

| Ticket version | Body | Read by |
|---|---|---|
| 1 | The network library's text form of the sender's address. 190 to 230 characters with both of our relays and two local addresses. | all builds |
| 2 | The compact form below. About 90 characters with both of our relays and two local addresses. | builds from the one that introduced it |

New builds write version 2 and read both. The program, the Android app and the
browser page use one encoder and decoder, `srsendd_proto::ticket`.

Version 2 body, lower case base32 (RFC 4648 alphabet, no padding, padding bits
zero; upper case is read too):

```text
flags    1 byte    bit 0: the relays are exactly DEFAULT_RELAYS. Other bits are zero.
id       32 bytes  the sender's public key, in full
addrs    1 byte    count, then each: family (4 or 6), the address bytes, port (u16, big endian)
relays   only when bit 0 is clear: 1 byte count, then each: 1 byte length, the URL (http or https)
```

Anything after the last field, a flag bit that is not defined, or a body that
spells out `DEFAULT_RELAYS` instead of setting the flag is not a ticket: there is
one text for one address.

`DEFAULT_RELAYS` is part of the format: `https://relay-jkt.sentrixgroup.id/` and
`https://relay.sentrixgroup.id/`. A ticket with the flag means these two for
anyone who reads it, now or later, so the list never changes within a ticket
version. The test `the_default_relays_are_part_of_the_format` fails if it
does. Moving a relay means a new ticket version; the program's own default relay
set is this list, so one edit cannot change one without the other.

The flag is used only when the sender's relays are exactly that set. A sender
with other relays names them in the body, one on n0's relays (`--relay n0`) names
that one, and one with none names none (a browser cannot use that ticket and
says so).

## Progress messages

A sender can only count what it handed to the network, and the stream window
(8 MB) lets that run ahead of the receiver. To show what has arrived, the
receiver tells the sender.

- Both `Hello`s carry the key `1` in `ext` when the side takes and sends
  `Progress`. A side sends `Progress` only if the other `Hello` had the key.
  Builds from before it never announce it, so they never get one, and they
  ignore the key in the other `Hello`.
- `Progress { bytes }` goes from the receiver about twice a second while data
  flows, and only when `bytes` changed. `bytes` counts the offer's bytes that
  arrived in this connection plus the ones a resume already held, the number the
  receiver's own percentage shows.
- The sender does not trust it. It keeps the largest value seen, never lets it
  pass what it handed to the network, takes at most 4 a second (2 seconds of
  burst) and drops the rest unread, and ignores the message when not agreed. It
  holds one byte back until `Complete`, as before.
- After a lost connection the next one starts from the receiver's resume state:
  the sender's number begins at the bytes the resume already holds.

## Device names

Each side may say what it calls itself, so that a person sees "From Google
Pixel 8" before they accept.

- The name is in `Hello`, `ext` key `3`, as UTF-8. Builds from before it send
  none and ignore the key.
- It is a claim and nothing more: anybody can send any name. It is never used
  to decide anything.
- At most 32 characters. Both the side that sends it and the side that reads
  it turn white space into single spaces, drop control, direction and zero
  width characters and cut what is longer. A value that is not UTF-8, or longer than
  512 bytes, is no name.
- The default is the kind of device and never something of the owner: the
  maker and model on Android, the browser and system in the web app, and
  "Windows computer", "Linux computer" or "Mac" for the program.

## One transfer, one receiver

A receiver has a new network identity every time it starts, so a sender cannot
tell one that comes back from another device by identity. Without more, whoever
dialled first and last would win, and a second device could take over a
transfer, or be shown what is offered, while the first one is still there.

- The receiver keeps a random 16 byte token for each sender and output folder,
  written to its data folder when the offer is accepted, before the sender is
  told, and removed when
  the transfer is finished, declined or refused. It sends the token in its
  `Hello`, `ext` key `2`.
- The sender gives the transfer to the first token that sends `Accept`. From
  then on that token holds it. Nothing is held before an `Accept`, so several
  devices can look at the offer.
- A `Hello` that arrives while the transfer is held, with another token or none,
  is answered with the sender's `Hello` and then `Cancel` with reason 3 (busy),
  before the `Offer`. The device learns nothing about what is offered. A second
  token that accepts after both saw the offer gets reason 3 too. That `Cancel`
  arrives on the control stream after the receiver's `Accept`, so a receiver keeps
  reading that stream (and does not close its side) until the transfer ends: it
  ends with busy, or released, at once, whether it waits for the data stream or is
  already reading data. A sign of life (see [Resume](#resume)) is taken and
  changes nothing. Anything else the sender writes there is a failure.
- The holder coming back with the same token, from a new identity, takes over:
  the older connection of that token is closed. This is how a receiver that was
  killed before its first checkpoint, or that lost its network, resumes.
- The web app makes its token when the page connects and keeps it in memory, with
  the chunks it has stored, for as long as the tab is open. After a lost
  connection it dials again with the same token and sends `Resume`. A refresh
  makes a new token and starts again.
- The holder is away when no connection of it is running. When it has been
  away for the sender's whole wait (5 minutes), the transfer ends: it is never
  given to another device by time alone, and connections of other devices do
  not make the wait longer. A device that connects has 15 seconds to send its
  `Hello`, and makes room before that when every place is taken and it is the
  one that was in longest without one. The transfer also ends for the holder
  at once when it finishes, declines, or fails verification.
- The sender can free it at any time (the command line: `f` and Enter; the
  app: a button). The running connection of the holder is closed and
  the holder's token is refused afterwards with `Cancel` reason 4 (released).
  Cancelling the whole send is always possible, held or not.
- A receiver without a token is an older build or an older page. It is served
  as before while nothing is held, and turned away like any other device while
  something is. Freeing the transfer also closes its running connection.
  Its first message after `Hello` is then a `Cancel`, which it reports as a
  failed offer.
- A sender that is older than this never sends reason 3 or 4 and ignores the
  token: it takes anyone, as before.

## Control frames

A `u32` little-endian length followed by at most 64 KiB of payload, encoded with
`reliakit-codec`. The length is checked before anything is allocated.

| Tag | Message | From | Meaning |
|---|---|---|---|
| 0 | `Hello { version }` | both | Opens the session. Version 1. `ext` key 1 announces progress messages, key 2 (receiver) holds the claim token, key 3 holds the name the device gives itself, key 4 (receiver) says that it takes a sign of life from the sender. |
| 1 | `Offer { count, total_bytes }` | sender | Announces an offer. |
| 2 | `Items { items }` | sender | The next items, repeated until `count` is reached. |
| 3 | `Resume { have }` | receiver | What is already stored. Zero or more, before `Accept`. |
| 4 | `Accept` | receiver | Send the data. |
| 5 | `Cancel { reason }` | either | 1: declined. 2: failed to verify or store. 3: busy, the sender serves another device (sender, before the offer). 4: released, the sender took the transfer back (sender). |
| 6 | `Complete` | receiver | Everything is verified and stored. |
| 7 | `Progress { bytes }` | receiver | Bytes that arrived, while data flows. Only when both sides announced it. From the sender it is a sign of life, only to a receiver that announced key 4. |

Every message has `ext: BTreeMap<u32, Vec<u8>>` for later additions. Unknown
keys are ignored. An unknown tag or trailing bytes are errors.

Keys of `ext` in `Hello`. A key is never used again for something else, and a
new one takes the next number:

| Key | From | Value | Meaning |
|---|---|---|---|
| 1 | both | any | This side takes and sends progress messages. |
| 2 | receiver | 16 bytes | The claim token. |
| 3 | both | UTF-8 | The name the device gives itself. |
| 4 | receiver | any | It takes a sign of life from the sender, see [Resume](#resume). |

The next free key is 5.

## Items

| Tag | Item | Fields |
|---|---|---|
| 0 | `File` | relative path with `/`, size, modification time |
| 1 | `Folder` | relative path; listed only for empty folders |
| 2 | `Text` | body; it must be the only item |

A text offer has no data stream: the receiver answers `Accept` and `Complete`.

## Data stream

For each file that is not already complete:

```text
header   u32 item index, u64 first chunk (little-endian)
chunks   for each chunk from the first one: data, then its 32 byte BLAKE3 hash
root     32 bytes
```

After the last file comes a header with item index `0xFFFFFFFF`.

Chunks are 4 MiB; the last one of a file may be shorter. The root is BLAKE3 over
the concatenated chunk hashes of the whole file, including chunks that were not
sent again. The receiver checks every chunk before writing it, and after the
file is synced it recomputes the root from the bytes on disk.

## Resume

A `Resume` entry is `(item, next_chunk, last_hash)`. `next_chunk` is
`u64::MAX` for a file that is already complete: one this receiver stored under
that path, size and modification time, and that is still there with that size.
Its content is not read again. A sender that gives no time (0) leaves only the
path and the size, so such a file is called complete only to the sender it came
from, known by its endpoint id. From any other sender it is taken again and
stored under a new name. For a file that is not complete the receiver only
names chunks it recorded and that still hash to the record. The sender compares `last_hash`
with its own chunk `next_chunk - 1`; if it differs, that file is sent from the
start, which the data header says.

Before the first chunk of a resumed file the sender reads and hashes what it
skips, for the root, and sends nothing on the data stream. From a slow disk
that takes longer than a receiver waits in silence. So a receiver puts the key
`4` in the `ext` of its `Hello`, and to such a receiver the sender writes
`Progress { bytes: 0 }` on the control stream every 5 seconds while it reads
what is skipped. The number means nothing. The receiver counts its wait for the
first chunk from the last one of these. A receiver without the key is an older
build or the web app: it gets none and waits as before, 30 seconds and one more
for every 20 MB skipped. A sender that is older ignores the key and sends none,
and the receiver waits in that same way.

A receiver that loses the connection dials again and goes through the same
steps. It refuses an offer that differs from the one the user accepted.

## Limits

| What | Limit |
|---|---|
| Control frame payload | 64 KiB |
| Items per offer | 100,000 |
| All `Items` frames together | 32 MiB |
| Total file size per offer | 1 TiB |
| Path | 1024 bytes, 32 components of at most 255 bytes |
| Text | 32 KiB |
| Device name | 32 characters |

## Ending a connection

Application close codes: 0 done or nothing to report, 1 cancelled by the sender,
2 failed, 3 verified and stored. A receiver that is stopped closes with 0, so that
the sender treats it like a lost connection. After an accepted transfer loses its
receiver, the sender waits 5 minutes.

Code 3 is sent by a receiver only after it verified and stored everything, right
after `Complete`. A sender that never read `Complete` (the message was lost, or
the close frame overtook it) counts the close as the end of the transfer, but
only if the offer was accepted and it had handed all data to the network. A
close with code 3 before that is an error ("the receiver said it had stored
everything before all data was sent"), never a success. Code 3 needs no new
protocol version: an older sender does not know it, treats it like any other lost
connection and waits as before; a newer sender that gets code 0 from an older
receiver also waits as before.

The receiver does not retry the report. The close frame is the last thing a
receiver sends. QUIC answers every packet that still arrives for a closed
connection with the close frame again, and the receiver stays in that state until
the connection drains, so a lost frame is repeated as long as the sender keeps
sending. A sender that hears nothing at all ends by the idle timeout and
waits for the receiver as for any lost connection; a retry by the receiver
would need it to dial again after its process has finished, which is not
simple and is not done.

## Finding each other again

A ticket names the addresses the sender had when it was made. When both devices
move to another network at once, such as a hotspot without internet, those
addresses are wrong, and without a relay nothing can pass on the new ones. This
is outside `srsendd/1`: nothing on the wire changes, and a side that does not
do it is served as before.

- The name: BLAKE3 (derive key `srsendd 1 find again name`) of the receiver's
  claim token (16 bytes) and the sender's id (32 bytes), the first 16 bytes, in
  base32 without padding, lower case. Only the two devices know the token, so
  the name shows neither the sender's id nor anything else of the ticket. It
  is the same for as long as the transfer lasts, on every network.
- The sender announces that name over mDNS, service `srsendd-again`, on every
  IPv4 network it is on, with its port and only those of its addresses that
  are on an interface of its own and are private, link-local or unique local:
  not the address a relay or a router sees it under. It does so only while the
  device that holds the transfer is away: after an `Accept`, from the moment
  no connection of the holder is running, until it is back, the transfer
  ends, the sender frees it, or the sender's wait (5 minutes) is over and the
  transfer ends with it. No device name is sent. Nothing is announced for a
  receiver without a token.
- What counts is the TXT attribute `a`: base64 (URL alphabet, no padding) of
  a number of 8 bytes that only grows (a count of what this sender has
  said in this run, not a clock), one byte with the count of addresses
  (at most 8), for each address one byte `4` or `6`, the address and 2 bytes
  of port, and then 16 bytes of check. The check is keyed BLAKE3 over all
  before it, with the key BLAKE3 (derive key `srsendd 1 find again check`) of
  the claim token and the sender's id. Numbers are big endian.
- The receiver listens for that one name: after its accepted transfer lost the
  connection, and from the start when it continues a transfer it accepted in
  an earlier run. It drops every other name. Of an answer under the name it
  reads only the attribute `a`, and the check first: an answer without it,
  with a wrong one, or with a number that is not higher than the highest it
  has taken, changes nothing. It dials the addresses of the newest answer
  beside the ticket's addresses. What it hears ends the pause between two
  attempts, never an attempt that is running. It announces nothing, and stops
  listening once it is connected.
- The connection is the ordinary one: the sender's key is checked against the
  ticket, the claim token is sent, and within one run of the receiver the
  offer must have the hash that was accepted. A receiver that is started
  again shows the offer again.
- Both sides start mDNS afresh every minute while they announce or listen, so
  that what other devices say under the service is not kept for longer.

## Nearby

A way to hand a ticket to a device on the same network without a QR code or a
link. It does not change a transfer: the receiver gets the ordinary ticket and
goes on from there.

Each side opens an endpoint of its own for this, with a new key each time, no
relay and no port mapping. The ALPN is `srsendd/nearby/2` or, when one of the
two does not have it, `srsendd/nearby/1`: the sender offers both in one
handshake and the receiver takes 2 if it can. The receiver
announces itself over mDNS under the service name `srsendd-near` (not
`srsendd`, which `--mdns` uses) with its cleaned device name, only while its
Receive page is open. The sender only listens, and keeps at most 20 devices.

When the sender picks a device it connects and opens one stream:

| Step | From | Bytes |
| --- | --- | --- |
| hello | sender | `1` |
| commitment | receiver | 32: BLAKE3 (derive key `srsendd nearby 1 commitment`) of the sender's id, the receiver's id and the receiver's nonce |
| nonce | sender | 32, random |
| nonce | receiver | 32, the one it committed to; the sender checks it and ends the connection if it does not fit |
| proofs | sender | version 2 only: 1024, 32 proofs of 32 bytes, see below |
| answer | receiver | version 2 only: 32, its own proof or random bytes |
| ticket | sender | `2`, the length as two bytes, the ticket (at most 1024 bytes), only after its person said the codes are the same or, in version 2, when the receiver is a trusted device |
| arrived | receiver | `2` |

Both screens show a code: BLAKE3 (derive key `srsendd nearby 1 code`) of both
ids and both nonces, the first four bytes as a number, modulo 10 000, as four
digits. The order matters: the receiver fixes its nonce before it sees the
sender's, so nobody between the two can pick nonces until the codes agree.

A receiver takes one request at a time and refuses the others. Each message has
10 seconds. The sender has 60 seconds to confirm. "Different", silence or a
late answer close the connection with nothing sent, and the receiver then
takes nobody for 3 seconds.

A receiver shows few codes. Each code that was shown counts for 90 seconds
from when it left the screen, whether a ticket came or not. A sender that has
the receiver's nonce knows the code, so one that then goes away, or sends no
proofs, counts in the same way from that moment, with nothing shown. A sender
whose proof fits does not count. While 2 count, a
sender that is not a trusted device gets no code: in version 1 the connection
is closed after `hello`, in version 2 after the proofs and before the answer,
so the sender shows no code either. A trusted device shows no code and is
served as always. 90 seconds is more than one code of a sender lasts (two
messages of 10 seconds and 60 seconds to confirm), so whoever sits between
two devices gets to know at most 2 codes of the receiver for one code of the
sender. While 2 count, a sender of version 2 still gets the nonce, because a
trusted device needs it for its proof; that code is never shown and does not
count again.
A sender asks a device a second time by itself only when it could not
connect, never after it sent its nonce. Nothing of this changes a message:
a device of an older version on the other side works as before.

### Trusted devices (version 2)

Two devices that trust each other share a secret of 32 bytes. With it they know
each other again, and the code can be left out. The Android app and the full
screen of the command line program use this; `send` and `recv` do not.

A new pair takes its secret from the TLS exporter (RFC 5705) of the connection
on which the codes were compared, with the label `srsendd nearby 2 pair secret`
and, as the context, the sender's id, the receiver's id, the sender's nonce and
the receiver's nonce (128 bytes). It is never sent. The sender's side offers it
to its person after the ticket arrived, the receiver's side after it has the
ticket. Each stores it if its own person says so. The other side is not told,
and it works only when both did. A pair that knows each other keeps its secret.

A proof is BLAKE3 keyed with the secret, over a label and the same 128 bytes.
The label is `srsendd nearby 2 sender proof` or `srsendd nearby 2 receiver
proof`. So a proof fits one session and one side only.

The sender always writes 32 proofs: one for each device it trusts, at most 32,
and random bytes for the rest, sorted by their bytes. The receiver cannot tell
how many are real. It compares all of them, in constant time, with those of its
own secrets. It answers with its proof for the first secret that fits, or with
32 random bytes. The sender checks the answer in the same way.

When both proofs hold, both sides know which device it is. When none fits,
nothing ends: both screens show the code, as in version 1. The name is never
looked at.

