# Threat model

The peer is untrusted until the user accepts, and its data stays untrusted
after. Relays and the local network are untrusted. Anyone who has a ticket can
receive what it offers, so a ticket is shared like a password.

## Requirements and how they are met

| Requirement | How | Test |
|---|---|---|
| Nothing is written to disk before accept | The output folder and resume state are created afterwards | `declining_cancels_both_sides` |
| Names cannot leave the output folder | Checked and NFC normalised in `srsendd-proto`; written through `cap-std` handles without following symlinks | `unsafe_names_are_refused`, `symlinks_in_the_output_directory_are_not_followed` |
| Existing files are not overwritten | A new name is reserved with create-new, then the finished file is renamed onto it | `an_existing_file_is_not_overwritten` |
| Damaged data is not kept | Per chunk BLAKE3 before writing, root recomputed from disk before renaming | `a_chunk_that_does_not_match_its_hash_fails_verification`, `a_damaged_partial_file_is_caught_on_resume` |
| Decoding is bounded | `DecodeLimits`, frame, item, size and offer limits | `an_offer_of_4_billion_items_is_refused` |
| Peer text cannot steer the terminal | Control and direction characters are escaped before printing and in JSON | `text_is_printed_escaped_and_written_nowhere` |
| An accepted offer cannot be swapped | The offer's hash must match after a reconnect | `a_changed_offer_after_reconnect_is_refused` |
| The peer is the one in the ticket | iroh authenticates the endpoint id; it is compared again after connecting | `peer_must_match_the_ticket` |
| No replayable early data | 0-RTT is not used | `zero_rtt_is_never_used` (source check) |
| Received files are marked | Mark of the Web on Windows, `com.apple.quarantine` on macOS | `received_files_are_marked_as_downloaded` |
| Junk and floods are cheap | Packets that are not ours are dropped without a reply; handshakes are rate limited and capped at 8; logs are rate limited | `junk_packets_are_ignored_without_log_spam`, `gate_limits_burst_and_concurrency` |

## Limits of these protections

- Reading the file back for the root check may be served from the page cache,
  so it does not prove what the storage medium holds.
- The symlink rules protect against what is in the output folder. A local
  process that changes that folder during a transfer, with the same user rights,
  is out of scope.
- The download marks tell the system where a file came from. They do not scan it.
- The rate limit is shared by all sources: a flood from one address can delay
  another.
- Tickets hold the sender's network addresses.
- A relay cannot read what it carries, but it sees IP addresses, endpoint ids,
  times and byte counts. By default that is one of the two srsendd relays. n0
  is used only if the sender asks for it with `--relay n0`; a receiver then
  connects to the n0 relay the ticket names.
- A ticket names both srsendd relays. If the sender's relay dies, the sender
  moves to the other within about a minute, and the same ticket keeps working:
  `recv` goes on trying for about 90 seconds. A ticket
  made with `--relay <url>` or after a fallback to n0 names one relay, and loses its
  relayed path if that relay goes down.
