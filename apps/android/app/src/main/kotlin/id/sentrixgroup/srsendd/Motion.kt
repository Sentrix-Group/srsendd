package id.sentrixgroup.srsendd

import kotlin.math.PI
import kotlin.math.sin

/** Where the moving pictures are at a moment. Plain numbers in dp, no Compose here. */
object Motion {
    /** One round of the waiting parcel, in milliseconds. */
    const val HOP_MILLIS = 2600

    /** The Done picture: the parcel shakes until the box opens, then the check comes out. */
    const val OPEN_MILLIS = 500f
    const val DONE_MILLIS = 1100f

    /** How far the check rises, how far it goes too high, and when it is at its highest. */
    private const val RISE = 63f
    private const val OVER = 8f
    private const val TOP_MILLIS = 880f

    /** Still, a hop of 14 dp, a small one of 5 dp, still again: the share of the round and the height. */
    private val hop = listOf(0f to 0f, 0.60f to 0f, 0.70f to 14f, 0.80f to 0f, 0.86f to 5f, 0.92f to 0f, 1f to 0f)

    /** How high the waiting parcel is above its place at [lap] of a round, 0 to 1. */
    fun hopLift(lap: Float): Float {
        val at = lap.coerceIn(0f, 1f)
        for (i in 1 until hop.size) {
            val (from, low) = hop[i - 1]
            val (to, high) = hop[i]
            if (at <= to) return low + (high - low) * (at - from) / (to - from)
        }
        return 0f
    }

    /** How far the closed parcel is to the right of its place while it shakes: 4 dp each way, three times. */
    fun shake(millis: Float): Float =
        if (millis <= 0f || millis >= OPEN_MILLIS) 0f else (4.0 * sin(2.0 * PI * 3.0 * millis / OPEN_MILLIS)).toFloat()

    /** How far the check is below its place: 63 dp at the start, 8 dp above at its highest, then at rest. */
    fun checkDrop(millis: Float): Float = when {
        millis <= OPEN_MILLIS -> RISE
        millis < TOP_MILLIS -> RISE - (RISE + OVER) * (millis - OPEN_MILLIS) / (TOP_MILLIS - OPEN_MILLIS)
        millis < DONE_MILLIS -> -OVER * (DONE_MILLIS - millis) / (DONE_MILLIS - TOP_MILLIS)
        else -> 0f
    }
}
