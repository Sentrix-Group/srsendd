package id.sentrixgroup.srsendd

import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Nearby in the real app with an engine that is played by the test: the list,
 * the code, each answer and each way back, on both sides. Whether two phones
 * find each other on a Wi-Fi is not tested here.
 */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class NearbyTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    // Made up: it has the form of a ticket and is nobody's.
    private val ticket = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)

    private class Played(val starts: Boolean = true) : Engine {
        var near: Native.Listener? = null
        var transfer: Native.Listener? = null
        var handle = 0L
        val finds = ArrayList<Long>()
        val shows = ArrayList<Long>()
        val asked = ArrayList<String>()
        val answers = ArrayList<String?>()
        val stopped = ArrayList<Long>()
        val received = ArrayList<String>()
        private var next = 1L

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
            transfer = listener
            return next++
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long {
            received += ticket
            transfer = listener
            return next++
        }

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {}

        override fun release(handle: Long) {}

        private fun start(listener: Native.Listener, list: ArrayList<Long>): Long {
            if (!starts) return 0
            near = listener
            handle = next++
            list += handle
            return handle
        }

        override fun nearVisible(listener: Native.Listener, known: Array<ByteArray>) = start(listener, shows)

        override fun nearFind(listener: Native.Listener, known: Array<ByteArray>) = start(listener, finds)

        override fun nearAsk(handle: Long, id: String) {
            asked += id
        }

        override fun nearAnswer(handle: Long, ticket: String?) {
            answers += ticket
        }

        override fun nearStop(handle: Long) {
            stopped += handle
        }
    }

    private var engine = Played()

    private fun use(played: Played) {
        engine = played
        instrumentation.runOnMainSync {
            Transfers.clear()
            Nearby.stop()
            Transfers.engine = played
        }
    }

    @Before
    fun played() = use(Played())

    @After
    fun real() {
        instrumentation.runOnMainSync {
            Transfers.clear()
            Nearby.stop()
            Transfers.engine = NativeEngine
        }
    }

    /** The library says something about nearby. */
    private fun says(kind: Int, text: String? = null, extra: String? = null, a: Long = 0) {
        engine.near!!.onEvent(engine.handle, kind, text, extra, a, 0)
        instrumentation.waitForIdleSync()
    }

    private fun shows(tag: String) {
        compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
    }

    private fun gone(tag: String) {
        compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isEmpty() }
    }

    /** The page hears a moment after the activity that it is in front again, or no longer. */
    private fun soon(what: () -> Boolean) = compose.waitUntil(10_000) { what() }

    private fun back() = compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick()

    /** A text is offered and its ticket is there: the page with the list. */
    private fun offering(scenario: ActivityScenario<MainActivity>) {
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        engine.transfer!!.onEvent(1, Native.TICKET, ticket, null, 0, 0)
        instrumentation.waitForIdleSync()
        shows("near-looking")
    }

    private fun aDeviceAndItsCode() {
        says(Native.NEAR_LIST, extra = "id-one\tBudi\n")
        compose.onNodeWithText("Budi").assertExists()
        compose.onNodeWithText(context.getString(R.string.same_network)).assertExists()
        compose.onNodeWithTag("near-device").performClick()
        assertEquals(listOf("id-one"), engine.asked)
        says(Native.NEAR_CODE, "0421")
        shows("near-code")
        compose.onNodeWithTag("near-code").assertTextEquals("0421")
        compose.onNodeWithTag("code-text").assertTextEquals(context.getString(R.string.same_code_question, "Budi"))
    }

    @Test
    fun theSenderPicksComparesAndOnlyThenSends() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            assertEquals(1, engine.finds.size)
            aDeviceAndItsCode()
            assertEquals("nothing is sent before the answer", emptyList<String?>(), engine.answers)
            compose.onNodeWithTag("code-same").performClick()
            assertEquals(listOf<String?>(ticket), engine.answers)
            // The buttons are gone and the page waits for the receiver.
            gone("code-same")
            compose.onNodeWithTag("code-text").assertTextEquals(context.getString(R.string.waiting))
        }
    }

    @Test
    fun letAnotherDeviceReceiveIsOnlyThereWithoutNearby() {
        // The device was picked nearby: no button.
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            aDeviceAndItsCode()
            compose.onNodeWithTag("code-same").performClick()
            engine.transfer!!.onEvent(1, Native.CONNECTED, null, null, 0, 0)
            instrumentation.waitForIdleSync()
            shows("stop")
            gone("free")
        }
        instrumentation.runOnMainSync { Transfers.clear() }
        // A QR code or a link: the button is there.
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            engine.transfer!!.onEvent(1, Native.CONNECTED, null, null, 0, 0)
            instrumentation.waitForIdleSync()
            shows("free")
        }
    }

    @Test
    fun theFolderIsOpenedWithoutAGrant() {
        val intent = folderIntent("holiday")
        assertEquals("content://com.android.externalstorage.documents/document/primary%3ADownload%2Fsrsendd%2Fholiday", intent.dataString)
        assertEquals("vnd.android.document/directory", intent.type)
        assertEquals(0, intent.flags and android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    @Test
    fun differentSendsNothingAndGoesBackToTheList() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            aDeviceAndItsCode()
            compose.onNodeWithTag("code-different").performClick()
            shows("near-looking")
            assertEquals(listOf<String?>(null), engine.answers)
            // The person said no: the end that follows says nothing.
            says(Native.NEAR_ENDED, "refused")
            gone("near-failed")
            // The arrow on the code does the same.
            compose.onNodeWithTag("near-device").performClick()
            says(Native.NEAR_CODE, "7788")
            shows("near-code")
            back()
            shows("near-looking")
            assertEquals(listOf<String?>(null, null), engine.answers)
            // The other device ended it: the list again.
            compose.onNodeWithTag("near-device").performClick()
            says(Native.NEAR_CODE, "1234")
            shows("near-code")
            says(Native.NEAR_ENDED, "too late")
            shows("near-looking")
            compose.onNodeWithTag("near-failed").assertTextEquals(context.getString(R.string.near_failed))
            // The line goes when a device is picked again, and when the page is left.
            compose.onNodeWithTag("near-device").performClick()
            gone("near-failed")
            says(Native.NEAR_ENDED, "no answer")
            shows("near-failed")
            compose.onNodeWithTag("show-qr").performClick()
            back()
            shows("near-looking")
            gone("near-failed")
        }
    }

    @Test
    fun theQrPageStopsTheSearchAndBackStartsItAgain() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            compose.onNodeWithTag("show-qr").performClick()
            shows("copy-link")
            assertEquals(engine.finds, engine.stopped)
            back()
            shows("near-looking")
            assertEquals(2, engine.finds.size)
            // From the list the arrow leaves the transfer.
            back()
            shows("tab-send")
            assertNull(Transfers.current)
            assertEquals(engine.finds, engine.stopped)
        }
    }

    @Test
    fun theSearchStopsInTheBackgroundAndWithoutItTheQrPageStillWorks() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            scenario.moveToState(Lifecycle.State.STARTED)
            soon { engine.finds == engine.stopped }
            scenario.moveToState(Lifecycle.State.RESUMED)
            soon { engine.finds.size == 2 }
        }
        // It cannot start, as without Wi-Fi: the same page, and the QR code is there.
        use(Played(starts = false))
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            offering(scenario)
            compose.onNodeWithTag("show-qr").performClick()
            shows("copy-link")
        }
    }

    @Test
    fun theReceiverIsVisibleShowsTheCodeAndTakesTheTicket() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithTag("tab-receive").performClick()
            shows("visible-as")
            assertEquals(1, engine.shows.size)
            // In the background nobody sees this device.
            scenario.moveToState(Lifecycle.State.STARTED)
            soon { engine.shows == engine.stopped }
            scenario.moveToState(Lifecycle.State.RESUMED)
            soon { engine.shows.size == 2 }
            // A sender asks: the code, and nothing to answer. The arrow refuses that sender.
            says(Native.NEAR_CODE, "0421")
            shows("near-code")
            compose.onNodeWithTag("code-text").assertTextEquals(context.getString(R.string.compare_code))
            assertEquals(0, compose.onAllNodes(hasTestTag("code-same")).fetchSemanticsNodes().size)
            back()
            shows("visible-as")
            assertEquals(3, engine.shows.size)
            // The next one confirms: its ticket is received the usual way.
            says(Native.NEAR_CODE, "5566")
            shows("near-code")
            says(Native.NEAR_TICKET, ticket)
            assertEquals(listOf(ticket), engine.received)
            assertEquals("5566", Nearby.agreed?.second)
            gone("near-code")
            assertEquals(engine.shows, engine.stopped)
            // The offer page has the code on it.
            engine.transfer!!.onEvent(engine.handle + 1, Native.OFFER, null, null, 0, 0)
            instrumentation.waitForIdleSync()
            shows("offer-code")
            compose.onNodeWithTag("offer-code").assertTextEquals(context.getString(R.string.offer_code, "5566"))
        }
    }

    /** After codes that nobody confirmed the engine shows no new one for a while, and the page says so. */
    @Test
    fun theReceiverSaysWhenItShowsNoNewCodeForAWhile() {
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("tab-receive").performClick()
            shows("visible-as")
            says(Native.NEAR_CODE, "0421")
            shows("near-code")
            says(Native.NEAR_ENDED, "refused")
            gone("near-code")
            assertEquals(0, compose.onAllNodes(hasTestTag("near-quiet")).fetchSemanticsNodes().size)
            says(Native.NEAR_CODE, "5566")
            shows("near-code")
            says(Native.NEAR_ENDED, "refused", a = 88)
            shows("near-quiet")
            compose.onNodeWithTag("near-quiet").assertTextEquals(context.getString(R.string.near_quiet))
            // Leaving the page and coming back starts anew.
            compose.onNodeWithTag("tab-send").performClick()
            compose.onNodeWithTag("tab-receive").performClick()
            shows("visible-as")
            assertEquals(false, Nearby.quiet)
        }
    }

    @Test
    fun theReceivePageIsAsBeforeWhenItCannotStart() {
        use(Played(starts = false))
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("tab-receive").performClick()
            shows("receive-scan")
            compose.onNodeWithTag("receive-paste").assertExists()
            assertEquals(0, compose.onAllNodes(hasTestTag("visible-as")).fetchSemanticsNodes().size)
        }
    }
}
