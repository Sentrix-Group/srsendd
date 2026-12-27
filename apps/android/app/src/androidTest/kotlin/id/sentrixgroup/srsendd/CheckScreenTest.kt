package id.sentrixgroup.srsendd

import android.net.Uri
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.Rule

/** The check screen with real files: what it shows of them and what a tap does. */
class CheckScreenTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private val context get() = compose.activity

    @Before
    fun clean() {
        compose.runOnUiThread {
            Transfers.clear()
            Transfers.clearPicks()
        }
    }

    @After
    fun remove() {
        compose.runOnUiThread { Transfers.clearPicks() }
        TestMedia.deleteAll(context)
    }

    private fun thumbs() = compose.onAllNodesWithTag("check-thumb", useUnmergedTree = true).fetchSemanticsNodes().size

    private fun icons() = compose.onAllNodesWithTag("check-icon", useUnmergedTree = true).fetchSemanticsNodes().size

    /** Reads the files the way a pick does, so the test sees what a picker's addresses give. */
    private fun picked(uris: List<Uri>): List<Pick> {
        compose.runOnUiThread { Transfers.addUris(context, uris) }
        compose.waitUntil(30_000) { !Transfers.reading && Transfers.picks.size == uris.size }
        return Transfers.picks
    }

    @Test
    fun aPictureAndAVideoShowThemselvesAndAPdfKeepsAnIcon() {
        val uris = listOf(TestMedia.picture(context), TestMedia.video(context), TestMedia.pdf(context))
        val picks = picked(uris)
        // A pick keeps where the file is and what it is.
        assertEquals(uris, picks.map { it.items.single().uri })
        assertEquals(listOf("image/png", "video/mp4", "application/pdf"), picks.map { it.items.single().mime })
        compose.runOnUiThread { compose.activity.setContent { CheckScreen(picks, false, {}, {}, {}, {}) } }
        compose.waitUntil(30_000) { thumbs() == 2 }
        assertEquals(1, icons())
    }

    @Test
    fun aTapOnAFileRowOpensItAndTheRemoveButtonStaysItsOwn() {
        val file = Pick("small.png", false, listOf(Item("small.png", 10, 0) { -1 }))
        val folder = Pick("holiday", true, listOf(Item("holiday/a.jpg", 10, 0) { -1 }, Item("holiday/b.jpg", 10, 0) { -1 }))
        var opened by mutableStateOf<Pick?>(null)
        var removed by mutableStateOf<Int?>(null)
        compose.runOnUiThread {
            compose.activity.setContent { CheckScreen(listOf(file, folder), false, {}, { removed = it }, {}, {}, { opened = it }) }
        }
        val rows = compose.onAllNodesWithTag("check-row")
        rows[0].assertHasClickAction()
        // A folder is not one file: its row does nothing.
        rows[1].assertHasNoClickAction()
        compose.onAllNodesWithTag("check-remove")[0].performClick()
        compose.waitForIdle()
        assertEquals(0, removed)
        assertNull(opened)
        rows[0].performClick()
        compose.waitForIdle()
        assertEquals(file, opened)
    }

    @Test
    fun aFileNoAppOpensSaysSoAndDoesNotCrash() {
        val uri = TestMedia.pdf(context, "nothing-opens-this.srsendd-test")
        val pick = Pick("nothing-opens-this", false, listOf(Item("nothing-opens-this", 10, 0, null, uri, "application/x-srsendd-nothing-opens-this") { -1 }))
        compose.runOnUiThread { openPick(context, pick) }
        // No address at all, and a folder: nothing to open, and nothing happens.
        compose.runOnUiThread {
            openPick(context, Pick("plain", false, listOf(Item("plain", 10, 0) { -1 })))
            openPick(context, Pick("folder", true, listOf(Item("folder/a", 10, 0, null, uri, "application/pdf") { -1 })))
        }
        compose.waitForIdle()
        assertNotNull(compose.activity)
    }

    /**
     * The tests' screen runs its effects on a dispatcher that goes on wherever a wait ended.
     * A picture that came back on the reading thread was then put on the screen from there,
     * while the main thread drew: now and then that broke the two hundred photos below.
     */
    @Test
    fun aPictureComesBackOnTheMainThread() {
        val uri = TestMedia.picture(context, "thread.jpg")
        var found = false
        var thread: Thread? = null
        var why: Throwable? = null
        // The system makes the picture in another process: one try without one is no proof.
        val until = System.currentTimeMillis() + 30_000
        while (!found && System.currentTimeMillis() < until) {
            runBlocking(Dispatchers.Unconfined) {
                found = Thumbs.load(context, uri, 64) != null
                thread = Thread.currentThread()
            }
            if (!found) {
                // Thumbs keeps the reason to itself: ask once more to name it.
                why = runCatching { Thumbs.make(context, uri, 64, null) }.exceptionOrNull()
                Thread.sleep(500)
            }
        }
        assertTrue("no picture: $why", found)
        assertEquals(android.os.Looper.getMainLooper().thread, thread)
    }

    /** Two hundred photos of 12 megapixels each: only the rows on the screen exist, and no picture is read whole. */
    @Test
    fun twoHundredPhotosScrollToTheEnd() {
        val uri = TestMedia.picture(context, "big.jpg", 4000, 3000)
        val picks = List(200) { i -> Pick("IMG_%04d.jpg".format(i), false, listOf(Item("IMG_%04d.jpg".format(i), 4_000_000, 0, null, uri, "image/jpeg") { -1 })) }
        compose.runOnUiThread { compose.activity.setContent { CheckScreen(picks, false, {}, {}, {}, {}) } }
        compose.waitUntil(30_000) { thumbs() > 0 }
        val list = compose.onNodeWithTag("check-list")
        var most = 0
        for (i in 0 until 200 step 5) {
            list.performScrollToIndex(i)
            compose.waitForIdle()
            most = maxOf(most, compose.onAllNodesWithTag("check-row").fetchSemanticsNodes().size)
        }
        // The row after the last file is "Add a file".
        list.performScrollToIndex(200)
        compose.onNodeWithTag("check-add").assertExists()
        compose.waitUntil(30_000) { thumbs() > 0 }
        assertTrue("rows that exist at once: $most", most in 1..60)
        val runtime = Runtime.getRuntime()
        android.util.Log.i("srsendd-test", "200 photos: at most $most rows at once, heap ${(runtime.totalMemory() - runtime.freeMemory()) shr 20} of ${runtime.maxMemory() shr 20} MB")
    }
}
