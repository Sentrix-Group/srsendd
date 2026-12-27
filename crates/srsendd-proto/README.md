# srsendd-proto

The wire messages, tickets and verification rules of [srsendd](https://github.com/Sentrix-Group/srsendd), which sends files straight from one device to another, end-to-end encrypted. It does no I/O, so the command line program, the Android app and the web app share one decoder.

The protocol is described in [docs/protocol.md](https://github.com/Sentrix-Group/srsendd/blob/main/docs/protocol.md). This crate is a library for srsendd's own programs, and its interface can change between versions. For the program, see the [srsendd repository](https://github.com/Sentrix-Group/srsendd).

Licensed under either of MIT or Apache-2.0, at your option.
