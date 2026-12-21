# Contributing

srsendd is pre-alpha. Open an issue before starting anything large.

## License of contributions

Inbound equals outbound: by submitting a contribution you agree that it is
licensed under the [MIT license](LICENSE), the license of this project. There is
no CLA and no sign-off requirement.

## Before opening a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

## Rules

- Dependencies point one way: `srsendd-cli` -> `srsendd-core` -> `srsendd-proto`.
- `srsendd-proto` does no I/O.
- Versions go in `[workspace.dependencies]`. Add a dependency only with the code
  that uses it.
- No `unsafe` code.
- Commit messages are one imperative sentence of at most 50 characters, without a
  prefix such as `feat:`.
- Pull requests are squash merged.
- Note user-visible changes in [CHANGELOG.md](CHANGELOG.md).
