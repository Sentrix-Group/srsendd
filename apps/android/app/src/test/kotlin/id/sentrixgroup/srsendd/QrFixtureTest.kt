package id.sentrixgroup.srsendd

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test

/**
 * The QR code `srsendd send` draws in a terminal, as printed (crates/srsendd/tests/fixtures,
 * written and checked by the CLI's own test), read by the app's scanner code.
 * Light is the glyph and dark is the terminal's background, as the CLI draws it without colour.
 */
class QrFixtureTest {
    private fun fixtureFile(name: String): File =
        listOf("../../crates/srsendd/tests/fixtures/$name", "../../../crates/srsendd/tests/fixtures/$name")
            .map { File(it) }.first { it.exists() }

    private val ticket = fixtureFile("qr-ticket.ticket").readText().trim()

    private fun fixture(): List<String> = fixtureFile("qr-ticket.txt").readLines().filter { it.isNotEmpty() }

    private fun luminance(lines: List<String>, scale: Int): Triple<ByteArray, Int, Int> {
        val cols = lines.first().length
        val width = cols * scale
        val height = lines.size * 2 * scale
        val pixels = ByteArray(width * height) { 0xFF.toByte() }
        for ((row, line) in lines.withIndex()) {
            for ((x, c) in line.withIndex()) {
                val (top, bottom) = when (c) {
                    '\u2588' -> false to false
                    '\u2580' -> false to true
                    '\u2584' -> true to false
                    ' ' -> true to true
                    else -> error("unexpected $c")
                }
                for ((half, dark) in listOf(0 to top, 1 to bottom)) {
                    if (!dark) continue
                    for (py in 0 until scale) for (px in 0 until scale) {
                        pixels[((row * 2 + half) * scale + py) * width + x * scale + px] = 0
                    }
                }
            }
        }
        return Triple(pixels, width, height)
    }

    @Test
    fun theAppReadsTheCodeTheTerminalDraws() {
        val (pixels, width, height) = luminance(fixture(), 6)
        val text = QrCode.decode(pixels, width, height)
        assertNotNull("the scanner finds the code", text)
        assertEquals(ticket, text)
        assertEquals(ticket, Transfers.ticketIn(text!!))
    }
}
