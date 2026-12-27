# Architecture

## Crates

| Crate | Role |
|---|---|
| `srsendd-proto` | Messages, limits, name validation, hashing, offer assembly. No I/O. |
| `srsendd-core` | Transfer engine: endpoint, inbound filtering, send, receive, resume. |
| `srsendd` | The command line tool, binary `srsendd`. |
| `srsendd-android` | Bridge for the Android app in `apps/android`. |
| `srsendd-wasm` | The engine of the web app. |
| `web/site-gen`, `web/site-wasm` | The website. |
| `srsendd-e2e` | End-to-end tests, not published. |
| `xtask` | Project automation (`cargo xtask site` builds the website). |
| `fuzz/` | cargo-fuzz targets, outside the workspace. |

## Dependency rules

- `srsendd` -> `srsendd-core` -> `srsendd-proto`. Never the other way.
  `srsendd-android` uses `srsendd-core`; `srsendd-wasm` uses only
  `srsendd-proto`.
- `srsendd-proto` has no async runtime, networking or filesystem access. CI
  enforces this in three ways: the crate is `no_std`, its dependency tree is
  checked for runtime and networking crates, and it is built for
  `wasm32-unknown-unknown`. The wasm build alone is not enough, because `std`
  and even iroh compile for that target.
- Use the individual `reliakit-*` crates, never the `reliakit` umbrella crate
  (`deny.toml` bans it). Used:
  - proto: `reliakit-codec`, `reliakit-derive`, `reliakit-validate`
  - core: `reliakit-timeout`, `reliakit-retry`, `reliakit-backoff`,
    `reliakit-bulkhead`, `reliakit-ratelimit`
- A dependency is added to `Cargo.toml` only when code uses it.
- `srsendd-core` has no user interface: it reports `Event`s. The command line
  tool is one consumer of them; a terminal or graphical front end can be another.
