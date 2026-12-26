package id.sentrixgroup.srsendd

/**
 * When the app stops a transfer and asks before it uses mobile data (issue #109).
 *
 * The rule is about the phone's default network and nothing else: it is the
 * one the data would leave on. A transfer that its person started while the
 * phone was on mobile data is theirs to pay for and is never asked about; that
 * also covers the phone that is the hotspot for the other device.
 */
object MobileData {
    /**
     * True when the transfer must stop and the person be asked: the default
     * network is mobile data, nobody said yes for this transfer, and data
     * would move. A sender is held from the moment it waits for a receiver,
     * a receiver from the moment its offer was accepted.
     */
    fun mustAsk(cellular: Boolean, allowed: Boolean, sending: Boolean, accepted: Boolean, active: Boolean): Boolean =
        active && cellular && !allowed && (sending || accepted)

    /** What is still to move: the size the engine told, or the size of the offer before that. */
    fun left(total: Long, done: Long, offered: Long): Long = ((if (total > 0) total else offered) - done).coerceAtLeast(0)
}
