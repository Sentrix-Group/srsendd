package id.sentrixgroup.srsendd

import android.content.res.Configuration
import androidx.test.platform.app.InstrumentationRegistry
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

/** What the library warns about is shown in the app's own words, never in the English of the command line. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class WarningWordsTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val indonesian = context.createConfigurationContext(
        Configuration(context.resources.configuration).apply { setLocale(Locale.forLanguageTag("id")) },
    )

    // As the library sends it for a hotspot without internet.
    private val raw = "the srsendd relays did not answer: only direct connections work (--relay n0 also allows n0's public relays)"

    @Test
    fun theLogInIndonesianHasNoOptionAndNoEnglishLineOfTheLibrary() {
        val s = Session(sending = true)
        // Every warning the library has, and one this app does not know yet.
        for (what in 0L..6L) s.apply(Native.WARNING, raw, null, what, 0)
        val shown = s.log.filterIsInstance<Entry.Warning>().mapNotNull { w -> warningText(w.what)?.let { w.what to it } }
        assertEquals(listOf(1, 2, 3, 4, 5), shown.map { it.first })
        for ((what, id) in shown) {
            val line = indonesian.getString(id)
            assertFalse("$what: $line", line.contains("--"))
            assertNotEquals("$what", raw, line)
            assertNotEquals("$what is not translated", context.getString(id), line)
        }
        assertEquals("Tanpa internet: hanya koneksi langsung", indonesian.getString(shown.first().second))
        assertEquals("No internet: direct connection only", context.getString(shown.first().second))
        // One without words is left out, not shown raw.
        assertNull(warningText(0))
        assertNull(warningText(6))
    }
}
