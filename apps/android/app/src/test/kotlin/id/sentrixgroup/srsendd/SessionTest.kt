package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SessionTest {
    // org.json is only a stub in plain JVM tests: parsing is tested on a device, see SummaryTest.
    private val summary = "{}"

    @Test
    fun theRouteIsWifiOnlyForALocalPeer() {
        val s = Session(sending = false)
        assertNull(s.route)
        s.apply(Native.PATH, null, null, 0, 0)
        assertNull(s.route)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        assertEquals(Session.Route.WiFi, s.route)
        s.apply(Native.PEER_NETWORK, null, null, 0, 0)
        assertEquals(Session.Route.Internet, s.route)
        s.apply(Native.PATH, null, null, 1, 0)
        assertEquals(Session.Route.Relay, s.route)
    }

    @Test
    fun theLogSaysTheRouteOnceAndAgainWhenItChanges() {
        val s = Session(sending = false)
        s.apply(Native.PATH, null, null, 0, 0)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        assertEquals(1, s.log.count { it is Entry.Route })
        s.apply(Native.PATH, null, null, 1, 0)
        assertEquals(2, s.log.count { it is Entry.Route })
    }

    @Test
    fun doneIsOnlyTheCoresDone() {
        val s = Session(sending = false)
        s.apply(Native.OFFER, null, summary, 0, 0)
        assertEquals(Phase.Offered, s.phase)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.PROGRESS, null, null, 10, 10)
        assertEquals(100, s.percent)
        assertEquals(Phase.Running, s.phase)
        s.apply(Native.DONE, null, null, 2, 10)
        assertEquals(Phase.Done, s.phase)
        assertEquals(2L, s.files)
    }

    @Test
    fun aFailureKeepsTheCoresWords() {
        val s = Session(sending = true)
        s.apply(Native.FAILED, "the receiver did not come back", null, Native.LOST, 0)
        assertEquals(Phase.Failed, s.phase)
        assertEquals("the receiver did not come back", s.message)
        assertEquals(Native.LOST, s.failure)
    }

    @Test
    fun reconnectingShowsAndClears() {
        val s = Session(sending = false)
        s.apply(Native.PROGRESS, null, null, 5, 10)
        s.apply(Native.RECONNECTING, null, null, 2, 0)
        assertEquals(2, s.reconnecting)
        s.apply(Native.PROGRESS, null, null, 6, 10)
        assertEquals(0, s.reconnecting)
    }

    @Test
    fun anOfferOfTheWrongShapeIsIgnoredNotFatal() {
        assertNull(Summary.parse("{"))
        assertNull(Summary.parse(null))
    }
}
