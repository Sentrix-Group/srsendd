package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** Needs the real org.json, so it runs on a device. */
class SummaryTest {
    private val json =
        """{"files":2,"bytes":10,"text":false,"top":[{"name":"a\u202eb\"c","folder":false,"files":1,"bytes":4},{"name":"d","folder":true,"files":1,"bytes":6}]}"""

    @Test
    fun theOfferIsReadAndThePeersNamesStayUnescaped() {
        val s = Summary.parse(json)
        assertNotNull(s)
        assertEquals(2L, s!!.files)
        assertEquals(10L, s.bytes)
        assertFalse(s.text)
        assertEquals("a\u202eb\"c", s.top[0].name)
        assertEquals("a<U+202E>b\"c", Format.safe(s.top[0].name))
        assertEquals(true, s.top[1].folder)
    }

    @Test
    fun brokenJsonIsNotAnOffer() {
        assertNull(Summary.parse("{"))
        assertNull(Summary.parse("""{"files":1}"""))
    }

    @Test
    fun theSessionTakesTheOfferFromTheLibraryEvent() {
        val session = Session(sending = false)
        session.apply(Native.OFFER, null, json, 0, 0)
        assertEquals(Phase.Offered, session.phase)
        assertEquals(2L, session.offer!!.files)
    }
}
