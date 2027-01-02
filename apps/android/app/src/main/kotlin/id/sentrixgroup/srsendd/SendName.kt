package id.sentrixgroup.srsendd

import java.text.Normalizer

/**
 * The name a file is sent under. The engine refuses a name that some system
 * could not store (crates/srsendd-proto/src/name.rs), and one refused name
 * fails the whole send. Android allows most of them, so what is refused is
 * replaced here. The file itself is never renamed.
 */
object SendName {
    /** The longest name in bytes, with room left for a number such as " (12)". */
    private const val LONGEST = 240

    private val DEVICES = setOf("CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$")

    private fun direction(c: Char) = c == '\u061c' || c == '\u200e' || c == '\u200f' || c in '\u202a'..'\u202e' || c in '\u2066'..'\u2069'

    private fun reserved(name: String): Boolean {
        val stem = name.substringBefore('.').trimEnd(' ').uppercase(java.util.Locale.ROOT)
        if (stem in DEVICES) return true
        return stem.length == 4 && (stem.startsWith("COM") || stem.startsWith("LPT")) && (stem[3] in '0'..'9' || stem[3] in "¹²³")
    }

    /** [name] cut to [LONGEST] bytes, keeping what follows its last dot. */
    private fun cut(name: String): String {
        if (name.toByteArray().size <= LONGEST) return name
        val dot = name.lastIndexOf('.')
        val end = if (dot > 0 && name.length - dot <= 10) name.substring(dot) else ""
        var stem = name.substring(0, name.length - end.length)
        val room = LONGEST - end.toByteArray().size
        while (stem.toByteArray().size > room) {
            stem = stem.dropLast(if (stem.length > 1 && stem.last().isLowSurrogate()) 2 else 1)
        }
        return stem + end
    }

    /** One name, of a file or of a folder: never a path, so a slash in it is replaced too. */
    fun clean(name: String): String {
        var out = Normalizer.normalize(name, Normalizer.Form.NFC)
            .map { if (it.isISOControl() || direction(it) || it in "/\\:<>\"|?*") '_' else it }.joinToString("")
        out = cut(out)
        if (out.isEmpty()) return "file"
        if (out.endsWith('.') || out.endsWith(' ')) out = out.dropLast(1) + "_"
        if (reserved(out)) out = "_$out"
        if (out.lowercase(java.util.Locale.ROOT).endsWith(Storage.PART_SUFFIX)) out += "_"
        return out
    }
}
