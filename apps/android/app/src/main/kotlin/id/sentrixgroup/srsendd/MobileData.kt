package id.sentrixgroup.srsendd

/**
 * When a transfer may not use mobile data without a yes (issue #109).
 *
 * The rule is about the phone's default network: it is the one data for the
 * internet would leave on. While that is mobile data and nobody said yes, the
 * engine keeps the transfer to the networks the phone is on itself, a Wi-Fi or
 * a hotspot, its own too: there it goes on and nobody is asked. The question
 * comes only when the other device is not there. A transfer that its person
 * started while the phone was on mobile data is theirs to pay for and is
 * never asked about.
 */
object MobileData {
    /**
     * True when the transfer must stay on the phone's own networks until the
     * person says yes: the default network is mobile data, nobody said yes
     * for this transfer, and data would move. That holds for a sender from
     * the moment it waits for a receiver, for a receiver from the moment its
     * offer was accepted.
     */
    fun mustAsk(cellular: Boolean, allowed: Boolean, sending: Boolean, accepted: Boolean, active: Boolean): Boolean =
        active && cellular && !allowed && (sending || accepted)

    /** What is still to move: the size the engine told, or the size of the offer before that. */
    fun left(total: Long, done: Long, offered: Long): Long = ((if (total > 0) total else offered) - done).coerceAtLeast(0)
}
