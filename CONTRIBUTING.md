# Contributing

Thanks for helping. You do not need to know Rust. English or Indonesian, both are fine.

## Without code

- **Try it on your device** and say what happened, good or bad: [#216](https://github.com/Sentrix-Group/srsendd/issues/216).
- **Translate** the app, the website or the README: [#218](https://github.com/Sentrix-Group/srsendd/issues/218).
- **Report a bug or share an idea** in [Issues](https://github.com/Sentrix-Group/srsendd/issues) or [Discussions](https://github.com/Sentrix-Group/srsendd/discussions).

Security problems go to [private reporting](SECURITY.md), not to a public issue. Never post a real ticket.

## With code

1. Pick a [good first issue](https://github.com/Sentrix-Group/srsendd/labels/good%20first%20issue) and comment that you take it. For something large, open an issue first.
2. Branch from `develop`.
3. If you changed Rust code, run:

   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   cargo deny check
   ```

4. Open the pull request against `develop`, not `main`. Say what changed and how you checked it.

Stuck? Open the pull request as a draft and ask there.

## Rules

- Commit messages are one short sentence, without a prefix such as `feat:`.
- AI tools are fine. Commits carry human names only: no `Co-Authored-By` line for an AI tool. You answer for what you send.
- No `unsafe` code.
- Dependencies point one way: `srsendd` -> `srsendd-core` -> `srsendd-proto`. `srsendd-proto` does no I/O.
- Versions go in `[workspace.dependencies]`. Add a dependency only with the code that uses it.
- Note user-visible changes in [CHANGELOG.md](CHANGELOG.md).
- When install or use commands change in `README.md`, `docs/install.md` or `docs/usage.md`, change them in `docs/readme` too.

## Website

The texts are in `web/content/`, one file per language with the same keys. To build and see it:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo xtask site
python3 -m http.server -d web/dist --bind 127.0.0.1 8000
```

## License and conduct

Your contribution is licensed under both [MIT](LICENSE-MIT) and [Apache 2.0](LICENSE-APACHE), like the rest of srsendd. There is nothing to sign.

Please follow the [code of conduct](CODE_OF_CONDUCT.md).
