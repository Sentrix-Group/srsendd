package id.sentrixgroup.srsendd

import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** A link that opens the app: the same one works a second time, and the address a web page uses keeps the ticket whole. */
class LinkArrivalTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** A link opens the page with the field, which has no camera. */
    @get:Rule val camera: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    // Made up: it has the form of a ticket and is nobody's.
    private val ticket = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)
    private val link = "https://srsendd.com/r/#$ticket"

    private fun view() = Intent(Intent.ACTION_VIEW, Uri.parse(link)).setClass(context, MainActivity::class.java)

    @Before
    @After
    fun noTransfer() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync { Transfers.clear() }
    }

    private fun fieldIs(text: String) {
        // While a link comes in, the app has no screen in front for a moment, and asking for one throws.
        compose.waitUntil(15_000) {
            runCatching { compose.onAllNodes(hasTestTag("ticket-input")).fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false)
        }
        compose.onNodeWithTag("ticket-input").assertTextEquals(text)
    }

    @Test
    fun theSameLinkOpenedTwiceFillsTheFieldBothTimes() {
        ActivityScenario.launch<MainActivity>(view()).use {
            fieldIs(link)
            // The person goes elsewhere in the app, then taps the same link again:
            // the app is open, so the link comes in as a new intent.
            compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick()
            compose.onNodeWithTag("tab-send").performClick()
            compose.waitUntil(15_000) { compose.onAllNodes(hasTestTag("ticket-input")).fetchSemanticsNodes().isEmpty() }
            context.startActivity(view().addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            fieldIs(link)
            // Typed over, and the link once more: the field holds the link again.
            compose.onNodeWithTag("ticket-input").performTextReplacement("something else")
            compose.onNodeWithTag("ticket-input").assertTextEquals("something else")
            context.startActivity(view().addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            compose.waitUntil(15_000) {
                compose.onAllNodes(hasTestTag("ticket-input")).fetchSemanticsNodes().isNotEmpty() &&
                    runCatching { compose.onNodeWithTag("ticket-input").assertTextEquals(link) }.isSuccess
            }
        }
    }
}
