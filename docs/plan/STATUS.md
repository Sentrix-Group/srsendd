# Status

## Done

Nothing merged yet.

## Next

Phase 1, one PR each into `develop`: n0 opt-in, hedged relay dial, protocol
version, discovery flags, test gaps.

## Open questions

See the end of this file once work has run into them.

## Audit (Phase 0, `main` at 728ff6e)

**Build.** A Cargo workspace: `srsendd-proto` (messages and rules, no I/O,
builds for wasm32), `srsendd-core` (engine), `srsendd` (CLI), `srsendd-e2e`,
`web/site-gen` + `web/site-wasm` + `xtask` (`cargo xtask site` writes
`web/dist`). CI: fmt, clippy, tests on Ubuntu and Windows (macOS only after a
push to `main`), cargo-deny, MSRV 1.91, proto on wasm32, 20 s per fuzz target,
zizmor. `pages.yml` builds the site on pull requests and deploys from `main`
only. `release.yml` runs on `v*` tags and by hand, with six targets (Linux is
glibc, not static).

**Versions.** ALPN `srsendd/1` and `Hello { version: 1 }`. The ticket is iroh's
`EndpointTicket` with no version of its own. A mismatch says "speaks another
version"; a sender ignores an unknown ALPN without a reply, so a newer receiver
would only see silence.

**Test gaps.**

| Case | Today |
|---|---|
| Both behind CGNAT (mobile data) | not tested; the relay path is tested with direct paths switched off |
| Windows paths and names | rules in `srsendd-proto`; end-to-end on Windows CI, few hostile names |
| Files over 4 GB | not tested |
| Thousands of small files | `more_than_ten_thousand_files_arrive` |
| Resume after a drop | kills, damaged partial file, stalled connection, relay move |
| Fuzzing | 20 s per pull request, nothing scheduled |

**Issues.** #12 (33 s wait when the sender cannot send UDP) and #10 (n0
fallback is automatic). Both are Phase 1.

**What the web app needs from the core.** Today `srsendd-core` is tied to the
desktop: `cap-std` and `std::fs` for output (`sink.rs`, `source.rs`), `redb` for
resume state, mDNS, tokio with threads (`spawn_blocking`). The protocol steps
in `send.rs` and `recv.rs` are the part to share. So Phase 2 is: storage behind
a trait (read a file's bytes; write, verify and finish a file), a wasm-friendly
timer and spawner, and the native pieces behind the `native` feature. iroh in a
browser has no UDP, so every browser transfer is relayed.

**This machine.** No `clang` (needed to compile `ring` for wasm32) and no
Playwright browsers yet. 26 GB free; work stops under 10 GB.

## Decisions taken without you

- `STATUS.md` is updated inside each feature pull request, not by a pull request
  of its own.
