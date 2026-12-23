# Architecture

## Crates

| Crate | Role |
|---|---|
| `srsendd-proto` | Messages, limits, name validation, hashing, offer assembly. No I/O. |
| `srsendd-core` | Transfer engine: endpoint, inbound filtering, send, receive, resume. |
| `srsendd` | The command line tool, binary `srsendd`. |
| `srsendd-e2e` | End-to-end tests, not published. |
| `xtask` | Project automation (`cargo xtask dist`). |
| `fuzz/` | cargo-fuzz targets, outside the workspace. |

## Dependency rules

- `srsendd` -> `srsendd-core` -> `srsendd-proto`. Never the other way.
- `srsendd-proto` has no async runtime, networking or filesystem access. CI
  enforces this in three ways: the crate is `no_std`, its dependency tree is
  checked for runtime and networking crates, and it is built for
  `wasm32-unknown-unknown`. The wasm build alone is not enough, because `std`
  and even iroh compile for that target.
- Use the individual `reliakit-*` crates, never the `reliakit` umbrella crate
  (`deny.toml` bans it). Planned use:
  - proto: `reliakit-codec`, `reliakit-derive`, `reliakit-validate`
  - core: `reliakit-timeout`, `reliakit-retry`, `reliakit-backoff`,
    `reliakit-bulkhead`, `reliakit-ratelimit`
- A dependency is added to `Cargo.toml` only when code uses it.
- `srsendd-core` has no user interface: it reports `Event`s. The command line
  tool is one consumer of them; a terminal or graphical front end can be another.

## Phases

**Phase 1.** CLI send and receive with tickets over LAN and internet; files,
folders and text; resume and verification; the srsendd relays.

**Phase 2.** Short codes, PAKE, rendezvous server, Indonesian
and English wordlists.

**Later: app.** Flutter for Android, Windows, macOS, Linux, and iOS last.

**Web.** The browser sends and receives over a relay; it exists.

Not created yet:

| Path | Phase |
|---|---|
| `crates/srsendd-pake` | 2 |
| `crates/srsendd-rendezvous` | 2 |
| `wordlist/` | 2 |
| `deploy/` | 2 |
| `crates/srsendd-ffi`, `app/` | app |
| `crates/srsendd-wasm`, `web/` | web |
