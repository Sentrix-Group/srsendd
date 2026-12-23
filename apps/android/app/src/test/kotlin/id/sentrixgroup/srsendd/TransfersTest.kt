package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TransfersTest {
    private val ticket = "srs1endpointabcdefg234567"

    @Test
    fun aTicketIsTakenFromALinkOrBare() {
        assertEquals(ticket, Transfers.ticketIn(ticket))
        assertEquals(ticket, Transfers.ticketIn("https://srsendd.com/r/#$ticket"))
        assertEquals(ticket, Transfers.ticketIn("  https://srsendd.com/r/#$ticket \n"))
        // Links made before the move to srsendd.com still carry the same ticket.
        assertEquals(ticket, Transfers.ticketIn("https://srsendd.sentrixgroup.id/r/#$ticket"))
        assertEquals("https://srsendd.com/r/#$ticket", Transfers.link(ticket))
    }

    @Test
    fun otherTextIsNotATicket() {
        assertNull(Transfers.ticketIn(""))
        assertNull(Transfers.ticketIn("hello"))
        assertNull(Transfers.ticketIn("https://example.com/#nothing"))
        assertNull(Transfers.ticketIn("srs1 with spaces"))
    }

    @Test
    fun theLinkRoundTrips() {
        assertEquals(ticket, Transfers.ticketIn(Transfers.link(ticket)))
    }
}
