# Testing

```sh
cargo test --workspace
```

The end-to-end tests in `crates/srsendd-e2e` build the `srsendd` binary and run
it with relays off. They need a network interface with an address, and take a
few minutes.

## The seven core cases

| # | Case | Test |
|---|---|---|
| 1 | No byte is written before accept | `declining_cancels_both_sides` |
| 2 | Unsafe names are rejected | `unsafe_names_are_refused` |
| 3 | A damaged chunk in a partial file is caught on resume | `a_damaged_partial_file_is_caught_on_resume` |
| 4 | An offer claiming 4 billion items is rejected before allocation | `an_offer_of_4_billion_items_is_refused` |
| 5 | An unknown message is rejected | `an_unknown_message_is_refused` |
| 6 | Junk packets, as relay address discovery produces them, are ignored without log spam | `junk_packets_are_ignored_without_log_spam` |
| 7 | Child processes are killed when a test ends | `child_processes_die_with_the_test` |

## Resume

`twenty_kills_all_resume_to_an_identical_file` kills the receiver at twenty
points and compares the result byte for byte. A kill keeps the page cache, so
this does not test what survives a power loss.

`SRSENDD_CHECKPOINT_BYTES` lowers the 64 MiB checkpoint so that small test
files show resume. `SRSENDD_RESUME_WAIT_SECS` shortens the 5 minutes a sender waits.
Both are test settings.

`ctrl_c_on_the_receiver_keeps_the_transfer_for_a_resume` covers a stopped
receiver (not on Windows, where the test cannot send Ctrl+C).

## Names, large files and networks

- `names.rs`: Unicode (composed and decomposed), emoji, long, dotted and deep
  names, and two names that differ only in case, through the real binary. It
  runs on Linux, macOS and Windows in CI, so each receiving system's own rules
  apply.
- `large.rs` (ignored, needs about 5 GB of disk): a file of 4 GiB and 12,345
  bytes with marks on the 32 bit boundaries. It took about 2.5 minutes in a debug
  build on one machine. The `slow` workflow runs it every Sunday on Linux and
  Windows.
- `crates/srsendd-e2e/net/cgnat.sh`: two devices in separate networks behind NAT
  that gives every destination its own port, with a relay outside, once with UDP
  allowed and once dropped. Both must end on the relay, verified. Needs docker
  and sudo; `slow` runs it every Sunday.
- `more_than_ten_thousand_files_arrive`: 10,500 small files. On Windows CI it
  once reached 98% at its 120 second limit.

## Fuzzing

```sh
cargo +nightly fuzz run decode_control   # also: offer, name, data_header, ticket
```

CI runs each target for 20 seconds on every pull request, and every Sunday the
`fuzz` workflow runs each for 10 minutes (by hand with another length, and a
crashing input is kept as a workflow artifact for 30 days).

## Not covered by tests

Two physical devices, real Wi-Fi, `--mdns` between machines (the end-to-end
tests only watch the multicast packets on one machine), transfers through a
relay, and Termux.

## Known limits of the tests

- The folder test with 10,500 small files takes about 80 s on the Windows runner (roughly 86 files per second there), so the end-to-end tests wait up to 240 s for a step, not 120 s. A slow Windows disk is the cause that is known; the program itself has not been tuned for many small files yet.
