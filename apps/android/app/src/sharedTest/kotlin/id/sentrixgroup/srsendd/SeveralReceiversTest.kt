package id.sentrixgroup.srsendd

import android.app.Notification
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A send to several devices nearby in the real app, with an engine that is played by the test. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class SeveralReceiversTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    // A name of its own for each run: no run finds the file of another.
    private val file = File(context.cacheDir, "several-trusted-${UUID.randomUUID()}.bin")

    private fun secret(n: Int) = ByteArray(Trusted.SECRET) { n.toByte() }

    private class Played : Engine {
        val sends = ArrayList<Native.Listener>()
        var near: Native.Listener? = null
        var handle = 0L
        val asked = ArrayList<String>()
        val nearAnswers = ArrayList<String?>()
        val stopped = ArrayList<Int>()
        val held = ArrayList<Boolean>()

        /** The handle of a send is its place, counted from 1. Nearby has others. */
        private var next = 100L

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
            sends += listener
            return sends.size.toLong()
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long = 0

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {
            stopped += handle.toInt()
        }

        override fun release(handle: Long) {}

        override fun hold(handle: Long, held: Boolean) {
            this.held += held
        }

        override fun nearFind(listener: Native.Listener, known: Array<ByteArray>): Long {
            near = listener
            handle = next++
            return handle
        }

        override fun nearAsk(handle: Long, id: String) {
            asked += id
        }

        override fun nearAnswer(handle: Long, ticket: String?) {
            nearAnswers += ticket
        }
    }

    private val engine = Played()

    @Before
    fun played() = instrumentation.runOnMainSync {
        Transfers.clear()
        Nearby.stop()
        Transfers.engine = engine
        Trusted.use(file)
        Link.cellular = false
    }

    @After
    fun real() {
        instrumentation.runOnMainSync {
            Link.cellular = false
            Transfers.clear()
            Nearby.stop()
            Transfers.engine = NativeEngine
            Trusted.init(context.noBackupFilesDir)
        }
        file.delete()
    }

    private fun text(id: Int, vararg args: Any) = context.getString(id, *args)

    /** Made up, one for each send. */
    private fun ticket(send: Int) = "made-up-$send"

    private fun send(n: Int, kind: Int, text: String? = null, a: Long = 0, b: Long = 0) {
        engine.sends[n - 1].onEvent(n.toLong(), kind, text, null, a, b)
        instrumentation.waitForIdleSync()
    }

    private fun near(kind: Int, text: String? = null, extra: String? = null, a: Long = 0) {
        engine.near!!.onEvent(engine.handle, kind, text, extra, a, 0)
        instrumentation.waitForIdleSync()
    }

    private fun there(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun shows(tag: String) = compose.waitUntil(10_000) { there(tag) }

    private fun gone(tag: String) = compose.waitUntil(10_000) { !there(tag) }

    private fun tap(tag: String) {
        shows(tag)
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun back() = compose.onNodeWithContentDescription(text(R.string.back)).performClick()

    private fun states() = compose.onAllNodesWithTag("receiver-state").fetchSemanticsNodes().map { node ->
        node.config[androidx.compose.ui.semantics.SemanticsProperties.Text].joinToString("") { it.text }
    }

    /** The device [name] is tapped, its code is the same, and it gets the ticket of the send [n]. */
    private fun give(n: Int, name: String) {
        near(Native.NEAR_LIST, extra = "id-$name\t$name\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421")
        shows("code-same")
        compose.onNodeWithTag("code-same").performClick()
        assertEquals(ticket(n), engine.nearAnswers.last())
        engine.near!!.onSecret(engine.handle, secret(n))
        near(Native.NEAR_SENT)
    }

    private fun first(scenario: ActivityScenario<MainActivity>) {
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        send(1, Native.TICKET, ticket(1))
        shows("near-looking")
        give(1, "Budi")
        send(1, Native.CONNECTED)
        shows("add-receiver")
    }

    /** The list for one more receiver. Its search has begun once the page is there. */
    private fun adding() {
        tap("add-receiver")
        shows("add-not-listed")
    }

    private fun second() {
        adding()
        send(2, Native.TICKET, ticket(2))
        give(2, "Ani")
        shows("group-count")
    }

    private fun launched(test: (ActivityScenario<MainActivity>) -> Unit) =
        ActivityScenario.launch(MainActivity::class.java).use(test)

    @Test
    fun aSecondReceiverGetsARowAndATicketOfItsOwn() = launched { scenario ->
        first(scenario)
        send(1, Native.ACCEPTED)
        send(1, Native.PROGRESS, a = 40, b = 100)
        adding()
        // Nothing can be handed over before the ticket is there.
        near(Native.NEAR_LIST, extra = "id-Budi\tBudi\nid-Ani\tAni\nid-other\tBudi\n")
        compose.onAllNodesWithTag("near-device")[1].assertIsNotEnabled()
        send(2, Native.TICKET, ticket(2))
        assertFalse("the QR code is for one receiver", there("show-qr"))
        // The one that is receiving cannot be picked, and one with its name is marked.
        compose.onAllNodesWithTag("near-device")[0].assertIsNotEnabled()
        compose.onAllNodesWithTag("near-state", useUnmergedTree = true)[0].assertTextEquals(text(R.string.near_getting))
        compose.onAllNodesWithTag("near-state", useUnmergedTree = true)[1].assertTextEquals(text(R.string.same_network))
        compose.onAllNodesWithTag("near-state", useUnmergedTree = true)[2].assertTextEquals(text(R.string.near_name_getting))
        give(2, "Ani")
        shows("group-count")
        assertEquals(listOf<String?>(ticket(1), ticket(2)), engine.nearAnswers)
        assertEquals(listOf(text(R.string.sending), text(R.string.receiver_waiting)), states())
        compose.onAllNodesWithTag("receiver-percent")[0].assertTextEquals("40%")
        compose.onNodeWithTag("group-count").assertTextEquals(text(R.string.group_count, 0, 2))
        assertTrue("nothing was stopped", engine.stopped.isEmpty())
        send(2, Native.ACCEPTED)
        send(2, Native.LEFT)
        assertEquals(listOf(text(R.string.sending), text(R.string.receiver_lost)), states())
    }

    @Test
    fun eachOfferToTrustBelongsToItsOwnDevice() = launched { scenario ->
        first(scenario)
        second()
        shows("trust-panel")
        compose.onNodeWithTag("trust-title").assertTextEquals(text(R.string.trust_question, "Budi"))
        tap("trust-close")
        compose.onNodeWithTag("trust-title").assertTextEquals(text(R.string.trust_question, "Ani"))
        tap("trust-yes")
        shows("trust-stored")
        assertEquals("Ani", Trusted.devices.single().name)
        assertArrayEquals(secret(2), Trusted.devices.single().secret)
        tap("trust-close")
        gone("trust-panel")
    }

    @Test
    fun theEndSaysWhoHasItAndADeclinedOneCanBePickedAgain() = launched { scenario ->
        first(scenario)
        second()
        send(1, Native.DONE)
        shows("stop-all")
        send(2, Native.FAILED, "x", Native.DECLINED)
        shows("close")
        compose.onNodeWithTag("group-count").assertTextEquals(text(R.string.group_count, 1, 2))
        assertEquals(listOf(text(R.string.done_bar), text(R.string.receiver_declined)), states())
        tap("trust-close")
        tap("trust-close")
        adding()
        send(3, Native.TICKET, ticket(3))
        give(3, "Ani")
        shows("stop-all")
        assertEquals("in the place of the first try", listOf(text(R.string.done_bar), text(R.string.receiver_waiting)), states())
        send(3, Native.DONE)
        shows("close")
        compose.onNodeWithTag("group-count").assertTextEquals(text(R.string.group_count, 2, 2))
        compose.onNodeWithTag("close").performClick()
        shows("tab-send")
        assertNull(Transfers.current)
    }

    @Test
    fun stoppingOneOrAllAsksAndBackDoesToo() = launched { scenario ->
        first(scenario)
        second()
        for (n in 1..2) {
            send(n, Native.ACCEPTED)
            send(n, Native.PROGRESS, a = 10, b = 100)
        }
        compose.onNodeWithContentDescription(text(R.string.stop_receiver, "Ani")).performScrollTo().performClick()
        shows("keep-going")
        compose.onNodeWithTag("keep-going").performClick()
        gone("keep-going")
        assertTrue(engine.stopped.isEmpty())
        compose.onNodeWithContentDescription(text(R.string.stop_receiver, "Ani")).performScrollTo().performClick()
        shows("confirm-cancel")
        compose.onNodeWithTag("confirm-cancel").performClick()
        assertEquals(listOf(2), engine.stopped)
        send(2, Native.FAILED, "x", Native.CANCELLED)
        assertEquals(listOf(text(R.string.sending), text(R.string.receiver_stopped)), states())
        back()
        shows("confirm-cancel")
        assertEquals("only asked", listOf(2), engine.stopped)
        compose.onNodeWithTag("confirm-cancel").performClick()
        assertTrue(1 in engine.stopped)
        send(1, Native.FAILED, "x", Native.CANCELLED)
        // The page stays and sums up. Nothing runs: back leaves.
        shows("close")
        back()
        shows("tab-send")
    }

    @Test
    fun backFromTheListAndATurnedScreenLeaveTheTransfersAlone() = launched { scenario ->
        first(scenario)
        adding()
        scenario.recreate()
        shows("add-not-listed")
        val spare = engine.sends.size
        send(spare, Native.TICKET, ticket(spare))
        near(Native.NEAR_LIST, extra = "id-Ani\tAni\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421")
        shows("near-code")
        back()
        shows("add-not-listed")
        assertEquals("nothing went to it", listOf(ticket(1), null), engine.nearAnswers)
        back()
        shows("stop")
        assertFalse(1 in engine.stopped)
        assertEquals(1, Transfers.sessions.size)
    }

    @Test
    fun aHandoverThatFailsGivesTheNextTryAnotherTicket() = launched { scenario ->
        first(scenario)
        adding()
        send(2, Native.TICKET, ticket(2))
        near(Native.NEAR_LIST, extra = "id-Ani\tAni\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421")
        shows("code-same")
        compose.onNodeWithTag("code-same").performClick()
        near(Native.NEAR_ENDED, "gone")
        shows("near-failed")
        compose.onNodeWithTag("near-failed").assertTextEquals(text(R.string.add_failed))
        assertEquals(listOf(2), engine.stopped)
        send(3, Native.TICKET, ticket(3))
        give(3, "Ani")
        shows("group-count")
        assertEquals(listOf<String?>(ticket(1), ticket(2), ticket(3)), engine.nearAnswers)
        assertEquals(2, Transfers.sessions.size)
    }

    /** For the first receiver too: what was handed over or shown is used up, and the same device can be tapped again. */
    @Test
    fun theFirstReceiverNeverGetsATicketThatWasShownOrHandedOver() = launched { scenario ->
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        send(1, Native.TICKET, ticket(1))
        tap("show-qr")
        shows("copy-link")
        back()
        shows("near-looking")
        send(2, Native.TICKET, ticket(2))
        near(Native.NEAR_LIST, extra = "id-Budi\tBudi\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421")
        assertTrue("the link works until a device is chosen", engine.stopped.isEmpty())
        shows("code-same")
        compose.onNodeWithTag("code-same").performClick()
        assertEquals(listOf(1), engine.stopped)
        near(Native.NEAR_ENDED, "gone")
        shows("near-failed")
        send(3, Native.TICKET, ticket(3))
        give(3, "Budi")
        assertEquals(listOf<String?>(ticket(2), ticket(3)), engine.nearAnswers)
        assertEquals(1, Transfers.sessions.size)
    }

    @Test
    fun aTrustedDeviceThatIsReceivingIsNotGivenItTwice() = launched { scenario ->
        instrumentation.runOnMainSync { assertTrue(Trusted.add("Budi", secret(1))) }
        scenario.onActivity { checkNotNull(Transfers.sendText("hello")) }
        send(1, Native.TICKET, ticket(1))
        shows("near-looking")
        near(Native.NEAR_LIST, extra = "id-1\tBudi\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421", a = 1)
        near(Native.NEAR_SENT)
        send(1, Native.CONNECTED)
        adding()
        send(2, Native.TICKET, ticket(2))
        // It shows itself again under a new id.
        near(Native.NEAR_LIST, extra = "id-2\tBudi\n")
        tap("near-device")
        near(Native.NEAR_CODE, "0421", a = 1)
        assertEquals("no ticket", listOf(ticket(1), null), engine.nearAnswers)
        compose.onNodeWithTag("near-state", useUnmergedTree = true).assertTextEquals(text(R.string.near_getting))
        compose.onNodeWithTag("near-device").assertIsNotEnabled()
        assertEquals(1, Transfers.sessions.size)
    }

    /** The question was behind the page of the transfer and never seen. */
    @Test
    fun theMobileDataQuestionShowsOverOneTransferAndOverSeveral() = launched { scenario ->
        fun network(cellular: Boolean) = scenario.onActivity {
            Link.cellular = cellular
            Transfers.mobileDataCheck()
        }
        first(scenario)
        network(cellular = true)
        // Kept to the networks of this phone: asked only when the receiver is not there.
        gone("mobile-question")
        send(1, Native.ONLY_FAR)
        shows("mobile-question")
        network(cellular = false)
        gone("mobile-question")
        second()
        engine.held.clear()
        network(cellular = true)
        send(2, Native.ONLY_FAR)
        shows("mobile-question")
        assertEquals(listOf(true, true), engine.held)
        compose.onNodeWithTag("mobile-continue").performClick()
        gone("mobile-question")
        assertEquals(listOf(true, true, false, false), engine.held)
    }

    @Test
    fun atEightALineSaysSoAndTheNotificationIsForAll() = launched { scenario ->
        first(scenario)
        second()
        for (n in 3..Transfers.MOST) {
            adding()
            send(n, Native.TICKET, ticket(n))
            give(n, "d$n")
            shows("group-count")
        }
        shows("group-full")
        compose.onNodeWithTag("group-full").assertTextEquals(text(R.string.group_full, Transfers.MOST))
        assertFalse(there("add-receiver"))
        send(1, Native.DONE)
        send(2, Native.ACCEPTED)
        send(2, Native.PROGRESS, a = 50, b = 100)
        val note = TransferService.build(context, Transfers.sessions).extras
        assertEquals("50%, " + text(R.string.group_count, 1, Transfers.MOST), note.getCharSequence(Notification.EXTRA_TEXT).toString())
    }
}
