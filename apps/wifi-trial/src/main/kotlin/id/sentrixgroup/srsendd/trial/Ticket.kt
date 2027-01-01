package id.sentrixgroup.srsendd.trial

import java.security.SecureRandom

fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

fun unhex(text: String): ByteArray? =
    if (text.length % 2 != 0 || !text.all { it in '0'..'9' || it in 'a'..'f' }) null else text.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

fun newToken() = ByteArray(16).also(SecureRandom()::nextBytes)

/** What the QR code holds. New for each run, and a secret: no toString. */
class Ticket(
    val name: String,
    val pass: String,
    val token: ByteArray,
    val rounds: Int,
    /** The channel of the group in MHz, so that the other phone looks only there. 0: not known. */
    val freq: Int = 0,
) {
    fun at(freq: Int) = Ticket(name, pass, token, rounds, freq)

    fun text() = listOf(HEAD, name, pass, token.hex(), rounds, freq).joinToString("|")

    companion object {
        private const val HEAD = "SRSTRIAL2"
        private const val LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789"
        private val NAME = Regex("DIRECT-[A-Za-z0-9]{2}-[A-Za-z0-9]{10}")
        private val PASS = Regex("[A-Za-z0-9]{24}")

        fun new(rounds: Int): Ticket {
            val random = SecureRandom()
            fun some(n: Int) = String(CharArray(n) { LETTERS[random.nextInt(LETTERS.length)] })
            return Ticket("DIRECT-${some(2)}-${some(10)}", some(24), newToken(), rounds)
        }

        /** Null when it is not a code of the trial. */
        fun parse(text: String): Ticket? {
            val parts = text.split("|")
            if (parts.size != 6 || parts[0] != HEAD || !NAME.matches(parts[1]) || !PASS.matches(parts[2])) return null
            val token = unhex(parts[3])?.takeIf { it.size == 16 } ?: return null
            val rounds = parts[4].toIntOrNull()?.takeIf { it in 1..Machine.MOST } ?: return null
            val freq = parts[5].toIntOrNull()?.takeIf { it == 0 || it in 2400..7200 } ?: return null
            return Ticket(parts[1], parts[2], token, rounds, freq)
        }
    }
}

/** A name from the air, for the list only: short and printable. */
fun shownName(raw: String?): String = raw.orEmpty().filter { it in ' '..'~' }.trim().take(30).ifEmpty { "Tanpa nama" }
