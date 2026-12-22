package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TransfersTest {
    private val ticket = "srs1endpointabcdefg234567"

    @Test
    fun aTicketIsTakenFromALinkOrBare() {
        assertEquals(ticket, Transfers.ticketIn(ticket))
        assertEquals(ticket, Transfers.ticketIn("https://srsendd.sentrixgroup.id/r/#$ticket"))
        assertEquals(ticket, Transfers.ticketIn("  https://srsendd.sentrixgroup.id/r/#$ticket \n"))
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
