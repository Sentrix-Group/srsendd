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
- The srsendd relays in Jakarta and Singapore are the default. A ticket names
  both, so it keeps working when one of them goes down.
- `--relay n0` also allows n0's public relays when neither of ours answers.
  Without it only direct connections work then, and `send` says so.
- `recv` tries again for about 90 seconds while the sender does not answer, and
  goes through the relay alone if a direct attempt stays silent. A sender that
  can receive UDP and not send it is reached this way.
- `deploy/relay/`: how to run your own relay.
