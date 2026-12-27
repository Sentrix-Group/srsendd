package id.sentrixgroup.srsendd

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.rule.GrantPermissionRule
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** The Receive tab and its two pages, as a person moves between them. */
class ReceiveTest {
    @get:Rule(order = 0) val permissions: GrantPermissionRule = GrantPermissionRule.grant(android.Manifest.permission.CAMERA)

    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    @Before
    @After
    fun clean() {
        Scanning.answer = null
        compose.runOnUiThread {
            Transfers.clear()
            Transfers.clearPicks()
            Transfers.badLink = false
        }
    }

    private fun there(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    private fun shows(tag: String) {
        try {
            compose.waitUntil(10_000) { there(tag) }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            throw AssertionError("not there after 10 s: $tag", e)
        }
    }

    /** What is typed in the field, alone: an empty field shows a hint, which is text too. */
    private fun fieldIs(typed: String) {
        compose.onNodeWithTag("ticket-input")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.EditableText, AnnotatedString(typed)))
    }

    private fun systemBack() {
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    private fun arrow() = compose.onNodeWithContentDescription(compose.activity.getString(R.string.back)).performClick()

    private fun openReceive() {
        compose.onNodeWithTag("tab-receive").performClick()
        shows("receive-scan")
    }

    @Test
    fun receiveHasNoCameraAndNoFieldUntilThePersonChooses() {
        openReceive()
        assertFalse(there("scan-box"))
        assertFalse(there("ticket-input"))
        assertFalse("the camera is on at Receive", Scanning.on)
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        assertFalse(there("scan-box"))
        assertFalse("the camera is on at Paste", Scanning.on)
    }

    @Test
    fun theCameraIsOnOnlyOnTheScanPage() {
        openReceive()
        compose.onNodeWithTag("receive-scan").performClick()
        shows("scan-box")
        compose.waitUntil(20_000) { Scanning.on }
        arrow()
        shows("receive-scan")
        compose.waitUntil(10_000) { !Scanning.on }
    }

    @Test
    fun backGoesFromScanAndPasteToReceiveAndFromReceiveToHome() {
        openReceive()
        compose.onNodeWithTag("receive-scan").performClick()
        shows("scan-box")
        systemBack()
        shows("receive-scan")
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        systemBack()
        shows("receive-scan")
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        arrow()
        shows("receive-scan")
        systemBack()
        shows("choice-text")
        assertFalse(there("receive-scan"))
    }

    @Test
    fun historyOpenedFromReceiveGoesBackToReceive() {
        openReceive()
        compose.onNodeWithTag("history-button").performClick()
        compose.waitUntil(10_000) { !there("receive-scan") }
        systemBack()
        shows("receive-scan")
    }

    @Test
    fun aBadLinkIsSaidOnPasteAndIsGoneAtTheNextVisit() {
        openReceive()
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        compose.onNodeWithTag("ticket-input").performTextInput("not a link")
        compose.onNodeWithTag("receive").performClick()
        shows("bad-link")
        shows("ticket-input")
        arrow()
        shows("receive-scan")
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        assertFalse(there("bad-link"))
        fieldIs("")
    }

    @Test
    fun turningTheScreenKeepsThePageAndTheTypedText() {
        openReceive()
        compose.onNodeWithTag("receive-paste").performClick()
        shows("ticket-input")
        compose.onNodeWithTag("ticket-input").performTextInput("half a link")
        compose.activityRule.scenario.recreate()
        shows("ticket-input")
        fieldIs("half a link")
        // The same on the Receive tab itself.
        arrow()
        shows("receive-scan")
        compose.activityRule.scenario.recreate()
        shows("receive-scan")
    }

    @Test
    fun aRefusedCameraOffersPasteAndBackGoesToReceive() {
        Scanning.answer = false
        // The activity read the permission when it started.
        compose.activityRule.scenario.recreate()
        openReceive()
        compose.onNodeWithTag("receive-scan").performClick()
        val title = compose.activity.getString(R.string.camera_title)
        compose.waitUntil(10_000) { compose.onAllNodes(androidx.compose.ui.test.hasText(title)).fetchSemanticsNodes().isNotEmpty() }
        assertFalse("the camera is on though it was refused", Scanning.on)
        // "Paste a link" goes to the field.
        compose.onNodeWithText(compose.activity.getString(R.string.paste_link)).performClick()
        shows("ticket-input")
        systemBack()
        shows("receive-scan")
        // Asked again at the next visit, refused again, and back goes to Receive.
        compose.onNodeWithTag("receive-scan").performClick()
        compose.waitUntil(10_000) { compose.onAllNodes(androidx.compose.ui.test.hasText(title)).fetchSemanticsNodes().isNotEmpty() }
        systemBack()
        shows("receive-scan")
    }
}
