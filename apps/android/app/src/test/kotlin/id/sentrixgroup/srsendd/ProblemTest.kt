package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ProblemTest {
    @Test
    fun theSenderLearnsThatTheReceiverSaidNo() {
        assertEquals(Problem.Declined, problemFor(Native.DECLINED, true, "declined"))
    }

    @Test
    fun aBusySenderAndATransferGivenAwayHaveTheirOwnScreens() {
        assertEquals(Problem.Busy, problemFor(Native.BUSY, false, "busy"))
        assertEquals(Problem.Released, problemFor(Native.RELEASED_FAILURE, false, "released"))
    }

    @Test
    fun stoppingOneselfShowsNoProblem() {
        assertNull(problemFor(Native.STOPPED, true, null))
    }

    @Test
    fun aFullDiskIsTold() {
        assertEquals(Problem.Full, problemFor(Native.FAILURE, true, "disk: No space left on device (os error 28)"))
    }

    @Test
    fun aSenderThatNeverAnsweredMeansNotFound() {
        assertEquals(Problem.NotFound, problemFor(Native.LOST, false, "the sender did not answer"))
        assertEquals(Problem.NotFound, problemFor(Native.LOST, false, "handshake timed out"))
    }

    @Test
    fun aRefusedConnectionMeansTheLinkIsGone() {
        assertEquals(Problem.Expired, problemFor(Native.LOST, false, "connection refused"))
    }

    @Test
    fun aConnectionLostAfterItWasUpIsAFailure() {
        assertEquals(Problem.Failed, problemFor(Native.LOST, true, "no data for too long"))
    }

    @Test
    fun damagedDataAndBadLinksHaveTheirOwnScreens() {
        assertEquals(Problem.Damaged, problemFor(Native.VERIFY, true, "a.txt: damaged chunk"))
        assertEquals(Problem.BadLink, problemFor(Native.FAILURE, false, "that is not a srsendd ticket"))
        assertEquals(Problem.Cancelled, problemFor(Native.CANCELLED, true, null))
    }

    @Test
    fun anythingElseIsAGenericFailure() {
        assertEquals(Problem.Failed, problemFor(Native.FAILURE, true, "data out of order"))
        assertEquals(Problem.Failed, problemFor(99, true, null))
    }
}
