package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.semantics.getOrNull
import androidx.test.rule.GrantPermissionRule
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** Settings and History as a person uses them. */
class SettingsTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    private fun entry(id: Long, name: String, outcome: Outcome = Outcome.Done) =
        HistoryEntry(id, true, listOf(name), 1, 1000, System.currentTimeMillis(), outcome, false, emptyList())

    @Before
    fun clean() {
        compose.runOnUiThread {
            // The earlier tests of this process may have left a transfer on the screen.
            Transfers.clear()
            Transfers.clearPicks()
            History.clear()
            Prefs.chooseHistory(true)
        }
        compose.waitForIdle()
    }

    @After
    fun restore() {
        compose.runOnUiThread {
            History.clear()
            Prefs.chooseHistory(true)
            Prefs.chooseLanguage("")
        }
    }

    private fun openSettings() {
        compose.onNodeWithTag("tab-settings").performClick()
        compose.onNodeWithTag("set-history").assertIsDisplayed()
    }

    @Test
    fun theThreeTabsAreThere() {
        compose.onNodeWithTag("tab-send").assertIsDisplayed()
        compose.onNodeWithTag("tab-receive").assertIsDisplayed()
        compose.onNodeWithTag("tab-settings").assertIsDisplayed()
        openSettings()
        compose.onNodeWithTag("set-notifications").assertIsDisplayed()
        compose.onNodeWithTag("set-location").assertIsDisplayed()
        // The About group is below the fold on a small screen.
        for (tag in listOf("about-title", "about-text", "set-website", "set-source", "set-problem", "set-privacy", "set-licenses", "version", "made-by")) {
            compose.onNodeWithTag(tag).assertExists()
        }
    }

    @Test
    fun theAppShowsOneVersionAndTheCredit() {
        openSettings()
        val version = compose.onNodeWithTag("version").performScrollTo().fetchSemanticsNode().config
            .getOrNull(androidx.compose.ui.semantics.SemanticsProperties.Text)?.joinToString("").orEmpty()
        assertTrue("one version, no second one in brackets: $version", Regex("""\d+\.\d+\.\d+""").matches(version.trim()))
        compose.onNodeWithTag("made-by").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun theLicenceListOpensAndHasTheRustCratesAndTheFont() {
        openSettings()
        compose.onNodeWithTag("set-licenses").performScrollTo().performClick()
        compose.waitForIdle()
        compose.onNodeWithTag("licenses").assertExists()
        // By line: the file is large and an API 29 emulator's heap is 16 MB, which the
        // screen itself already uses part of.
        val wanted = mutableSetOf("iroh ", "tokio ", "SIL Open Font License")
        context().assets.open("open-source-licenses.txt").bufferedReader().useLines { lines ->
            lines.forEach { line -> wanted.removeAll { line.contains(it) } }
        }
        assertTrue("not found: $wanted", wanted.isEmpty())
    }

    private fun context() = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun historyIsEmptyThenListsAndDeletes() {
        compose.onNodeWithTag("history-button").performClick()
        compose.onNodeWithTag("history-empty").assertIsDisplayed()
        compose.runOnUiThread {
            History.add(entry(1, "one.jpg"))
            History.add(entry(2, "two.jpg", Outcome.Cancelled))
        }
        compose.onNodeWithTag("history-note").assertIsDisplayed()
        assertEquals(2, compose.onAllNodesWithTag("history-entry").fetchSemanticsNodes().size)
        compose.onAllNodesWithTag("history-delete")[0].performClick()
        assertEquals(1, compose.onAllNodesWithTag("history-entry").fetchSemanticsNodes().size)
        assertEquals(1, History.entries.size)
    }

    @Test
    fun deleteAllAsksFirstAndKeepsTheFilesAlone() {
        compose.runOnUiThread { History.add(entry(1, "one.jpg")) }
        compose.onNodeWithTag("history-button").performClick()
        compose.onNodeWithTag("history-clear-all").performClick()
        compose.onNodeWithTag("history-keep").performClick()
        assertEquals("cancelling keeps it", 1, History.entries.size)
        compose.onNodeWithTag("history-clear-all").performClick()
        compose.onNodeWithTag("history-confirm-clear").performClick()
        assertTrue(History.entries.isEmpty())
        compose.onNodeWithTag("history-empty").assertIsDisplayed()
    }

    @Test
    fun turningTheHistoryOffAsksWhetherToClearIt() {
        compose.runOnUiThread { History.add(entry(1, "one.jpg")) }
        openSettings()
        compose.onNodeWithTag("set-history").performClick()
        assertFalse(Prefs.keepHistory)
        compose.onNodeWithTag("history-off-keep").performClick()
        assertEquals("the existing history stays when the person says keep", 1, History.entries.size)
        // Off: nothing new is written.
        compose.runOnUiThread { History.add(entry(2, "two.jpg")) }
        assertEquals(1, History.entries.size)
        compose.onNodeWithTag("set-history").performClick()
        assertTrue(Prefs.keepHistory)
        compose.onNodeWithTag("set-history").performClick()
        compose.onNodeWithTag("history-off-clear").performClick()
        assertTrue(History.entries.isEmpty())
    }

    @Test
    fun theLanguageSwitchesTheWholeApp() {
        openSettings()
        compose.onNodeWithTag("set-language").performClick()
        compose.onNodeWithTag("lang-en").performClick()
        compose.waitForIdle()
        assertEquals("en", Prefs.language)
        compose.waitUntil(20_000) { compose.onAllNodes(hasText("Settings")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("tab-send").assertIsDisplayed()
        compose.onNodeWithTag("tab-settings").performClick()
        compose.onNodeWithTag("set-language").performClick()
        compose.onNodeWithTag("lang-id").performClick()
        compose.waitUntil(20_000) { compose.onAllNodes(hasText("Pengaturan")).fetchSemanticsNodes().isNotEmpty() }
        assertTrue(compose.onAllNodes(hasTestTag("tab-settings")).fetchSemanticsNodes().isNotEmpty())
    }
}
