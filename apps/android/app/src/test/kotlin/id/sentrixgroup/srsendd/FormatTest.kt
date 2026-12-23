package id.sentrixgroup.srsendd

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FormatTest {
    private val id = Locale.forLanguageTag("id-ID")
    private val en = Locale.US

    @Test
    fun sizesUseDecimalUnitsAndTheLocalesComma() {
        assertEquals("14,2 MB", Format.bytes(14_200_000, id))
        assertEquals("14.2 MB", Format.bytes(14_200_000, en))
        assertEquals("999 B", Format.bytes(999, en))
        assertEquals("1 KB", Format.bytes(1_000, en))
        assertEquals("5.0 GB", Format.bytes(5_000_000_000, en))
        assertEquals("0 B", Format.bytes(-5, en))
    }

    @Test
    fun percentNeverPassesTheBytes() {
        assertEquals(0, Format.percent(10, 0))
        assertEquals(62, Format.percent(62, 100))
        assertEquals(100, Format.percent(500, 100))
        assertEquals(0, Format.percent(-5, 100))
    }

    @Test
    fun aBlockLightsOnlyWhenEarned() {
        assertEquals(0, Format.blocks(0))
        assertEquals(0, Format.blocks(4))
        assertEquals(1, Format.blocks(5))
        assertEquals(12, Format.blocks(62))
        assertEquals(20, Format.blocks(100))
        assertEquals(20, Format.blocks(250))
    }

    @Test
    fun timeLeftIsUnknownWithoutASpeed() {
        assertEquals(-1, Format.secondsLeft(1000, 0.0))
        assertEquals(10, Format.secondsLeft(1000, 100.0))
        assertEquals(11, Format.secondsLeft(1001, 100.0))
    }

    @Test
    fun speedIsSmoothed() {
        assertEquals(100.0, Format.smooth(0.0, 100.0), 0.0)
        assertEquals(150.0, Format.smooth(100.0, 300.0), 1e-9)
    }

    @Test
    fun peerTextShowsBidiAndControlCharacters() {
        val shown = Format.safe("invoice\u202Etxt.exe")
        assertTrue(shown, "\u202E" !in shown)
        assertTrue(shown, "<U+202E>" in shown)
        assertEquals("a<U+0000>b", Format.safe("a\u0000b"))
        assertEquals("<U+200B>x", Format.safe("\u200Bx"))
        assertEquals("<U+2028>", Format.safe("\u2028"))
        assertEquals("line\nbreak", Format.safe("line\nbreak"))
        assertEquals("ünï cödé 日本語 🙂", Format.safe("ünï cödé 日本語 🙂"))
    }

    @Test
    fun theAverageSpeedIsBytesOverTheWholeTimeAndZeroWhenItIsTooShort() {
        assertEquals(1_000_000L, Format.average(10_000_000, 10_000))
        assertEquals(0L, Format.average(10_000_000, 100))
        assertEquals(0L, Format.average(0, 10_000))
    }

    @Test
    fun aDurationIsSplitAndNeverShowsZeroSeconds() {
        assertEquals(Triple(0, 0, 1), Format.parts(10))
        assertEquals(Triple(0, 1, 5), Format.parts(65_000))
        assertEquals(Triple(1, 2, 3), Format.parts(3_723_000))
    }
}
