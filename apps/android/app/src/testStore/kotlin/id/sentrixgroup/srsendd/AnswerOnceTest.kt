package id.sentrixgroup.srsendd

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** An offer is answered once. The engine may take seconds to begin, and the person may tap again meanwhile. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class AnswerOnceTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val engine = Recorded()
    private val offer = """{"files":1,"bytes":4,"text":false,"top":[{"name":"a.txt","folder":false,"files":1,"bytes":4}]}"""

    @Before
    fun played() {
        Transfers.clear()
        Transfers.engine = engine
        Transfers.free = { 1_000_000_000 }
    }

    @After
    fun real() {
        Transfers.clear()
        Transfers.engine = NativeEngine
        Transfers.free = Storage::free
    }

    private fun offered(): Session {
        assertTrue(Transfers.receive(context, MADE_UP_TICKET))
        return Transfers.current!!.also { it.apply(Native.OFFER, null, offer, 0, 0) }
    }

    @Test
    fun aDeclineAfterTheYesChangesNothing() {
        val s = offered()
        Transfers.answer(context, true)
        // The engine has the yes and is getting ready; the page still shows the offer.
        Transfers.answer(context, false)
        assertEquals(listOf(true), engine.answers)
        assertFalse("a transfer that runs is not one that was declined", s.declinedHere)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.FAILED, "lost", null, Native.LOST, 0)
        assertTrue("and it can be continued when it is lost", s.continuable())
    }

    @Test
    fun aSecondYesIsNotSentAgain() {
        offered()
        Transfers.answer(context, true)
        Transfers.answer(context, true)
        assertEquals(listOf(true), engine.answers)
    }

    @Test
    fun aDeclineIsStillADecline() {
        val s = offered()
        Transfers.answer(context, false)
        assertEquals(listOf(false), engine.answers)
        assertTrue(s.declinedHere)
    }
}
