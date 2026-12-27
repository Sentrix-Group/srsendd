package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SessionTest {
    // org.json is only a stub in plain JVM tests: parsing is tested on a device, see SummaryTest.
    private val summary = "{}"

    @Test
    fun aSenderWaitsForTheOtherDeviceToAcceptUntilItDoes() {
        val s = Session(sending = true)
        assertEquals("nobody is there yet", false, s.awaitingAccept)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        assertEquals("connected, not accepted", true, s.awaitingAccept)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        assertEquals("accepted: it moves", false, s.awaitingAccept)
        assertEquals(Phase.Running, s.phase)
    }

    @Test
    fun aSenderSaysThatItsReceiverIsGoneUntilItIsBack() {
        val s = Session(sending = true)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.LEFT, null, null, 0, 0)
        assertEquals("it had not accepted", false, s.away)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.LEFT, null, null, 0, 0)
        assertEquals(true, s.away)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        assertEquals(false, s.away)
    }

    @Test
    fun theNameOfTheOtherDeviceIsKeptClean() {
        val s = Session(sending = false)
        assertNull(s.peer)
        s.apply(Native.PEER, "Google\u202e Pixel 8\n", null, 0, 0)
        assertEquals("Google Pixel 8", s.peer)
        s.apply(Native.PEER, "x".repeat(50), null, 0, 0)
        assertEquals("x".repeat(32), s.peer)
    }

    @Test
    fun aReceiverNeverWaitsForTheOtherDeviceToAccept() {
        val s = Session(sending = false)
        s.apply(Native.CONNECTED, null, null, 0, 0)
        assertEquals(false, s.awaitingAccept)
    }

    @Test
    fun onlyAPathThatLeavesTheNetworkIsFarApart() {
        val s = Session(sending = false)
        assertEquals("nothing known yet", false, s.farApart)
        s.apply(Native.PATH, null, null, 0, 0)
        assertEquals("direct, and where the other device is was not told yet", false, s.farApart)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        assertEquals("the same network", false, s.farApart)
        s.apply(Native.PEER_NETWORK, null, null, 0, 0)
        assertEquals("direct over the internet", true, s.farApart)
        s.apply(Native.PATH, null, null, 1, 0)
        assertEquals("through a relay", true, s.farApart)
    }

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
    fun theLogKeepsOneRouteLineAndRewritesItWhenTheRouteChanges() {
        val s = Session(sending = false)
        s.apply(Native.PATH, null, null, 0, 0)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        s.apply(Native.PEER_NETWORK, null, null, 1, 0)
        assertEquals(1, s.log.count { it is Entry.Route })
        s.apply(Native.FILE_DONE, "a.txt", null, 0, 0)
        s.apply(Native.PATH, null, null, 1, 0)
        assertEquals(1, s.log.count { it is Entry.Route })
        assertEquals(Session.Route.Relay, (s.log.first { it is Entry.Route } as Entry.Route).route)
        assertEquals("the line stays where it was", 1, s.log.indexOfFirst { it is Entry.Route }.let { it + 1 })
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
    fun tenSecondsWithoutAByteIsWaitingNotASpeed() {
        val s = Session(sending = false)
        s.apply(Native.PROGRESS, null, null, 5, 10)
        assertEquals(false, s.stalled(now = Session.STALL_MS - 1))
        assertEquals(true, s.stalled(now = Session.STALL_MS))
        s.apply(Native.RECONNECTING, null, null, 1, 0)
        assertEquals(false, s.stalled(now = Session.STALL_MS))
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
    fun aSenderCountsOtherDevicesAndWaitsAgainWhenFreed() {
        val s = Session(sending = true)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.PROGRESS, null, null, 5, 10)
        s.apply(Native.OTHER_DEVICE_TRIED, null, null, 0, 0)
        s.apply(Native.OTHER_DEVICE_TRIED, null, null, 0, 0)
        assertEquals(2, s.otherTried)
        s.apply(Native.RELEASED, null, null, 0, 0)
        assertEquals(0, s.otherTried)
        assertEquals(Phase.Waiting, s.phase)
        assertEquals(false, s.accepted)
        assertEquals(0L, s.done)
    }

    @Test
    fun anOfferOfTheWrongShapeIsIgnoredNotFatal() {
        assertNull(Summary.parse("{"))
        assertNull(Summary.parse(null))
    }
}
