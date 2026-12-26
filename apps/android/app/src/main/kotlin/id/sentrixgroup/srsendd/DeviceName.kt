package id.sentrixgroup.srsendd

import android.os.Build

/**
 * What this phone calls itself to the other device. The default is the maker
 * and the model, which say nothing about the owner. The name the owner gave
 * the phone in the system settings is never read: it often holds their own
 * name.
 */
object DeviceName {
    /** The longest name, in characters. The same limit as in the engine. */
    const val MAX = 32

    /** The maker and the model, like "Google Pixel 8". A model that starts with the maker stands alone. */
    fun default(maker: String? = Build.MANUFACTURER, model: String? = Build.MODEL): String {
        val m = clean(maker.orEmpty()).orEmpty().replaceFirstChar { it.uppercase() }
        val t = clean(model.orEmpty()).orEmpty()
        val both = when {
            t.isEmpty() -> m
            m.isEmpty() || t.startsWith(m, ignoreCase = true) -> t
            else -> "$m $t"
        }
        return clean(both) ?: "Android"
    }

    /**
     * [text] as a name: one line, no control, direction or zero width characters, single
     * spaces, at most [MAX] characters. Null when nothing is left. The engine
     * does the same to what it sends and to what it gets.
     */
    fun clean(text: String): String? {
        val kept = StringBuilder()
        var i = 0
        while (i < text.length) {
            val c = text.codePointAt(i)
            i += Character.charCount(c)
            when {
                Character.isWhitespace(c) || Character.isSpaceChar(c) -> kept.append(' ')
                Character.isISOControl(c) || direction(c) || unseen(c) -> {}
                else -> kept.appendCodePoint(c)
            }
        }
        val words = kept.split(' ').filter { it.isNotEmpty() }.joinToString(" ")
        val count = words.codePointCount(0, words.length)
        val cut = if (count > MAX) words.substring(0, words.offsetByCodePoints(0, MAX)) else words
        return cut.trimEnd().ifEmpty { null }
    }

    /** Characters that take no room on the screen: a name made of them would look like no name. */
    private fun unseen(c: Int) = c == 0x00AD || c in 0x200B..0x200D || c == 0x2060 || c == 0xFEFF

    private fun direction(c: Int) = c == 0x061C || c == 0x200E || c == 0x200F || c in 0x202A..0x202E || c in 0x2066..0x2069
}
