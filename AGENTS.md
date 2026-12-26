srsendd sends files from device to device. Rust workspace, an Android app and a static website.

The rules are in [CONTRIBUTING.md](CONTRIBUTING.md). Read it first.

## Where things are

- `crates/srsendd-proto`: messages, limits and state. No I/O.
- `crates/srsendd-core`: network, sending, receiving, resume.
- `crates/srsendd`: the command line and the full screen.
- `crates/srsendd-android` and `apps/android`: the Android app.
- `crates/srsendd-wasm` and `web/static`: the web app.
- `web/content`: the website text, the files for each language with the same keys.
- `assets`: pictures and icons. Do not put them in code.
- `docs/architecture.md`, `docs/protocol.md`, `docs/threat-model.md`: how it works and what must hold.

## After an edit

Run the four commands in CONTRIBUTING.md. For the website also run `cargo test -p site-gen --locked`.

## Keep in mind

- Everything from the other side is untrusted: names, sizes, counts, messages. Keep the checks and limits.
- Nothing is written before the receiver accepts.
- A ticket or link is a secret. Never put a real one in a log, a test or an issue.
- Make the smallest change that solves it. Short, plain comments.
