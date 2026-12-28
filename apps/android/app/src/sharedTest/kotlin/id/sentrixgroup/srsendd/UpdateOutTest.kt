package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A newer version is out: Home and Settings say so, and only the Update button asks for it. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class UpdateOutTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val line = context.getString(R.string.updates_out, "0.2.1")

    private fun settings(row: UpdatesRow) {
        compose.setContent { SettingsScreen("English", "Download/srsendd", true, "Pixel", {}, {}, {}, {}, {}, {}, {}, {}, updates = row) }
    }

    @Test
    fun settingsSaysItWithAButtonAndALinkAndNothingStartsByItself() {
        var checks = 0
        var updates = 0
        var notes = 0
        settings(UpdatesRow(true, line, false, {}, { checks++ }, {}, out = true, onUpdate = { updates++ }, onNotes = { notes++ }))
        compose.onNodeWithTag("updates-status", useUnmergedTree = true).performScrollTo().assertTextEquals(line)
        assertEquals(0, updates)
        compose.onNodeWithTag("updates-notes").performScrollTo().performClick()
        assertEquals(1, notes)
        assertEquals(0, updates)
        compose.onNodeWithTag("updates-update").performScrollTo().performClick()
        assertEquals(1, updates)
        assertEquals(0, checks)
    }

    @Test
    fun withNothingNewerThereIsNoButton() {
        settings(UpdatesRow(true, context.getString(R.string.updates_up_to_date), false, {}, {}, {}))
        compose.onNodeWithTag("set-check").performScrollTo()
        compose.onAllNodesWithTag("updates-update").assertCountEquals(0)
        compose.onAllNodesWithTag("updates-notes").assertCountEquals(0)
    }

    @Test
    fun homeHasOneLineThatLeadsToSettingsAndNoneOtherwise() {
        var opened = 0
        // With every row of the GitHub build: the line must be on the screen without scrolling.
        compose.setContent { HomeScreen({}, {}, {}, {}, {}, onApps = {}, update = "0.2.1", onUpdate = { opened++ }) }
        compose.onNodeWithTag("home-update").assertTextEquals(line).assertIsDisplayed().performClick()
        assertEquals(1, opened)
    }

    @Test
    fun homeIsAsBeforeWhenNothingIsOut() {
        compose.setContent { HomeScreen({}, {}, {}, {}, {}) }
        compose.onAllNodesWithTag("home-update").assertCountEquals(0)
    }
}
