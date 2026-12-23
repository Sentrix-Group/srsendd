package id.sentrixgroup.srsendd

import java.util.Locale

/** Sizes and times as people read them. No Android classes, so it is unit tested. */
object Format {
    /** "14,2 MB": decimal units like Android's own file sizes, one decimal from MB up. */
    fun bytes(n: Long, locale: Locale = Locale.getDefault()): String {
        val units = arrayOf("B", "KB", "MB", "GB", "TB")
        var value = n.coerceAtLeast(0).toDouble()
        var unit = 0
        while (value >= 1000 && unit < units.size - 1) {
            value /= 1000
            unit++
        }
        return when (unit) {
            0, 1 -> String.format(locale, "%d %s", value.toLong(), units[unit])
            else -> String.format(locale, "%.1f %s", value, units[unit])
        }
    }

    /** Percent done, 0 to 100, never more than the bytes say. */
    fun percent(done: Long, total: Long): Int =
        if (total <= 0) 0 else (done.coerceIn(0, total) * 100 / total).toInt()

    /** Lit blocks of 20 for a percent: a block lights only when it is fully earned. */
    fun blocks(percent: Int): Int = (percent.coerceIn(0, 100) / 5)

    /** Smooths the speed: the new sample counts a quarter. */
    fun smooth(previous: Double, sample: Double): Double =
        if (previous <= 0.0) sample else previous * 0.75 + sample * 0.25

    /** Seconds left at this speed, or -1 when it is not known. */
    fun secondsLeft(remaining: Long, speed: Double): Long =
        if (speed < 1.0 || remaining < 0) -1 else Math.ceil(remaining / speed).toLong()

    /** The average speed in bytes per second over the whole transfer, 0 when the time is too short to say. */
    fun average(bytes: Long, millis: Long): Long = if (millis < 500 || bytes <= 0) 0 else bytes * 1000 / millis

    /** How long a transfer took, split into hours, minutes and seconds (rounded to a second, never zero). */
    fun parts(millis: Long): Triple<Int, Int, Int> {
        val seconds = ((millis + 500) / 1000).coerceAtLeast(1)
        return Triple((seconds / 3600).toInt(), ((seconds % 3600) / 60).toInt(), (seconds % 60).toInt())
    }

    /** Text of a peer or a path with direction and control characters made visible. */
    fun safe(text: String): String = buildString {
        var i = 0
        while (i < text.length) {
            val cp = text.codePointAt(i)
            i += Character.charCount(cp)
            val type = Character.getType(cp)
            val bad = cp != '\n'.code && (
                Character.isISOControl(cp) ||
                    type == Character.FORMAT.toInt() ||
                    type == Character.LINE_SEPARATOR.toInt() ||
                    type == Character.PARAGRAPH_SEPARATOR.toInt() ||
                    type == Character.PRIVATE_USE.toInt() ||
                    type == Character.UNASSIGNED.toInt() ||
                    type == Character.SURROGATE.toInt()
                )
            if (bad) append("<U+%04X>".format(cp)) else appendCodePoint(cp)
        }
    }
}
