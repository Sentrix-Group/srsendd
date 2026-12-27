# srsendd-core

The transfer engine of [srsendd](https://github.com/Sentrix-Group/srsendd), which sends files straight from one device to another, end-to-end encrypted. The command line program and the Android app are built on this crate. It makes the connection with [iroh](https://github.com/n0-computer/iroh), runs the `srsendd/1` protocol, verifies what arrives and keeps the state that lets an interrupted transfer continue.

It is a library for srsendd's own programs. Its interface can change between versions. For the program, see the [srsendd repository](https://github.com/Sentrix-Group/srsendd).

Licensed under either of MIT or Apache-2.0, at your option.
