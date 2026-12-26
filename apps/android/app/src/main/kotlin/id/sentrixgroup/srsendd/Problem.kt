package id.sentrixgroup.srsendd

/** The problem screens. */
enum class Problem { Stopped, Expired, Full, Declined, Camera, NotFound, Cancelled, Damaged, Failed, BadLink, Busy, Released }

/**
 * Maps what the core reported to a screen. The core's words are English and
 * technical; the screen says it plainly and keeps those words behind "Detail".
 *
 * @param connected whether a connection to the other side was ever up
 */
fun problemFor(failure: Long, connected: Boolean, message: String?): Problem? {
    val text = message.orEmpty().lowercase()
    return when (failure) {
        Native.DECLINED -> Problem.Declined
        Native.CANCELLED -> Problem.Cancelled
        Native.BUSY -> Problem.Busy
        Native.RELEASED_FAILURE -> Problem.Released
        // The person stopped it: no screen, back to the start.
        Native.STOPPED -> null
        Native.VERIFY -> Problem.Damaged
        Native.FAILURE ->
            when {
                "no space left" in text || "os error 28" in text || "disk quota" in text -> Problem.Full
                "not a srsendd ticket" in text -> Problem.BadLink
                else -> Problem.Failed
            }
        Native.LOST ->
            when {
                connected -> Problem.Failed
                "did not answer" in text || "timed out" in text -> Problem.NotFound
                else -> Problem.Expired
            }
        else -> Problem.Failed
    }
}

/** The screen for a failed [Session]: a receive the person stopped gets one that offers to continue. */
fun problemKind(s: Session): Problem? =
    if (!s.sending && s.accepted && s.failure == Native.STOPPED && !s.declinedHere) {
        Problem.Stopped
    } else {
        problemFor(s.failure, s.connected, s.message)
    }
