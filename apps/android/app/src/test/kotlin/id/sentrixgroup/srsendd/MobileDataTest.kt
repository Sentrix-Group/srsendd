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

    @Test
    fun aSenderThatFallsToMobileDataIsHeldAndAsked() {
        val s = Transfers.sendText("hello")!!
        assertNull(Transfers.mobileQuestion)
        network(cellular = true)
        assertEquals(listOf(s.handle to true), engine.held)
        assertTrue(s.waitingWifi)
        assertTrue("the question is up", Transfers.mobileQuestion != null)
        assertTrue("held, not cancelled", engine.stopped.isEmpty())
        // The same news again changes nothing.
        network(cellular = true)
        assertEquals(1, engine.held.size)
    }

    @Test
    fun aYesLetsTheSenderGoOnAndIsNotAskedAgain() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        Transfers.continueOnMobile()
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertNull(Transfers.mobileQuestion)
        assertFalse(s.waitingWifi)
        network(cellular = false)
        network(cellular = true)
        assertEquals("no second question for this transfer", 2, engine.held.size)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aSenderGoesOnByItselfWhenWifiIsBackAndIsAskedAgainTheNextTime() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        network(cellular = false)
        assertEquals(listOf(s.handle to true, s.handle to false), engine.held)
        assertNull(Transfers.mobileQuestion)
        assertFalse("Wi-Fi coming back is not a yes", s.mobileAllowed)
        network(cellular = true)
        assertEquals(s.handle to true, engine.held.last())
        assertTrue(Transfers.mobileQuestion != null)
    }

    @Test
    fun aTransferStartedOnMobileDataIsNeverAsked() {
        Link.cellular = true
        Transfers.sendText("hello")!!
        network(cellular = true)
        network(cellular = false)
        network(cellular = true)
        assertTrue(engine.held.isEmpty())
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aNoCancelsASender() {
        val s = Transfers.sendText("hello")!!
        network(cellular = true)
        Transfers.stopOnMobile()
        assertEquals(listOf(s.handle), engine.stopped)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aReceiverThatFallsToMobileDataIsStoppedAndToldWhatIsLeft() {
        val s = receiving()
        network(cellular = true)
        assertEquals("stopped the way the Stop button does", listOf(s.handle), engine.stopped)
        assertEquals(600L, Transfers.mobileQuestion)
        assertTrue(s.waitingWifi)
        assertTrue("a receiver is never held", engine.held.isEmpty())
    }

    @Test
    fun anOfferThatIsNotAcceptedYetIsNotStopped() {
        assertTrue(Transfers.beginReceive("srs2endpointaaaa", "out", "data"))
        val s = Transfers.current!!
        network(cellular = true)
        assertTrue(engine.stopped.isEmpty())
        assertNull(Transfers.mobileQuestion)
        // Accepted a moment after the phone fell to mobile data, with no yes on mobile data: stopped at once.
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        assertEquals(listOf(s.handle), engine.stopped)
        assertTrue(Transfers.mobileQuestion != null)
    }

    @Test
    fun aYesContinuesTheReceiveFromWhereItStopped() {
        val s = receiving()
        network(cellular = true)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        Transfers.continueOnMobile()
        assertEquals("dialled again with the same ticket", 2, engine.received.size)
        assertEquals(engine.received[0], engine.received[1])
        val next = Transfers.current!!
        assertTrue(next !== s)
        assertTrue(next.mobileAllowed)
        assertNull(Transfers.mobileQuestion)
        // The transfer that goes on is not stopped a second time.
        next.apply(Native.ACCEPTED, null, null, 400, 0)
        assertFalse(next.handle in engine.stopped)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun aReceiveGoesOnByItselfWhenWifiIsBack() {
        val s = receiving()
        network(cellular = true)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        network(cellular = false)
        assertEquals(2, engine.received.size)
        assertFalse("Wi-Fi coming back is not a yes", Transfers.current!!.mobileAllowed)
        assertNull(Transfers.mobileQuestion)
    }

    @Test
    fun anAnswerBeforeTheReceiveHasStoppedIsNotLost() {
        val s = receiving()
        network(cellular = true)
        Transfers.continueOnMobile()
        assertEquals("the old one is still stopping", 1, engine.received.size)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        assertEquals(2, engine.received.size)
        assertTrue(Transfers.current!!.mobileAllowed)
    }

    @Test
    fun newsOfTheNetworkAfterAYesDoesNotAskAgainWhileTheReceiveIsStillStopping() {
        val s = receiving()
        network(cellular = true)
        Transfers.continueOnMobile()
        // Android reports the same mobile network again, as it does when the signal changes.
        network(cellular = true)
        assertNull("the yes stands", Transfers.mobileQuestion)
        assertEquals("not stopped a second time", listOf(s.handle), engine.stopped)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        assertEquals("and it goes on", 2, engine.received.size)
        assertTrue(Transfers.current!!.mobileAllowed)
    }

    @Test
    fun aYesIsKeptWhenTheReceiveIsContinuedByHandWithoutMobileData() {
        val s = receiving()
        network(cellular = true)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        Transfers.continueOnMobile()
        // No network at all, the receive is lost, and the person continues it before mobile data is back.
        network(cellular = false)
        val lost = Transfers.current!!
        lost.apply(Native.ACCEPTED, null, null, 400, 0)
        lost.apply(Native.FAILED, null, null, Native.LOST, 0)
        assertTrue(Transfers.retry("out", "data"))
        val next = Transfers.current!!
        assertTrue("the yes was for the transfer", next.mobileAllowed)
        next.apply(Native.ACCEPTED, null, null, 400, 0)
        network(cellular = true)
        assertNull(Transfers.mobileQuestion)
        assertFalse(next.handle in engine.stopped)
    }

    @Test
    fun wifiThatIsBackBeforeTheReceiveHasStoppedContinuesIt() {
        val s = receiving()
        network(cellular = true)
        network(cellular = false)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        assertEquals(2, engine.received.size)
        assertFalse(Transfers.current!!.mobileAllowed)
    }

    @Test
    fun wifiThatIsGoneAgainAsksAgainAndStopEndsIt() {
        val s = receiving()
        network(cellular = true)
        network(cellular = false)
        network(cellular = true)
        assertTrue(Transfers.mobileQuestion != null)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        assertEquals("no yes yet", 1, engine.received.size)
        Transfers.continueOnMobile()
        assertEquals(2, engine.received.size)

        val next = Transfers.current!!
        next.apply(Native.ACCEPTED, null, null, 400, 0)
        next.goOnAllowed = true
        Transfers.stop()
        next.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        assertEquals("stopped by hand", 2, engine.received.size)
    }

    @Test
    fun aNoLeavesTheReceiveStoppedAlsoWhenWifiComesBack() {
        val s = receiving()
        network(cellular = true)
        s.apply(Native.FAILED, null, null, Native.STOPPED, 0)
        Transfers.stopOnMobile()
        network(cellular = false)
        assertEquals("not dialled again", 1, engine.received.size)
        assertTrue("it can still be continued by hand", s.continuable())
        assertNull(Transfers.mobileQuestion)
    }
}
