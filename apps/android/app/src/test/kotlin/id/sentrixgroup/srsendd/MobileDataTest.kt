package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Remembers what the app asked the library to do. */
private class Recorder : Engine {
    val received = ArrayList<String>()
    val stopped = ArrayList<Long>()
    val held = ArrayList<Pair<Long, Boolean>>()
    private var next = 1L

    override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long = next++

    override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long {
        received += ticket
        return next++
    }

    override fun answer(handle: Long, accept: Boolean) {}

    override fun stop(handle: Long) {
        stopped += handle
    }

    override fun release(handle: Long) {}

    override fun hold(handle: Long, held: Boolean) {
        this.held += handle to held
    }
}

/** Issue #109: a transfer never moves to mobile data without a yes. */
class MobileDataTest {
    private lateinit var engine: Recorder
    private lateinit var root: File

    @Before
    fun setUp() {
        engine = Recorder()
        Transfers.engine = engine
        Transfers.onMain = { it() }
        Transfers.onWorker = { it() }
        root = Files.createTempDirectory("srsendd-test").toFile()
        Transfers.sendRoot = File(root, "send").apply { mkdirs() }
        Transfers.shotRoot = File(root, "shots").apply { mkdirs() }
        Transfers.pendingShot = null
        Transfers.receivePaths = { "out" to "data" }
        Link.cellular = false
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.busy = false
    }

    @After
    fun tearDown() {
        Link.cellular = false
        Transfers.clear()
        root.deleteRecursively()
    }

    private fun network(cellular: Boolean) {
        Link.cellular = cellular
        Transfers.mobileDataCheck()
    }

    /** A receiver whose offer was accepted on Wi-Fi and that has 400 of 1000 bytes. */
    private fun receiving(): Session {
        assertTrue(Transfers.beginReceive("srs2endpointaaaa", "out", "data"))
        val s = Transfers.current!!
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.PROGRESS, null, null, 400, 1000)
        return s
    }

    @Test
    fun theRuleAsksOnlyWhenDataWouldMoveOverMobileDataWithoutAYes() {
        // cellular, allowed, sending, accepted, active
        assertTrue("a running receive", MobileData.mustAsk(true, false, false, true, true))
        assertTrue("a sender that waits", MobileData.mustAsk(true, false, true, false, true))
        assertFalse("Wi-Fi", MobileData.mustAsk(false, false, false, true, true))
        assertFalse("started on mobile data, or a yes", MobileData.mustAsk(true, true, false, true, true))
        assertFalse("an offer nobody accepted", MobileData.mustAsk(true, false, false, false, true))
        assertFalse("over", MobileData.mustAsk(true, false, true, true, false))
        assertEquals(600L, MobileData.left(1000, 400, 0))
        assertEquals("before the engine told a size", 900L, MobileData.left(0, 0, 900))
        assertEquals(0L, MobileData.left(10, 20, 0))
    }

    /** The engine says that the other device is not on a network of this phone. */
    private fun far(s: Session) = s.apply(Native.ONLY_FAR, null, null, 0, 0)

    @Test
    fun aSenderThatFallsToMobileDataIsKeptToItsOwnNetworksAndNobodyIsAsked() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        assertEquals(listOf(s.handle to true), engine.held)
        assertNull("a receiver on the hotspot of this phone needs no yes", Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        assertTrue("held, not cancelled", engine.stopped.isEmpty())
        // The same news again changes nothing.
        network(cellular = true)
        assertEquals(1, engine.held.size)
    }

    @Test
    fun theQuestionComesWhenTheOtherDeviceIsNotOnANetworkOfThisPhone() {
        val s = Transfers.sendText("hello")!!
        far(s)
        assertNull("not held: nothing to ask", Transfers.mobileQuestion)
        network(cellular = true)
        far(s)
        assertTrue(s.waitingWifi)
        assertTrue("the question is up", Transfers.mobileQuestion != null)
        assertTrue(engine.stopped.isEmpty())
    }

    /** M2 of the review: the question does not stay when there is nothing left to ask. */
    @Test
    fun theQuestionGoesAwayWhenTheOtherDeviceIsThereAgainOrTheTransferIsOver() {
        val s = receiving()
        network(cellular = true)
        far(s)
        assertTrue(Transfers.mobileQuestion != null)
        // The sender came onto the hotspot: connected, and data moves.
        s.apply(Native.CONNECTED, null, null, 0, 0)
        assertNull(Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        assertTrue("still kept to the phone's networks", s.localOnly)
        // Gone again: asked again.
        far(s)
        assertEquals(600L, Transfers.mobileQuestion)
        s.apply(Native.PROGRESS, null, null, 500, 1000)
        assertNull(Transfers.mobileQuestion)
        far(s)
        assertTrue(Transfers.mobileQuestion != null)
        // The engine gave up: nothing to continue, nothing to ask.
        s.apply(Native.FAILED, null, null, Native.LOST, 0)
        assertNull(Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        Transfers.stopOnMobile()
        assertTrue("Stop has nothing to stop", engine.stopped.isEmpty())
    }

    @Test
    fun theEngineIsToldTheNetworksBeforeATransferIsKeptAndWhileItRuns() {
        var told = 0
        val later = ArrayList<Runnable>()
        Transfers.networks = { told++ }
        Transfers.later = { _, run -> later += run }
        try {
            val s = receiving()
            val before = told
            network(cellular = true)
            assertTrue("told before the hold", told > before)
            assertEquals(listOf(s.handle to true), engine.held)
            // Every few seconds while it runs: a hotspot that is switched on is no news from Android.
            assertEquals(1, later.size)
            val now = told
            later.removeAt(0).run()
            assertEquals(now + 1, told)
            assertEquals("and again", 1, later.size)
            network(cellular = false)
            val free = told
            later.removeAt(0).run()
            assertEquals("also when it is not kept: the sender says only its own networks", free + 1, told)
            s.apply(Native.FAILED, null, null, Native.LOST, 0)
            val after = told
            later.removeAt(0).run()
            assertEquals("not when nothing runs", after, told)
            assertTrue(later.isEmpty())
        } finally {
            Transfers.networks = {}
            Transfers.later = { _, _ -> }
        }
    }

    @Test
    fun aYesLetsTheSenderGoOnAndIsNotAskedAgain() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        far(s)
        Transfers.continueOnMobile()
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertNull(Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        network(cellular = false)
        network(cellular = true)
        far(s)
        assertEquals("not held a second time", 2, engine.held.size)
        assertNull("no second question for this transfer", Transfers.mobileQuestion)
    }

    @Test
    fun aSenderMayUseEverythingWhenWifiIsBackAndIsKeptAgainTheNextTime() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        far(s)
        network(cellular = false)
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertNull(Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        assertFalse("Wi-Fi coming back is not a yes", s.mobileAllowed)
        network(cellular = true)
        assertEquals(s.handle to true, engine.held.last())
        assertNull("asked only when the other device is far again", Transfers.mobileQuestion)
        far(s)
        assertTrue(Transfers.mobileQuestion != null)
    }

    @Test
    fun aTransferStartedOnMobileDataIsNeverAsked() {
        Link.cellular = true
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        network(cellular = false)
        network(cellular = true)
        far(s)
        assertTrue(engine.held.isEmpty())
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aNoCancelsASender() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        far(s)
        Transfers.stopOnMobile()
        assertEquals(listOf(s.handle), engine.stopped)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aReceiverThatFallsToMobileDataGoesOnOnItsOwnNetworksAndIsNotStopped() {
        val s = receiving()
        network(cellular = true)
        assertEquals(listOf(s.handle to true), engine.held)
        assertTrue("not stopped: on a hotspot it goes on", engine.stopped.isEmpty())
        assertNull(Transfers.mobileQuestion)
        far(s)
        assertEquals("told what is left", 600L, Transfers.mobileQuestion)
        assertTrue(s.waitingWifi)
        assertTrue(engine.stopped.isEmpty())
    }

    @Test
    fun anOfferThatIsNotAcceptedYetIsNotKept() {
        assertTrue(Transfers.beginReceive("srs2endpointaaaa", "out", "data"))
        val s = Transfers.current!!
        network(cellular = true)
        assertTrue(engine.held.isEmpty())
        // Accepted a moment after the phone fell to mobile data, with no yes on mobile data: kept at once.
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        assertEquals(listOf(s.handle to true), engine.held)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aYesLetsTheSameReceiveGoOn() {
        val s = receiving()
        network(cellular = true)
        far(s)
        Transfers.continueOnMobile()
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertEquals("the same receive, not dialled again", 1, engine.received.size)
        assertTrue(s.mobileAllowed)
        assertFalse(s.waitingWifi)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aReceiveMayUseEverythingWhenWifiIsBack() {
        val s = receiving()
        network(cellular = true)
        far(s)
        network(cellular = false)
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertFalse("Wi-Fi coming back is not a yes", s.mobileAllowed)
        assertNull(Transfers.mobileQuestion)
        assertEquals(1, engine.received.size)
    }

    @Test
    fun newsOfTheNetworkAfterAYesDoesNotAskAgain() {
        val s = receiving()
        network(cellular = true)
        far(s)
        Transfers.continueOnMobile()
        // Android reports the same mobile network again, as it does when the signal changes.
        network(cellular = true)
        far(s)
        assertNull("the yes stands", Transfers.mobileQuestion)
        assertEquals("not kept a second time", 2, engine.held.size)
        assertTrue(engine.stopped.isEmpty())
    }

    @Test
    fun aYesIsKeptWhenTheReceiveIsContinuedByHandWithoutMobileData() {
        val s = receiving()
        network(cellular = true)
        far(s)
        Transfers.continueOnMobile()
        // No network at all, the receive is lost, and the person continues it before mobile data is back.
        network(cellular = false)
        s.apply(Native.FAILED, null, null, Native.LOST, 0)
        assertTrue(Transfers.retry("out", "data"))
        val next = Transfers.current!!
        assertTrue(next !== s)
        assertTrue("the yes was for the transfer", next.mobileAllowed)
        next.apply(Native.ACCEPTED, null, null, 400, 0)
        network(cellular = true)
        far(next)
        assertNull(Transfers.mobileQuestion)
        assertFalse(engine.held.any { it.first == next.handle })
    }

    @Test
    fun wifiThatIsGoneAgainAsksAgain() {
        val s = receiving()
        network(cellular = true)
        far(s)
        network(cellular = false)
        network(cellular = true)
        assertNull("the old question is gone", Transfers.mobileQuestion)
        far(s)
        assertTrue(Transfers.mobileQuestion != null)
        Transfers.continueOnMobile()
        assertEquals(s.handle to false, engine.held.last())
    }

    @Test
    fun aNoStopsTheReceiveAndItCanBeContinuedByHand() {
        val s = receiving()
        network(cellular = true)
        far(s)
        Transfers.stopOnMobile()
        assertEquals(listOf(s.handle), engine.stopped)
        assertNull(Transfers.mobileQuestion)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        network(cellular = false)
        assertEquals("not dialled again", 1, engine.received.size)
        assertTrue("it can still be continued by hand", s.continuable())
    }
}
