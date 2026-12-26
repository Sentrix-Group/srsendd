package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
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

    /** "Send feedback" asks how, and does nothing until the person chooses. */
    @Test
    fun sendFeedbackOffersEmailAndGitHub() {
        openSettings()
        compose.onNodeWithTag("set-feedback").performScrollTo().performClick()
        compose.onNodeWithTag("feedback-email").assertIsDisplayed()
        compose.onNodeWithTag("feedback-github").assertIsDisplayed()
        assertEquals(0, compose.onAllNodesWithTag("no-mail-dialog").fetchSemanticsNodes().size)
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
        for (tag in listOf("about-title", "about-text", "set-website", "set-source", "set-feedback", "set-privacy", "set-licenses", "version", "made-by")) {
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

    /** Waits for what is read off the main thread: the list, then a text. */
    private fun waitFor(what: String, found: () -> Boolean) {
        try {
            compose.waitUntil(20_000) { found() }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            throw AssertionError("not there after 20 s: $what", e)
        }
    }

    private fun rows(name: String) = compose.onAllNodes(hasTestTag("licence-row") and hasText(name)).fetchSemanticsNodes().size

    private fun lineWith(text: String) =
        compose.onAllNodes(hasTestTag("licence-line") and hasText(text, substring = true, ignoreCase = true)).fetchSemanticsNodes().isNotEmpty()

    @Test
    fun theLicenceListSearchesOpensATextAndHasTheFont() {
        openSettings()
        compose.onNodeWithTag("set-licenses").performScrollTo().performClick()
        waitFor("the list of packages") { compose.onAllNodesWithTag("licence-row").fetchSemanticsNodes().isNotEmpty() }

        // A Rust crate: search it, open it, read its licence text.
        compose.onNodeWithTag("licence-search").performTextInput("iroh")
        waitFor("the row of iroh alone at the top") { rows("iroh") == 1 && rows("JetBrains Mono (font)") == 0 }
        compose.onNode(hasTestTag("licence-row") and hasText("iroh")).performClick()
        waitFor("the licence text of iroh") { lineWith("license") }
        compose.onNodeWithTag("licence-name").assertIsDisplayed()

        // Back from a text is the list, with the search as it was.
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        waitFor("the list again, still searching iroh") { rows("iroh") == 1 && rows("JetBrains Mono (font)") == 0 }

        // The font is in the same list, with its own text.
        compose.onNodeWithTag("licence-search").performTextReplacement("jetbrains")
        waitFor("the row of the font") { rows("JetBrains Mono (font)") == 1 }
        compose.onNode(hasTestTag("licence-row") and hasText("JetBrains Mono (font)")).performClick()
        waitFor("the licence text of the font") { lineWith("SIL Open Font License") }

        // Back twice: the list, then Settings.
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        waitFor("the list again") { compose.onAllNodesWithTag("licence-search").fetchSemanticsNodes().isNotEmpty() }
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        waitFor("Settings") { compose.onAllNodesWithTag("set-licenses").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun aSearchThatMatchesNoPackageSaysSo() {
        openSettings()
        compose.onNodeWithTag("set-licenses").performScrollTo().performClick()
        waitFor("the list of packages") { compose.onAllNodesWithTag("licence-row").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("licence-search").performTextInput("no such package")
        waitFor("the line that nothing matches") { compose.onAllNodesWithTag("licence-none").fetchSemanticsNodes().isNotEmpty() }
        assertEquals(0, compose.onAllNodesWithTag("licence-row").fetchSemanticsNodes().size)
    }

    /** Every text the index names is in the app, and the Android libraries and the font are listed. */
    @Test
    fun theLicenceIndexNamesOnlyTextsThatAreThere() {
        val assets = context().assets
        val packages = readLicenceIndex(assets.open("licenses/index.json").bufferedReader().use { it.readText() })
        val texts = assets.list("licenses/texts").orEmpty().toSet()
        for (p in packages) assertTrue("${p.name}: ${p.text}", p.text.isEmpty() || p.text in texts)
        assertEquals("a text nobody uses", texts, packages.map { it.text }.filter { it.isNotEmpty() }.toSet())
        for (name in listOf("srsendd", "JetBrains Mono (font)", "Jetpack Compose", "ZXing core", "iroh", "tokio")) {
            assertTrue(name, packages.any { it.name == name })
        }
        val tokio = packages.first { it.name == "tokio" }
        assertTrue(assets.open("licenses/texts/" + tokio.text).bufferedReader().use { it.readText() }.contains("Permission is hereby granted"))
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
