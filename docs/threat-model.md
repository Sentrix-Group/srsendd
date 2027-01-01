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
| A receiver cannot make the sender show a false percentage | A reported byte count is kept only upward, capped at what the sender handed to the network, taken only when both sides announced it, and limited to 4 a second | `a_receiver_cannot_push_the_senders_progress_ahead_or_back`, `progress_nobody_agreed_to_is_ignored`, `the_gate_allows_a_burst_and_then_the_rate` |
| A ticket cannot name an address in two ways, or smuggle bytes | One canonical text per address: flag bits and padding checked, trailing bytes refused, the default relays only by the flag; one decoder for the program, the app and the page | `spelling_out_the_default_relays_is_refused`, `damaged_bodies_are_refused`, fuzz target `ticket` |
| A second device cannot take a transfer from the one receiving it, or see what is offered | The receiver sends a random claim token, kept on disk from its start; the sender gives the transfer to the first token that accepts and answers every other device with a refusal before the offer. The holder returns with the same token; the sender can free it at once; it ends when the transfer ends, or after 5 minutes without the holder | `a_second_receiver_is_turned_away_before_it_sees_the_offer`, `the_first_receiver_killed_comes_back_while_the_second_is_trying`, `a_receiver_killed_before_its_first_byte_is_not_locked_out`, `freeing_it_gives_it_to_another_device_and_the_old_one_is_told`, `two_receivers_that_both_see_the_offer_do_not_both_get_it`, `a_holder_that_never_comes_back_loses_it_after_the_wait`, unit tests in `claim.rs` |
| A proof of a trusted device works once, for one side, and only with the secret | Keyed BLAKE3 over a label for each side, both ids and both nonces; compared in constant time; without a match the code is needed | `a_proof_does_not_fit_another_session`, `a_proof_of_one_side_is_not_one_of_the_other`, `proofs_of_another_session_or_of_the_receiver_are_not_taken`, `a_proof_sent_back_to_the_sender_is_not_taken`, `a_secret_on_one_side_only_falls_back_to_the_code` |
| Somebody between two devices nearby gets very few codes to try | A receiver lets a device that is not trusted get to know 2 of its codes, shown or not, and then shows none for 90 seconds, longer than one code of a sender lasts; a sender asks again by itself only a device it could not reach | `one_device_gets_few_codes_from_a_receiver_in_one_compare`, `after_two_codes_no_new_one_until_the_first_is_old`, `a_device_that_leaves_with_the_receivers_nonce_gets_few_tries`, `a_quiet_receiver_still_lets_a_trusted_device_in`, `a_device_that_leaves_with_the_nonce_is_not_asked_again` |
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
- Tickets hold the sender's network addresses. A version 2 ticket shortens the
  relay part to one flag, which stands for the two srsendd relays named in
  `DEFAULT_RELAYS`. If that list ever has to change, the ticket version does too:
  an old ticket then keeps meaning the relays it was made with, never new ones
  chosen later by whoever reads it.
- A receiver's progress numbers only decide what the sender prints. A lying
  receiver can show a lower number than the truth, or the most the sender sent,
  and nothing else: the transfer ends only on `Complete`, which comes after the
  receiver verified everything, or on a close with code 3 ("verified and stored")
  after the offer was accepted and all data was sent. Both are the receiver's own
  word: a receiver that lies there can make the sender say "sent" for files it
  never stored, which it could do with `Complete` as well. A close with code 3
  before all data was sent is refused. A receiver that is only stopped closes with
  code 0 and gets the 5 minute wait.
- The claim token is not a secret from the ticket's point of view: anyone who has the ticket can still be the first to accept, and then holds the transfer. It stops a second device from taking an accepted transfer away or from seeing the offer, not a device that has the ticket from being first. The token stays on the receiver's disk in its data folder, readable only as far as that folder is; whoever can read it can come back as that receiver, which someone who can read the output folder could do anyway. A device turned away learns only that a transfer is under way at this address.
- Local network discovery (mDNS) is off by default and is turned on only with `--mdns`. The app and the full screen have no setting for it. A transfer on one network uses the addresses in the ticket, or the relay.
- Nearby (the Android app and the full screen) announces a device name and its local addresses over mDNS to everybody on the same network, only while the Receive page is open, with a key that is new each time. Anybody there can announce any name, so a name on the list proves nothing. Before a ticket is handed over both screens show a four digit code, and the sender must say that they are the same. Somebody between the two devices needs both screens to show the same code. The sender's code stays as it is for the time to compare, and the receiver lets other devices get to know at most 2 of its codes in that time, counted also when a device goes away before a code is shown, so that is at most two chances in 10 000 each time the sender picks a device, and nothing when the codes do not agree. Before version 0.3.0 a receiver showed a new code every 3 seconds, about 20 in that time. Whoever skips the comparison gives the ticket to whoever answered. A device on the network can fill the list with made up names (it holds 20), which hides a real one, or make a code appear on a receiver's page, twice and then no more for 90 seconds. It can bring about the same with no code shown at all, by asking and going away: the page then only says that new codes are held back. In that time no device gets a code there but a trusted one, and a device on the network can keep it so by asking again; it gets nothing from either, and the QR code and the link still work. Opening the Receive page again begins anew.
- A send to several devices nearby (the Android app and the full screen) is an ordinary transfer for each of them, with a key and a ticket of its own, so what one receiver has does not let it see or disturb the transfer of another. A ticket that was shown as a QR code or a link, or handed to one device, is never handed to another. A device shows a new id each time and any name, so the sender's page can only recognise a trusted device for certain: another device with the same name is marked in the list, and the code tells them apart.
- Trusted devices (version 2 of Nearby; the Android app and the full screen use it): two devices whose codes were the same can keep a secret of 32 bytes, and then know each other without a code. Trust only leaves the code out. It says that the other side has the secret, not who holds the device or that its files are safe. What remains:
  - Somebody between the two at the first compare has the same chance as above, at most two in 10 000. Before, that gave one transfer. With trust it gives a secret with each side, and lasts until the device is removed.
  - A ticket that arrives is only the sender's word that the codes are the same. A sender that lies gets as far as the offer of trust on the receiver. So the receiver's person must have compared the code too before the secret is stored there; both programs ask.
  - A lost or stolen device that can be unlocked stays trusted until it is removed on the other one. The same goes for a copied secret: whoever has it passes for either of the two. Removing it on one side is enough.
  - With "Accept automatically", off at first, what a trusted device sends lands in Download, or in the receive folder of the full screen, without a question. It counts only for a ticket that came from that device under Nearby, which needs the Receive page open, and only when the offer comes within 30 seconds of that ticket: a sender cannot hand the ticket over and hold the offer back until nobody looks. The Android app also wants to be in front and the phone not on mobile data. When one of these does not hold, the question is shown as for anybody, and so it is after a transfer was stopped and continued. The list is looked at again when the offer comes. A link, a QR code or a name never sets it off. All other checks stay as they are for an offer that is accepted by hand.
  - What came in that way has no size limit of its own: the limits of any offer hold (100 000 items, 1 TiB), and on Android the free storage, which is looked at before the answer. The full screen does not look at the free space, for no offer. Whoever has the secret can so fill the storage, once for each time the Receive page is opened, with files of any kind and name that the name rules allow. Nothing checks what is in them.
  - The progress and Done pages, the notification and the history say "accepted automatically" with the name that was stored for the device. The name a sender gives itself is not used for it: whoever has the secret of one device cannot make it look like another.
  - While a trusted device has proved itself and not yet handed its ticket over, at most 70 seconds, no other device is heard. The page says whom it waits for, and going back lets the next one in.
  - The app keeps the secrets in its private storage, in no backup, and not encrypted by the app: whoever can read the files of the app has them.
  - The full screen keeps them in the file `trusted` in its settings folder, not encrypted. On Unix only the owner can read it; on Windows it is as private as that folder. Every program of the same user can read it, and so can a backup of the home folder. Such a program can also write it: add a device, or turn "Accept automatically" on. srsendd and the nightly build use the same file. A damaged file or one of a newer version is an empty list, and the codes are compared again.
  - The full screen shows the QR code and the link before a device is picked under Nearby. The ticket is handed to that device only, but somebody who saw the code or the link before that has it too, as for any transfer. The first one to accept gets it. This is so only for the first receiver: each one that is added has a ticket of its own, which is never shown and goes to that device only. Under Nearby a ticket that was handed to one device is not handed to another.
  - A trusted device can call itself anything, also like another one. When its name is not the stored one, the sender is asked before the ticket goes, and the receiver sees the stored name.
  - When no secret fits, the code is asked again. Anybody can bring that about, with a device of the same name or with version 1, so a code that suddenly appears for a trusted device must be compared as carefully as the first time.
  - No lasting identity is announced: the key and the id are new each time, and a proof is different in every session and is sent only inside the encrypted connection. A stranger, also one that is picked from the list, cannot tell a device again or see how many it trusts. A device that has the secret can tell the other one again when that one sends to it. The announced name is still visible to everybody, as before.
- An app received as an `.apk` or `.apks` file is only as trustworthy as its sender. srsendd does not install it and does not check what it does: the person installs it with the system, from the folder Download/srsendd.
- A relay cannot read what it carries, but it sees IP addresses, endpoint ids,
  times and byte counts. By default that is one of the two srsendd relays. n0
  is used only if the sender asks for it with `--relay n0`; a receiver then
  connects to the n0 relay the ticket names.
- A ticket names both srsendd relays. If the sender's relay dies, the sender
  moves to the other within about a minute, and the same ticket keeps working:
  `recv` goes on trying for about 90 seconds. A ticket
  made with `--relay <url>` or after a fallback to n0 names one relay, and loses its
  relayed path if that relay goes down.
