# Protocol (draft)

ALPN: `srsendd/1`. Nothing here is implemented, and all of it may change.

## Streams

One bidirectional control stream, plus one unidirectional data stream per file.

## Control messages

| Message | From | Meaning |
|---|---|---|
| `Hello` | both | Opens the session. |
| `Offer` | sender | Lists the items on offer. |
| `Accept` | receiver | Accepts, with the position to resume from. |
| `Reject` | either | Refuses the offer or a resume position. |
| `FileDone` | sender | All data of one file was sent, with its root hash. |
| `Verified` | receiver | The received file matches the root hash. |
| `Complete` | sender | The transfer is finished. |
| `Cancel` | either | Stops the transfer. |

Every message carries `ext: BTreeMap<u32, Vec<u8>>` for later extensions.
Unknown extension keys are ignored. An unknown message variant is an error.

## Items

`File`, `Text`, `Folder`, `App`.

## Hashing

Files are split into 4 MiB chunks (the last may be shorter). Each chunk is hashed
with BLAKE3. The root is BLAKE3 over the concatenated 32-byte chunk hashes.

## Resume

The receiver re-reads and re-hashes every chunk it recorded before resuming.
Checking only the last chunk lets a damaged earlier chunk produce a wrong file.

## Decode limits

Every decode is bounded. Starting values from the prototype: 4096 items per
collection, 64 KiB per string, 64 KiB per frame.

## Open points

- Field layout and stable variant tags.
- Data stream header.
- Encoding of the resume position and reject reasons.
