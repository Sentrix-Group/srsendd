package id.sentrixgroup.srsendd

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The Scan page without a camera, and the Paste button. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class ScanPageTest {
    @get:Rule val compose = createComposeRule()

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val notes = ScanNotes()
    private var gallery = 0
    private var paste = 0

    /** The page in a box of [size], with text [fontScale] times as large. */
    private fun show(size: DpSize? = null, fontScale: Float = 1f) {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale)) {
                Box(if (size == null) Modifier else Modifier.size(size)) {
                    ScanScreen(true, {}, notes, { gallery++ }, { paste++ }) { }
                }
            }
        }
    }

    private fun bounds(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot

    /** A change of the note, told to the screen at once: the clock of these tests stands still. */
    private fun change(what: () -> Unit) = compose.runOnUiThread {
        what()
        androidx.compose.runtime.snapshots.Snapshot.sendApplyNotifications()
    }

    /** The whole height, also of what is scrolled out of sight. */
    private fun height(tag: String) = compose.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().size.height.toFloat()

    @Test
    fun theFooterHasGalleryAndPasteSideBySide() {
        show()
        compose.onNodeWithTag("scan-gallery").assertIsDisplayed().assertTextEquals(context.getString(R.string.scan_gallery)).performClick()
        compose.onNodeWithTag("scan-paste").assertIsDisplayed().assertTextEquals(context.getString(R.string.paste_link)).performClick()
        assertEquals(1, gallery)
        assertEquals(1, paste)
        val a = bounds("scan-gallery")
        val b = bounds("scan-paste")
        assertEquals("the same width", a.width, b.width, 1f)
        assertEquals("on one line", a.top, b.top, 1f)
        assertTrue("gallery first", a.right < b.left)
    }

    @Test
    fun theBoxFillsThePageAndTheHintStandsUnderIt() {
        show()
        val box = bounds("scan-box")
        val hint = bounds("scan-hint")
        val frame = bounds("scan-frame")
        val buttons = bounds("scan-gallery")
        assertTrue("the hint is under the box", hint.top >= box.bottom)
        // Nothing but the hint and their paddings between the box and the buttons.
        val density = compose.density.density
        assertTrue("the box ends ${(buttons.top - hint.bottom) / density} dp above the buttons", buttons.top - hint.bottom < 32 * density)
        assertEquals("the frame is in the middle of the box", (box.top + box.bottom) / 2f, (frame.top + frame.bottom) / 2f, 1.5f)
        assertEquals("the frame is 232 dp", 232 * density, frame.height, 1.5f)
    }

    @Test
    fun aWrongCodeIsSaidAndGoesAwayTwoSecondsAfterItWasLastSeen() {
        compose.mainClock.autoAdvance = false
        show()
        val hint = context.getString(R.string.scan_hint)
        val wrong = context.getString(R.string.scan_wrong_code)
        compose.mainClock.advanceTimeBy(100)
        compose.onNodeWithTag("scan-hint").assertTextEquals(hint)
        change { notes.wrongCode() }
        compose.mainClock.advanceTimeBy(1500)
        compose.onNodeWithTag("scan-hint").assertTextEquals(wrong)
        // Seen again: the two seconds start again.
        change { notes.wrongCode() }
        compose.mainClock.advanceTimeBy(1500)
        compose.onNodeWithTag("scan-hint").assertTextEquals(wrong)
        compose.mainClock.advanceTimeBy(1000)
        compose.onNodeWithTag("scan-hint").assertTextEquals(hint)
    }

    @Test
    fun aPictureWithoutACodeIsSaidUntilTheNextTry() {
        compose.mainClock.autoAdvance = false
        show()
        change { notes.noCodeInPicture() }
        compose.mainClock.advanceTimeBy(5000)
        compose.onNodeWithTag("scan-hint").assertTextEquals(context.getString(R.string.scan_no_code_in_picture))
        change { notes.clear() }
        compose.mainClock.advanceTimeBy(100)
        compose.onNodeWithTag("scan-hint").assertTextEquals(context.getString(R.string.scan_hint))
    }

    @Test
    fun aSmallScreenWithLargeTextScrollsAndKeepsEverythingInReach() {
        show(DpSize(320.dp, 480.dp), 2f)
        val density = compose.density.density
        assertTrue("the box keeps its smallest height", height("scan-box") >= 280 * density - 1f)
        assertEquals("the frame is 232 dp", 232 * density, height("scan-frame"), 1.5f)
        // Under each other, each as wide as the page allows.
        val a = bounds("scan-gallery")
        val b = bounds("scan-paste")
        assertTrue("under each other", b.top >= a.bottom)
        compose.onNodeWithTag("scan-gallery").assertIsDisplayed()
        compose.onNodeWithTag("scan-paste").assertIsDisplayed()
        // The hint is below the fold and can be scrolled to.
        compose.onNodeWithTag("scan-hint").performScrollTo().assertIsDisplayed()
    }

    @Test
    fun landscapeKeepsTheSmallestBoxAndScrolls() {
        show(DpSize(640.dp, 320.dp))
        assertTrue(height("scan-box") >= 280 * compose.density.density - 1f)
        compose.onNodeWithTag("scan-hint").performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("scan-gallery").assertIsDisplayed()
    }

    // ---- The Paste button ------------------------------------------------------

    private val clipboard get() = context.getSystemService(ClipboardManager::class.java)
    private val pasted = mutableStateOf(0)
    private var opened = 0

    private fun showPaste(initial: String = "") {
        compose.setContent { PasteScreen(initial, true, {}, { pasted.value++ }) { opened++ } }
    }

    private fun fieldIs(typed: String) {
        compose.onNodeWithTag("ticket-input").assert(
                // The text alone: the keyboard may underline the word it is working on, and that is a style.
                SemanticsMatcher("the field holds '$typed'") { it.config.getOrNull(SemanticsProperties.EditableText)?.text == typed },
            )
    }

    @Test
    fun pasteFillsTheFieldFromTheClipboardAndOpensNothing() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            clipboard.setPrimaryClip(ClipData.newPlainText("link", "  https://srsendd.com/r/#abc  "))
        }
        showPaste()
        compose.onNodeWithTag("ticket-input").performTextInput("something old")
        compose.onNodeWithTag("paste-clipboard").assertIsDisplayed().assertTextEquals(context.getString(R.string.paste))
        val button = bounds("paste-clipboard")
        val density = compose.density.density
        assertTrue("48 dp to touch", button.width >= 48 * density - 1f && button.height >= 48 * density - 1f)
        compose.onNodeWithTag("paste-clipboard").performClick()
        fieldIs("https://srsendd.com/r/#abc")
        assertEquals("the old message is taken away", 1, pasted.value)
        assertEquals("it does not open the link", 0, opened)
    }

    @Test
    fun pasteWithAnEmptyClipboardDoesNothing() {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            if (android.os.Build.VERSION.SDK_INT >= 28) clipboard.clearPrimaryClip() else clipboard.setPrimaryClip(ClipData.newPlainText("", ""))
        }
        showPaste("typed before")
        compose.onNodeWithTag("paste-clipboard").performClick()
        fieldIs("typed before")
        assertEquals(0, pasted.value)
        assertEquals(1, compose.onAllNodesWithTag("bad-link").fetchSemanticsNodes().size)
    }
}
