package id.sentrixgroup.srsendd

import java.security.SecureRandom

/** The name and the password of a group that two phones make for one transfer. Random, and a secret: no toString. */
class DirectGroup(
    val name: String,
    val pass: String,
    /** The channel in MHz, so that the other phone looks only there. 0: not known. */
    val freq: Int = 0,
) {
    fun at(freq: Int) = DirectGroup(name, pass, freq)

    companion object {
        private const val LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789"

        fun new(): DirectGroup {
            val random = SecureRandom()
            fun some(n: Int) = String(CharArray(n) { LETTERS[random.nextInt(LETTERS.length)] })
            return DirectGroup("DIRECT-${some(2)}-${some(10)}", some(24))
        }
    }
}

/**
 * What the QR code for two phones without a shared Wi-Fi holds: the group to
 * join and the ticket of the transfer. An srsendd that does not know it says
 * that it is another code: it does not begin like a ticket and is no link.
 */
class DirectCode(val group: DirectGroup, val ticket: String) {
    fun text() = listOf(HEAD, group.name, group.pass, group.freq, ticket).joinToString("|")

    companion object {
        private const val HEAD = "DIRECT1"
        private val NAME = Regex("DIRECT-[A-Za-z0-9]{2}-[A-Za-z0-9]{10}")
        private val PASS = Regex("[A-Za-z0-9]{24}")
        private val TICKET = Regex("srs[a-z0-9]{10,2000}")

        /** Null when it is not such a code. */
        fun parse(text: String): DirectCode? {
            val parts = text.trim().split("|")
            if (parts.size != 5 || parts[0] != HEAD || !NAME.matches(parts[1]) || !PASS.matches(parts[2]) || !TICKET.matches(parts[4])) return null
            val freq = parts[3].toIntOrNull()?.takeIf { it == 0 || it in 2400..7200 } ?: return null
            return DirectCode(DirectGroup(parts[1], parts[2], freq), parts[4])
        }
    }
}
