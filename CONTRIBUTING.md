# Contributing

Open an issue before starting anything large.

Everyone who takes part follows the [code of conduct](CODE_OF_CONDUCT.md).

## License of contributions

Inbound equals outbound: srsendd is licensed under either of the
[MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at the
user's option. By submitting a contribution you agree that it is licensed under
both, with no additional terms. There is no CLA and no sign-off requirement.

## Before opening a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

## Website

`cargo xtask site` builds it into `web/dist/`. It needs the wasm target and the
matching CLI:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
python3 -m http.server -d web/dist --bind 127.0.0.1 8000
```

The copy is in `web/content/`, one file per language with the same keys.

## Rules

- Branch from `develop` and open the pull request against `develop`, not `main`.
- AI tools are fine. Commits carry human names only: no `Co-Authored-By` line for an AI tool. You answer for what you send.
- Dependencies point one way: `srsendd` -> `srsendd-core` -> `srsendd-proto`.
- `srsendd-proto` does no I/O.
- Versions go in `[workspace.dependencies]`. Add a dependency only with the code
  that uses it.
- No `unsafe` code.
- Commit messages are one imperative sentence of at most 50 characters, without a
  prefix such as `feat:`.
- Pull requests are squash merged.
- Note user-visible changes in [CHANGELOG.md](CHANGELOG.md).
- When the install or use commands in `README.md`, `docs/install.md` or `docs/usage.md` change, change them in the translations in `docs/readme` too.
