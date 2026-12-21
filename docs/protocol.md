# Protocol `srsendd/1`

Pre-release: the protocol may still change before the first release.

## Connection

QUIC through iroh, ALPN `srsendd/1`. The receiver dials the sender named in the
ticket and checks that the endpoint id it reaches is that one. 0-RTT is not
used.

Streams:

- one bidirectional control stream, opened by the receiver
- one unidirectional data stream, opened by the sender after `Accept`, carrying
  all files in offer order

## Versions

The protocol version is 1. It appears in three places:

- the ticket: `srs1` in front of the endpoint ticket, so `srs1endpoint...`. A
  receiver that reads another number, or a ticket of the first builds with no
  number, stops before dialling and says to update srsendd.
- the ALPN `srsendd/1`. A sender refuses a handshake for any ALPN it does not
  speak with the TLS alert `no_application_protocol`, after checking that the
  name starts with `srsendd/`; a receiver reports that as "update srsendd"
  instead of waiting. Packets that are not ours are still dropped without a reply.
- `Hello { version }`. A different number ends the session with a message that
  says which side is newer.

A change of any of the three that older builds cannot read raises the number in
all of them.

## Control frames

A `u32` little-endian length followed by at most 64 KiB of payload, encoded with
`reliakit-codec`. The length is checked before anything is allocated.

| Tag | Message | From | Meaning |
|---|---|---|---|
| 0 | `Hello { version }` | both | Opens the session. Version 1. |
| 1 | `Offer { count, total_bytes }` | sender | Announces an offer. |
| 2 | `Items { items }` | sender | The next items, repeated until `count` is reached. |
| 3 | `Resume { have }` | receiver | What is already stored. Zero or more, before `Accept`. |
| 4 | `Accept` | receiver | Send the data. |
| 5 | `Cancel { reason }` | either | 1: declined. 2: failed to verify or store. |
| 6 | `Complete` | receiver | Everything is verified and stored. |

Every message has `ext: BTreeMap<u32, Vec<u8>>` for later additions. Unknown
keys are ignored. An unknown tag or trailing bytes are errors.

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
`u64::MAX` for a file that is already complete. The receiver only names chunks
it recorded and that still hash to the record. The sender compares `last_hash`
with its own chunk `next_chunk - 1`; if it differs, that file is sent from the
start, which the data header says.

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

## Ending a connection

Application close codes: 0 done or nothing to report, 1 cancelled by the sender,
2 failed. A receiver that is stopped closes with 0, so that the sender treats it
like a lost connection. After an accepted transfer loses its receiver, the sender
waits 5 minutes.
