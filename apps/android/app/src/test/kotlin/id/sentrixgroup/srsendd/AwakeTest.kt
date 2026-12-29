package id.sentrixgroup.srsendd

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The locks are held while bytes move and let go in every other case, on both sides. */
class AwakeTest {
    private val said = ArrayList<String>()
    private var now = 100_000L
    private var timer: (() -> Unit)? = null
    private var cancelled = 0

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
        }
        Awake.clock = { now }
        Awake.later = { _, block ->
            timer = block
            val cancel = {
                cancelled++
                timer = null
            }
            cancel
        }
    }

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
        assertEquals(listOf("hold ${Awake.LIMIT}"), said)
        // More bytes soon after: nothing new is asked of the system.
        now += 1_000
        s.apply(Native.PROGRESS, null, null, 20, 1000)
        assertEquals(1, said.size)
        // Later it is renewed, and the old end is taken back.
        now += Awake.RENEW
        s.apply(Native.PROGRESS, null, null, 30, 1000)
        assertEquals(listOf("hold ${Awake.LIMIT}", "hold ${Awake.LIMIT}"), said)
        assertEquals(1, cancelled)
        // The same number of bytes again is not moving.
        now += Awake.RENEW
        s.apply(Native.PROGRESS, null, null, 30, 1000)
        assertEquals(2, said.size)
    }

    @Test
    fun withNoMoreBytesItEndsByItself() {
        moving(sending = false)
        timer!!.invoke()
        assertFalse(Awake.on)
        assertEquals("release", said.last())
    }

    @Test
    fun everyEndAndEveryWaitLetsGoOnBothSides() {
        val ends = listOf<Pair<String, (Session) -> Unit>>(
            "done" to { it.apply(Native.DONE, null, null, 1, 1000) },
            "failed" to { it.apply(Native.FAILED, "x", null, Native.FAILURE, 0) },
            "cancelled by the other side" to { it.apply(Native.FAILED, null, null, Native.CANCELLED, 0) },
            "stopped here" to { it.apply(Native.FAILED, null, null, Native.STOPPED, 0) },
            "the other device left" to { it.apply(Native.LEFT, null, null, 0, 0) },
            "the connection is lost" to { it.apply(Native.RECONNECTING, null, null, 1, 0) },
            "waiting for the other device" to { it.apply(Native.WAITING, null, null, 1, 0) },
            "freed for another device" to { it.apply(Native.RELEASED, null, null, 0, 0) },
        )
        for (sending in listOf(true, false)) {
            for ((name, end) in ends) {
                said.clear()
                val s = moving(sending)
                end(s)
                assertFalse("$name, sending $sending", Awake.on)
                assertEquals("$name, sending $sending", listOf("hold ${Awake.LIMIT}", "release"), said)
                assertEquals("$name: the timer is taken back", null, timer)
            }
        }
    }

    @Test
    fun aTransferThatComesBackHoldsAgain() {
        val s = moving(sending = false)
        s.apply(Native.RECONNECTING, null, null, 1, 0)
        assertFalse(Awake.on)
        s.apply(Native.PROGRESS, null, null, 50, 1000)
        assertTrue(Awake.on)
        assertEquals(listOf("hold ${Awake.LIMIT}", "release", "hold ${Awake.LIMIT}"), said)
    }

    @Test
    fun releasingTwiceAsksTheSystemOnce() {
        moving(sending = true)
        Awake.release()
        Awake.release()
        assertEquals(1, said.count { it == "release" })
    }
}
