package id.sentrixgroup.srsendd

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The history list, the question of the X, the Details page and the file list, in both languages and with large text. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class HistoryPageTest {
    @get:Rule val compose = createComposeRule()

    private val english = InstrumentationRegistry.getInstrumentation().targetContext
    private val indonesian = english.createConfigurationContext(
        android.content.res.Configuration(english.resources.configuration).apply { setLocale(java.util.Locale("id")) },
    )
    private val shown = androidx.compose.runtime.mutableStateOf<@Composable () -> Unit>({})
    private val strings = androidx.compose.runtime.mutableStateOf(english)
    private val fontScale = androidx.compose.runtime.mutableStateOf(1f)

    private val now = 1_800_000_000_000L
    private val day = 86_400_000L
    private val long = "A very long name of a holiday video that does not fit in one line at all.mp4"
    private val entries = listOf(
        // 16 files, of which the history kept five names.
        HistoryEntry(5, true, listOf(long, "b.jpg", "c.jpg", "d.jpg", "e.jpg"), 16, 68_400_000, now - 60_000, Outcome.Done, false, emptyList()),
        HistoryEntry(4, false, listOf("photos"), 12, 8_400_000, now - 120_000, Outcome.Cancelled, false, listOf("photos")),
        HistoryEntry(3, false, emptyList(), 1, 21, now - day, Outcome.Done, true, emptyList()),
        HistoryEntry(2, true, listOf("Satya.apk", "x", "y"), 3, 9_000_000, now - 9 * day, Outcome.Failed, false, emptyList()),
    )

    private fun start() = compose.setContent {
        CompositionLocalProvider(LocalContext provides strings.value, LocalDensity provides Density(LocalDensity.current.density, fontScale.value)) {
            Box(Modifier.size(320.dp, 560.dp)) { shown.value() }
        }
    }

    private fun texts(tag: String) = compose.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().map {
        it.config[SemanticsProperties.Text].first().text
    }

    /** Every language with normal and with large text. */
    private fun everywhere(check: (android.content.Context) -> Unit) {
        for (language in listOf(english, indonesian)) {
            for (scale in listOf(1f, 2f)) {
                strings.value = language
                fontScale.value = scale
                compose.waitForIdle()
                check(language)
            }
        }
    }

    @Test
    fun theListIsGroupedByDayAndCountsTheFiles() {
        shown.value = { HistoryScreen(entries, {}, {}, {}, {}, now) }
        start()
        everywhere { s ->
            val days = texts("history-day")
            assertEquals(3, days.size)
            assertEquals(listOf(s.getString(R.string.history_today), s.getString(R.string.history_yesterday)), days.take(2))
            // A name alone for one folder, "Text" for a text, and the real number of files after a name.
            assertEquals(listOf(long, "photos", s.getString(R.string.history_text), "Satya.apk"), texts("history-name"))
            assertEquals(listOf(" " + s.getString(R.string.history_more, 15), " " + s.getString(R.string.history_more, 2)), texts("history-more"))
            assertTrue(texts("history-meta")[0].startsWith(s.resources.getQuantityString(R.plurals.files, 16, 16)))
            // The long name gives way: how many more there are is whole and on the screen.
            val more = compose.onAllNodesWithTag("history-more", useUnmergedTree = true)[0]
            more.assertIsDisplayed()
            val x = compose.onAllNodesWithTag("history-delete")[0].fetchSemanticsNode().boundsInRoot
            assertTrue(more.fetchSemanticsNode().boundsInRoot.right <= x.left)
            assertTrue("room for a finger", x.width >= 48f * compose.density.density)
        }
        strings.value = english
        compose.waitForIdle()
        assertEquals(" +15 more", texts("history-more")[0])
        strings.value = indonesian
        compose.waitForIdle()
        assertEquals(listOf("Hari ini", "Kemarin"), texts("history-day").take(2))
        assertEquals(" +2 lagi", texts("history-more")[1])
    }

    @Test
    fun aTapOpensTheEntryAndTheXOnlyAsks() {
        val opened = ArrayList<Long>()
        val asked = ArrayList<Long>()
        shown.value = { HistoryScreen(entries, {}, { opened += it.id }, { asked += it.id }, {}, now) }
        start()
        compose.onAllNodesWithTag("history-name", useUnmergedTree = true)[1].performClick()
        compose.onAllNodesWithTag("history-delete")[0].performClick()
        assertEquals(listOf(4L) to listOf(5L), opened to asked)
    }

    @Test
    fun theQuestionNamesTheEntryAndSaysTheFilesStay() {
        var yes = 0
        var no = 0
        shown.value = { DeleteEntryDialog(entries[3], { yes++ }, { no++ }) }
        start()
        // A dialog is a window of its own and speaks the language of the app: here English.
        val s = english
        for (scale in listOf(1f, 2f)) {
            fontScale.value = scale
            compose.waitForIdle()
            compose.onNodeWithText(s.getString(R.string.history_delete_question)).assertExists()
            compose.onNodeWithTag("history-delete-name").assertTextEquals("Satya.apk " + s.getString(R.string.history_more, 2))
            compose.onNodeWithText(s.getString(R.string.history_delete_note)).assertExists()
            compose.onNodeWithTag("history-delete-no").assertExists()
            compose.onNodeWithTag("history-delete-yes").assertExists()
        }
        assertEquals("Hapus dari riwayat?", indonesian.getString(R.string.history_delete_question))
        assertEquals("Filenya tidak ikut dihapus.", indonesian.getString(R.string.history_delete_note))
        assertEquals(listOf("Tidak", "Ya"), listOf(R.string.history_delete_no, R.string.history_delete_yes).map(indonesian::getString))
        compose.onNodeWithTag("history-delete-no").performClick()
        assertEquals(0 to 1, yes to no)
        compose.onNodeWithTag("history-delete-yes").performClick()
        assertEquals(1 to 1, yes to no)
    }

    @Test
    fun withLargeTextAFactHasItsValueBelowItsLabel() {
        shown.value = { 
            val entry = HistoryEntry(9, false, listOf("a.txt"), 1, 3, now, Outcome.Done, false, listOf("a.txt"), "Budi", Session.Route.WiFi, 1_000, emptyList())
            HistoryDetailsScreen(entry, listOf("Perangkat lain" to "Google Pixel 8"), {}, null, null)
        }
        start()
        fun top(text: String) = compose.onNodeWithText(text, useUnmergedTree = true).fetchSemanticsNode().positionInRoot.y
        fontScale.value = 1f
        compose.waitForIdle()
        assertEquals("beside it", top("Perangkat lain"), top("Google Pixel 8"))
        fontScale.value = 2f
        compose.waitForIdle()
        assertTrue("below it", top("Google Pixel 8") > top("Perangkat lain"))
    }

    @Test
    fun detailsShowTheFactsAndEveryFileThatWasKept() {
        val files = List(History.LIST) { Listed("trip/IMG_$it.jpg", 1_000_000L + it) }
        val full = HistoryEntry(9, false, listOf("trip"), 250, 250_000_000, now, Outcome.Done, false, listOf("trip"), "Budi", Session.Route.WiFi, 61_000, files)
        val tapped = ArrayList<String>()
        var folder = 0
        shown.value = {
            HistoryDetailsScreen(full, listOf("Size" to "250 MB", "Via" to "direct"), {}, { tapped += it.name }, { folder++ })
        }
        start()
        everywhere { s ->
            compose.onNodeWithTag("details-name").assertTextEquals("trip")
            compose.onNodeWithTag("details-what").assertTextEquals(s.getString(R.string.history_received))
            compose.onAllNodesWithTag("fact").assertCountEquals(2)
            compose.onAllNodesWithTag("file-row").assertCountEquals(200)
            compose.onNodeWithTag("file-more").performScrollTo().assertTextEquals(s.getString(R.string.files_more, 50))
            compose.onNodeWithTag("details-open-folder").assertIsDisplayed()
        }
        assertEquals("and 50 more", english.getString(R.string.files_more, 50))
        assertEquals("dan 50 lagi", indonesian.getString(R.string.files_more, 50))
        compose.onAllNodesWithTag("file-row")[1].performScrollTo().performClick()
        compose.onNodeWithTag("details-open-folder").performClick()
        assertEquals(listOf("trip/IMG_1.jpg") to 1, tapped to folder)
    }

    /** One received file opens with a button. An app and several files have only the folder. */
    @Test
    fun oneReceivedFileHasAButtonToOpenIt() {
        fun entry(vararg names: String) =
            HistoryEntry(9, false, names.toList(), names.size, 10, now, Outcome.Done, false, names.toList(), "Budi", Session.Route.WiFi, 1_000, names.map { Listed(it, 10) })
        val tapped = ArrayList<String>()
        var folder = 0
        fun show(e: HistoryEntry) {
            shown.value = { HistoryDetailsScreen(e, listOf("Size" to "10 B"), {}, { tapped += it.name }, { folder++ }) }
        }
        show(entry("ocean.mp4"))
        start()
        compose.onNodeWithTag("details-open-file").assertIsDisplayed().performClick()
        compose.onNodeWithTag("details-open-folder").assertIsDisplayed().performClick()
        assertEquals(listOf("ocean.mp4") to 1, tapped to folder)
        for (other in listOf(entry("game.apk"), entry("a.jpg", "b.jpg"))) {
            show(other)
            compose.waitForIdle()
            compose.onAllNodesWithTag("details-open-file").assertCountEquals(0)
            compose.onNodeWithTag("details-open-folder").assertIsDisplayed()
        }
    }

    @Test
    fun anOldEntryATextAndASentOneLeaveOutWhatTheyDoNotHave() {
        val old = HistoryEntry(1, true, listOf("old.jpg"), 1, 10, now, Outcome.Done, false, emptyList())
        shown.value = { HistoryDetailsScreen(old, listOf("Size" to "10 B"), {}, null, null) }
        start()
        compose.onNodeWithTag("details-name").assertTextEquals("old.jpg")
        compose.onAllNodesWithTag("file-list").assertCountEquals(0)
        compose.onAllNodesWithTag("details-open-folder").assertCountEquals(0)
        // A text: that it was one, never what it said.
        shown.value = { HistoryDetailsScreen(entries[2], emptyList(), {}, null, null) }
        compose.onNodeWithTag("details-name").assertTextEquals(english.getString(R.string.history_text))
        compose.onAllNodesWithTag("file-row").assertCountEquals(0)
    }

    @Test
    fun afterReceivingSeveralFilesTheDoneScreenListsThemToOpen() {
        val files = listOf(Listed("a.jpg", 1_000), Listed("docs/b.pdf", 2_000_000), Listed("c.mp4", 3_000_000_000))
        val tapped = ArrayList<String>()
        val count = androidx.compose.runtime.mutableStateOf(3)
        shown.value = {
            DoneScreen(true, count.value, listOf("Size" to "3 GB"), null, true, {}, {}, {}, files = files.take(count.value), onOpenFile = { tapped += it.name })
        }
        start()
        everywhere {
            compose.onAllNodesWithTag("file-row").assertCountEquals(3)
            compose.onNodeWithText("docs/b.pdf").performScrollTo().assertIsDisplayed()
        }
        compose.onNodeWithText("docs/b.pdf").performScrollTo().performClick()
        assertEquals(listOf("docs/b.pdf"), tapped)
        // One file has the button "Open file" and no list.
        count.value = 1
        compose.waitForIdle()
        compose.onAllNodesWithTag("file-row").assertCountEquals(0)
    }
}
