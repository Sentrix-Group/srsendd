package id.sentrixgroup.srsendd

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The locks are held while bytes move and while a lost connection is tried again, on both sides, and never after that. */
class AwakeTest {
    private val said = ArrayList<String>()

    /** Each time the Wi-Fi was told to hear everybody, or to stop. */
    private val heard = ArrayList<Boolean>()
    private var now = 100_000L

    /** The timers that run: how long, and what they do. */
    private val timers = ArrayList<Pair<Long, () -> Unit>>()

    @Before
    fun setUp() {
        Awake.release()
        Awake.locks = object : Awake.Locks {
            override fun hold(millis: Long) {
                said += "hold $millis"
            }

            override fun release() {
                said += "release"
            }

            override fun hear(on: Boolean) {
                heard += on
            }
        }
        heard.clear()
        Awake.clock = { now }
        Awake.later = { millis, block ->
            val timer = millis to block
            timers += timer
            val cancel: () -> Unit = { timers.removeAll { it === timer } }
            cancel
        }
    }

    private fun timeIsUp(millis: Long) = timers.single { it.first == millis }.second()

    @After
    fun tearDown() {
        Awake.release()
        Awake.locks = null
    }

    /** A transfer of this side that was accepted and has moved its first bytes. */
    private fun moving(sending: Boolean): Session {
        val s = Session(sending)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        assertFalse("accepted is not moving yet", Awake.on)
        s.apply(Native.PROGRESS, null, null, 10, 1000)
        assertTrue(Awake.on)
        return s
    }

    @Test
    fun movingBytesHoldAndRenewAndStandingStillDoesNot() {
        val s = moving(sending = true)
        assertEquals(listOf("hold ${Awake.WAIT}"), said)
        // More bytes soon after: nothing new is asked of the system.
        now += 1_000
        s.apply(Native.PROGRESS, null, null, 20, 1000)
        assertEquals(1, said.size)
        // Later it is renewed, and the old end is taken back.
        now += Awake.RENEW
        s.apply(Native.PROGRESS, null, null, 30, 1000)
        assertEquals(listOf("hold ${Awake.WAIT}", "hold ${Awake.WAIT}"), said)
        assertEquals("one timer for the screen, one for the locks", 2, timers.size)
        // The same number of bytes again is not moving.
        now += Awake.RENEW
        s.apply(Native.PROGRESS, null, null, 30, 1000)
        assertEquals(2, said.size)
    }

    @Test
    fun inASilenceTheScreenGoesOffAndTheLocksStay() {
        moving(sending = false)
        timeIsUp(Awake.LIMIT)
        assertFalse(Awake.on)
        assertTrue("the receiver learns of the loss only after 30 seconds", Awake.held)
        // No end was ever reported: the locks end all the same.
        timeIsUp(Awake.WAIT)
        assertFalse(Awake.held)
        assertEquals("release", said.last())
    }

    @Test
    fun everyEndLetsGoOnBothSides() {
        val ends = listOf<Pair<String, (Session) -> Unit>>(
            "done" to { it.apply(Native.DONE, null, null, 1, 1000) },
            "failed" to { it.apply(Native.FAILED, "x", null, Native.FAILURE, 0) },
            "cancelled by the other side" to { it.apply(Native.FAILED, null, null, Native.CANCELLED, 0) },
            "stopped here" to { it.apply(Native.FAILED, null, null, Native.STOPPED, 0) },
            "nobody has connected yet" to { it.apply(Native.WAITING, null, null, 1, 0) },
            "freed for another device" to { it.apply(Native.RELEASED, null, null, 0, 0) },
        )
        for (sending in listOf(true, false)) {
            for ((name, end) in ends) {
                said.clear()
                val s = moving(sending)
                end(s)
                assertFalse("$name, sending $sending", Awake.on)
                assertFalse("$name, sending $sending", Awake.held)
                assertEquals("$name, sending $sending", listOf("hold ${Awake.WAIT}", "release"), said)
                assertTrue("$name: no timer is left", timers.isEmpty())
            }
        }
    }

    /** The connection of a moving transfer is lost, as each side is told. */
    private fun lost(sending: Boolean): Session {
        val s = moving(sending)
        if (sending) s.apply(Native.LEFT, null, null, 0, 0) else s.apply(Native.RECONNECTING, null, null, 1, 0)
        assertTrue("still held, sending $sending", Awake.held)
        assertFalse("the screen may go off, sending $sending", Awake.on)
        assertFalse(said.contains("release"))
        return s
    }

    @Test
    fun aLostConnectionStaysHeldUntilTheTransferEnds() {
        for (sending in listOf(true, false)) {
            said.clear()
            val s = lost(sending)
            s.apply(Native.CONNECTED, null, null, 0, 0)
            s.apply(Native.ACCEPTED, null, null, 10, 0)
            assertTrue(Awake.held)
            s.apply(Native.PROGRESS, null, null, 50, 1000)
            assertTrue("the screen stays on again", Awake.on)
            assertFalse("never let go in between", said.contains("release"))
            s.apply(Native.DONE, null, null, 1, 1000)
            assertFalse(Awake.held)
            assertEquals("release", said.last())
        }
    }

    @Test
    fun theWifiHearsEverybodyOnlyWhileALostTransferLooksForTheOtherDevice() {
        for (sending in listOf(true, false)) {
            heard.clear()
            val s = moving(sending)
            assertTrue("not while data moves, sending $sending", heard.isEmpty())
            if (sending) s.apply(Native.LEFT, null, null, 0, 0) else s.apply(Native.RECONNECTING, null, null, 1, 0)
            assertEquals(listOf(true), heard)
            assertTrue(Awake.hearing)
            // Connected again is not enough: bytes are.
            s.apply(Native.CONNECTED, null, null, 0, 0)
            s.apply(Native.PROGRESS, null, null, 50, 1000)
            assertEquals(listOf(true, false), heard)
            if (sending) s.apply(Native.LEFT, null, null, 0, 0) else s.apply(Native.RECONNECTING, null, null, 1, 0)
            s.apply(Native.FAILED, null, null, Native.LOST, 0)
            assertEquals("the end stops it", listOf(true, false, true, false), heard)
            assertFalse(Awake.hearing)
        }
    }

    @Test
    fun aReceiveThatIsContinuedHearsUntilItHasItsSenderOrTheTimeIsUp() {
        val s = Session(sending = false)
        Awake.looking(s)
        assertEquals(listOf(true), heard)
        assertFalse("no other lock for it", Awake.held)
        // The sender has not answered yet: it still looks.
        s.apply(Native.WAITING, null, null, 1, 0)
        assertEquals(listOf(true), heard)
        timeIsUp(Awake.WAIT)
        assertEquals(listOf(true, false), heard)
        Awake.looking(s)
        s.apply(Native.FAILED, null, null, Native.LOST, 0)
        assertEquals(listOf(true, false, true, false), heard)
        assertTrue(timers.isEmpty())
    }

    @Test
    fun whenTheTimeToReconnectRunsOutItLetsGo() {
        for (sending in listOf(true, false)) {
            said.clear()
            val s = lost(sending)
            if (!sending) for (attempt in 2L..7L) s.apply(Native.RECONNECTING, null, null, attempt, 0)
            assertTrue(Awake.held)
            s.apply(Native.FAILED, null, null, Native.LOST, 0)
            assertFalse("sending $sending", Awake.held)
            assertEquals(1, said.count { it == "release" })
            assertTrue(timers.isEmpty())
        }
    }

    @Test
    fun aDeviceThatLeavesBeforeItAcceptedHoldsNothing() {
        val s = Session(sending = true)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.LEFT, null, null, 0, 0)
        assertFalse(Awake.held)
        assertTrue(said.isEmpty())
    }

    @Test
    fun releasingTwiceAsksTheSystemOnce() {
        moving(sending = true)
        Awake.release()
        Awake.release()
        assertEquals(1, said.count { it == "release" })
    }
}
