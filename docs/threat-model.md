# Threat model (draft)

These are requirements for the implementation. None is implemented yet.

The peer is untrusted until the user accepts, and its data stays untrusted after.
Relays and the local network are untrusted.

## Requirements

- Nothing is written to disk before `Accept`.
- File names from a peer are validated: no path traversal, no absolute paths, no
  right-to-left override or control characters, normalized to NFC.
- Text from a peer is escaped before it is printed.
- Every decode uses `DecodeLimits`.
- Received files get the Mark of the Web on Windows and the quarantine attribute
  on macOS.
- The remote endpoint id is verified against the expected one.
- 0-RTT is never used.
- Inbound connections are classified before they are accepted. A call to
  `accept()` returning is not proof of a peer.
- Relay QUIC address discovery (QAD) packets are ignored. The endpoint's own
  address discovery can surface as an inbound attempt. Junk is dropped without a
  reply, and logging is rate limited.
