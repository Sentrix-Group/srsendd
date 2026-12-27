# 0001. Repository layout and project conventions

Status: accepted, 2026-12-21.

## Comparison

Read from shallow clones of the default branches on 2026-12-21. "None found"
means nothing in the repository files; a GitHub App such as a CLA bot would not
show there.

### Legal and project files

| Project | License | Copyright line | CLA or DCO | CONTRIBUTING / SECURITY / CODEOWNERS / CODE_OF_CONDUCT | CHANGELOG |
|---|---|---|---|---|---|
| iroh | MIT or Apache-2.0 | `Copyright 2025 N0, INC.` | none found | yes / yes / no / yes | git-cliff |
| sendme | MIT or Apache-2.0 | `Copyright 2026 N0, INC.` | none found | no / no / no / no | none |
| LocalSend | Apache-2.0 | `Copyright 2022-2026 Tien Nam Do` | none found | yes / no / no / no | per version, own format |
| croc | MIT | `Copyright (c) 2017-2025 Zack` | none found | no / yes / no / no | none |
| magic-wormhole.rs | EUPL-1.2 | none of its own | none found | no / no / no / no | Keep a Changelog |
| tokio | MIT | `Copyright (c) Tokio Contributors` | none found | yes / yes / no / yes | per crate |
| rustls | Apache-2.0, ISC or MIT | `Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>` | none found | yes / yes / no / yes | points to GitHub releases |
| ripgrep | Unlicense or MIT | `Copyright (c) 2015 Andrew Gallant` | none found | yes / no / no / no | own format |

### Layout and automation

| Project | Layout | CI: fmt / clippy / deny / MSRV / fuzz | Release | Actions pinned by | README sections |
|---|---|---|---|---|---|
| iroh | crates at root | yes / yes / yes / yes / no | Linux, macOS, Windows binaries and Docker; no checksum or signing step found | mostly commit SHA, checked by pinact and zizmor | what it is, getting started, repository structure, license |
| sendme | single crate | yes / yes / yes / yes / no | Linux, macOS, Windows binaries; no checksum or signing step found | commit SHA | installation, usage, license |
| LocalSend | app, cli, packages, server | yes / yes / no / no / no | many per-platform workflows; Windows code signing | mostly tag | about, download, setup, how it works, building |
| croc | Go module | Go; fuzz smoke tests | Windows signing job, packages | mostly tag | install, usage, deployment |
| magic-wormhole.rs | root library and cli | yes / yes / yes / yes / no | Linux, Windows, macOS archives | tag | comparison, getting started, license |
| tokio | crates at root | yes / yes / yes / yes / yes | crates only | tag | overview, example, MSRV, release schedule, license |
| rustls | crates at root | yes / yes / yes / yes / yes | crates only | tag | status, approach, platforms, example, license |
| ripgrep | `crates/` | yes / no / no / pinned version / yes | about 16 targets, SHA-256 files and build attestations | mostly tag | screenshots, comparison, installation, building |

## Decisions

The planned layout stays: a `crates/` workspace with `proto`, `core`, `cli` and
`e2e`, plus `fuzz/` and `xtask/`.

Adopted from the comparison:

| Change | Seen in | Why |
|---|---|---|
| Check advisories daily (`audit.yml`) | iroh, tokio | An advisory can appear while the code does not change. |
| Lint workflows with zizmor, pin actions by SHA | iroh, sendme | Catches unsafe workflow patterns that review misses. |
| Compile the fuzz targets in CI | rustls, ripgrep, tokio run fuzzing | The `fuzz/` directory is outside the workspace and would otherwise rot. |
| For releases in phase 1: SHA-256 files and build provenance attestations | ripgrep | Lets users verify a download without a signing key of ours. |

Added beyond the plan:

- `srsendd-proto` is `no_std` and CI checks its dependency tree. A wasm32 build
  alone does not catch I/O: `std` compiles for that target, and so does iroh.
- `unsafe_code` is forbidden workspace-wide. A future FFI crate will need its own
  lint settings.

Not adopted:

- `CODE_OF_CONDUCT.md`: only 3 of 8 have one. (2026-12-27: `CODE_OF_CONDUCT.md` was added later.)
- git-cliff: the changelog is written by hand in Keep a Changelog format.
- Dropping CODEOWNERS: none of the eight has one, but we
  keep it because the `main` ruleset requires code owner review.

## License

MIT or Apache-2.0, at the user's option, inbound equals outbound, no CLA, no
DCO. The first draft of this ADR chose MIT only and said to revisit before the
first release. It was revisited then: dual MIT and Apache-2.0 is what iroh, the
library srsendd is built on, and most Rust libraries use, and it adds an
explicit patent grant for those who want one while MIT stays available for those
who do not. The copyright holder is unchanged. The files are `LICENSE-MIT` and
`LICENSE-APACHE`; contributions are accepted under both (see CONTRIBUTING.md).
Relicensing is cheap now, with no outside contributors yet, and harder later.
