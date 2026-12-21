# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Project skeleton: workspace, crate stubs, documentation and CI.
- Website in `web/`, in English and Indonesian.
- `srsendd send` and `srsendd recv`: files, folders and text over LAN and
  internet, resume after interruptions, BLAKE3 verification, JSON output.
- `send --port` for a fixed UDP port.
- The srsendd relays in Jakarta and Singapore are the default, with the n0
  relays as fallback. A ticket
  names both, so it keeps working when one of them goes down.
- `recv` tries again for about 90 seconds while the sender does not answer, and
  goes through the relay alone if a direct attempt stays silent. A sender that
  can receive UDP and not send it is reached this way.
- `deploy/relay/`: how to run your own relay.
