package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QrCodeTest {
    /** Renders modules as a camera would see them: dark on light, with a quiet zone. */
    private fun frame(modules: Array<BooleanArray>, scale: Int, quiet: Int = 4): Triple<ByteArray, Int, Int> {
        val side = (modules.size + 2 * quiet) * scale
        val pixels = ByteArray(side * side) { 0xFF.toByte() }
        for (y in modules.indices) for (x in modules.indices) {
            if (!modules[y][x]) continue
            for (dy in 0 until scale) for (dx in 0 until scale) {
                pixels[((y + quiet) * scale + dy) * side + (x + quiet) * scale + dx] = 0
            }
        }
        return Triple(pixels, side, side)
    }

    @Test
    fun aLinkSurvivesDrawingAndReading() {
        val link = "https://srsendd.sentrixgroup.id/r/#srs1endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(8)
        val (pixels, w, h) = frame(QrCode.modules(link), 4)
        assertEquals(link, QrCode.decode(pixels, w, h))
        assertEquals(link, Transfers.link(Transfers.ticketIn(QrCode.decode(pixels, w, h)!!)!!))
    }

    @Test
    fun aBlankFrameHasNoCode() {
        assertNull(QrCode.decode(ByteArray(200 * 200) { 0x80.toByte() }, 200, 200))
    }
}
