package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.performTextClearance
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
import org.junit.runner.RunWith

/** Settings and History as a person uses them. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class SettingsTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    // The v2 rule: what the licence pages read in the background is shown from the main thread, as in the app.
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
            Prefs.chooseSounds(true)
        }
        compose.waitForIdle()
    }

    @After
    fun restore() {
        compose.runOnUiThread {
            History.clear()
            Prefs.chooseHistory(true)
            Prefs.chooseLanguage("")
            Prefs.chooseDeviceName("")
            Prefs.chooseSounds(true)
            Prefs.chooseDayFolders(true)
        }
    }

    /** The name the other side sees: the maker and the model until the person types one, and again when they empty it. */
    @Test
    fun theDeviceNameCanBeChangedAndGoesBackToTheDefault() {
        compose.runOnUiThread { Prefs.chooseDeviceName("") }
        val default = DeviceName.default()
        openSettings()
        compose.onNodeWithTag("device-name-value", useUnmergedTree = true).assertTextEquals(default)
        compose.onNodeWithTag("set-device-name").performScrollTo().performClick()
        compose.onNodeWithTag("device-name-text").assertIsDisplayed()
        // More than fits, with a line break: the field keeps 32 characters on one line.
        compose.onNodeWithTag("device-name-input").performTextInput("Kitchen tablet\n" + "x".repeat(40))
        compose.stopsMoving { compose.onNodeWithTag("device-name-save") }
        compose.onNodeWithTag("device-name-save").performClick()
        val kept = "Kitchen tablet" + "x".repeat(18)
        compose.onNodeWithTag("device-name-value", useUnmergedTree = true).assertTextEquals(kept)
        assertEquals(kept, Prefs.deviceName)
        // Cancel changes nothing.
        compose.onNodeWithTag("set-device-name").performScrollTo().performClick()
        compose.onNodeWithTag("device-name-input").performTextClearance()
        compose.onNodeWithTag("device-name-cancel").performClick()
        assertEquals(kept, Prefs.deviceName)
        // Empty and saved: the default again.
        compose.onNodeWithTag("set-device-name").performScrollTo().performClick()
        compose.onNodeWithTag("device-name-input").performTextClearance()
        compose.onNodeWithTag("device-name-save").performClick()
        compose.onNodeWithTag("device-name-value", useUnmergedTree = true).assertTextEquals(default)
        assertEquals("", Prefs.deviceName)
    }

    private fun openSettings() {
        compose.onNodeWithTag("tab-settings").performClick()
        // The test before may have left the keyboard up, and then this row is below the fold.
        compose.onNodeWithTag("set-history").performScrollTo().assertIsDisplayed()
    }

    private fun openAbout() {
        openSettings()
        compose.onNodeWithTag("set-about").performScrollTo().performClick()
        compose.onNodeWithTag("about-text").assertIsDisplayed()
    }

    private fun back() = compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }

    private fun there(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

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
        // The groups and their rows, in order from the top. The last ones are below the fold on a small screen.
        val tags = listOf("group-general", "set-language", "set-device-name", "set-trusted", "set-notifications", "set-sounds", "group-files", "set-location", "set-day-folders", "set-history") +
            (if (Dist.updates != null) listOf("group-updates", "set-updates", "set-check") else emptyList()) +
            listOf("group-more", "set-feedback", "set-about")
        var above = -1f
        for (tag in tags) {
            val top = compose.onNodeWithTag(tag).assertExists().fetchSemanticsNode().positionInRoot.y
            assertTrue("$tag is not below the one before it", top > above)
            above = top
        }
        // What moved to About is not here any more, and the build without an updater has no such group.
        for (tag in listOf("about-text", "set-website", "set-source", "set-privacy", "set-licenses", "set-version", "made-by")) {
            assertFalse(tag, there(tag))
        }
        if (Dist.updates == null) {
            for (tag in listOf("group-updates", "set-updates", "set-check", "updates-status")) assertFalse(tag, there(tag))
        }
    }

    /** A switch shows no "On" or "Off", and a screen reader still hears the state. */
    @Test
    fun aSwitchSaysItsStateWithoutWritingIt() {
        openSettings()
        fun row() = compose.onNodeWithTag("set-history").fetchSemanticsNode().config
        fun texts() = row().getOrNull(androidx.compose.ui.semantics.SemanticsProperties.Text)?.map { it.text }.orEmpty()
        fun state() = row().getOrNull(androidx.compose.ui.semantics.SemanticsProperties.StateDescription)
        val on = compose.activity.getString(R.string.state_on)
        val off = compose.activity.getString(R.string.state_off)
        assertEquals(listOf(compose.activity.getString(R.string.set_history)), texts())
        assertEquals(on, state())
        // The history is empty here, so turning it off asks nothing.
        compose.onNodeWithTag("set-history").performClick()
        assertEquals(listOf(compose.activity.getString(R.string.set_history)), texts())
        assertEquals(off, state())
    }

    /** Received files go into a folder for the day until the person turns that off, also after a new start. */
    @Test
    fun theDayFoldersSwitchIsOnAndItsChoiceIsKept() {
        openSettings()
        assertTrue(Prefs.dayFolders)
        assertEquals("2026-12-30/", Storage.dayFolder(java.time.LocalDate.of(2026, 12, 30)))
        compose.onNodeWithTag("set-day-folders").performScrollTo().performClick()
        assertFalse(Prefs.dayFolders)
        compose.runOnUiThread { Prefs.init(compose.activity) }
        assertFalse(Prefs.dayFolders)
        assertEquals("", Storage.dayFolder())
    }

    /** Sounds are on until the person turns them off, and the choice is there again after a new start. */
    @Test
    fun theSoundsSwitchIsOnAndItsChoiceIsKept() {
        openSettings()
        fun state() = compose.onNodeWithTag("set-sounds").fetchSemanticsNode().config
            .getOrNull(androidx.compose.ui.semantics.SemanticsProperties.StateDescription)
        compose.onNodeWithTag("set-sounds").performScrollTo()
        compose.onNodeWithTag("sounds-hint", useUnmergedTree = true).assertTextEquals(compose.activity.getString(R.string.set_sounds_hint))
        assertTrue(Prefs.sounds)
        assertEquals(compose.activity.getString(R.string.state_on), state())
        compose.onNodeWithTag("set-sounds").performClick()
        assertFalse(Prefs.sounds)
        assertEquals(compose.activity.getString(R.string.state_off), state())
        // What the app reads when it starts.
        compose.runOnUiThread { Prefs.init(compose.activity) }
        assertFalse("off is kept", Prefs.sounds)
        compose.onNodeWithTag("set-sounds").performClick()
        compose.runOnUiThread { Prefs.init(compose.activity) }
        assertTrue("and on again", Prefs.sounds)
    }

    /** About opens from Settings and holds what moved there; back goes to Settings. */
    @Test
    fun aboutOpensFromSettingsAndBackGoesToSettings() {
        openAbout()
        for (tag in listOf("about-text", "set-version", "version", "set-website", "set-source", "set-privacy", "set-licenses", "made-by")) {
            compose.onNodeWithTag(tag).assertExists()
        }
        assertFalse("Settings is still shown", there("set-history"))
        back()
        waitFor("Settings") { there("set-about") && !there("about-text") }
        // The arrow in the header goes back too.
        compose.onNodeWithTag("set-about").performScrollTo().performClick()
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.back)).performClick()
        waitFor("Settings") { there("set-about") && !there("about-text") }
    }

    @Test
    fun theAppShowsOneVersionAndTheCredit() {
        openAbout()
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
        openAbout()
        compose.onNodeWithTag("set-licenses").performScrollTo().performClick()
        waitFor("the list of packages") { compose.onAllNodesWithTag("licence-row").fetchSemanticsNodes().isNotEmpty() }

        // A Rust crate: search it, open it, read its licence text.
        compose.onNodeWithTag("licence-search").performTextInput("iroh")
        waitFor("the row of iroh alone at the top") { rows("iroh") == 1 && rows("JetBrains Mono (font)") == 0 }
        compose.stopsMoving { compose.onNode(hasTestTag("licence-row") and hasText("iroh")) }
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

        // Back three times: the list, then About, then Settings.
        back()
        waitFor("the list again") { there("licence-search") }
        back()
        waitFor("About") { there("set-licenses") && there("about-text") }
        back()
        waitFor("Settings") { there("set-about") && !there("about-text") }
    }

    @Test
    fun aSearchThatMatchesNoPackageSaysSo() {
        openAbout()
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
        // The X asks first. No keeps it, yes deletes it.
        compose.onAllNodesWithTag("history-delete")[0].performClick()
        compose.onNodeWithTag("history-delete-no").performClick()
        assertEquals(2, History.entries.size)
        compose.onAllNodesWithTag("history-delete")[0].performClick()
        compose.onNodeWithTag("history-delete-yes").performClick()
        assertEquals(1, compose.onAllNodesWithTag("history-entry").fetchSemanticsNodes().size)
        assertEquals(1, History.entries.size)
        // A tap on the entry opens its details, and back returns to the list.
        compose.onNodeWithTag("history-entry").performClick()
        compose.onNodeWithTag("details-name").assertIsDisplayed()
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        compose.onNodeWithTag("history-entry").assertIsDisplayed()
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
        compose.onNodeWithTag("set-language").performScrollTo().performClick()
        compose.onNodeWithTag("lang-en").performClick()
        compose.waitForIdle()
        assertEquals("en", Prefs.language)
        compose.waitUntil(20_000) { compose.onAllNodes(hasText("Settings")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("tab-send").assertIsDisplayed()
        compose.onNodeWithTag("tab-settings").performClick()
        for (text in listOf("General", "Files", "More", "About srsendd")) {
            assertTrue(text, compose.onAllNodes(hasText(text)).fetchSemanticsNodes().isNotEmpty())
        }
        compose.onNodeWithTag("set-language").performScrollTo().performClick()
        compose.onNodeWithTag("lang-id").performClick()
        compose.waitUntil(20_000) { compose.onAllNodes(hasText("Pengaturan")).fetchSemanticsNodes().isNotEmpty() }
        assertTrue(compose.onAllNodes(hasTestTag("tab-settings")).fetchSemanticsNodes().isNotEmpty())
        compose.onNodeWithTag("tab-settings").performClick()
        for (text in listOf("Umum", "File", "Lainnya", "Tentang srsendd")) {
            assertTrue(text, compose.onAllNodes(hasText(text)).fetchSemanticsNodes().isNotEmpty())
        }
        compose.onNodeWithTag("set-about").performScrollTo().performClick()
        assertTrue(compose.onAllNodes(hasText("Tentang srsendd")).fetchSemanticsNodes().isNotEmpty())
        assertTrue(compose.onAllNodes(hasText("Kode sumber")).fetchSemanticsNodes().isNotEmpty())
    }
}
