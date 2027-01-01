package id.sentrixgroup.srsendd

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** The room a receive needs when it is continued: what it already wrote is not needed a second time. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class ContinueRoomTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val engine = Recorded()
    private val offer = """{"files":1,"bytes":1000,"text":false,"top":[{"name":"film.mp4","folder":false,"files":1,"bytes":1000}]}"""
    private var free = Long.MAX_VALUE

    private fun staging() = Storage.staging(context)

    private fun empty() = staging().listFiles()?.forEach { it.deleteRecursively() }

    @Before
    fun played() {
        Transfers.clear()
        Transfers.engine = engine
        Transfers.free = { free }
        empty()
    }

    @After
    fun real() {
        Transfers.clear()
        Transfers.engine = NativeEngine
        Transfers.free = Storage::free
        empty()
    }

    /** The room the whole offer needs on this system: once where files are moved, twice where they are copied. */
    private fun whole() = Storage.neededFor(1000, Storage.canMove(context))

    /** Accepted with all the room in the world, stopped after the engine wrote [part] bytes, and continued. */
    private fun stoppedAndContinued(part: Int): Session {
        assertTrue(Transfers.receive(context, MADE_UP_TICKET))
        val first = Transfers.current!!
        first.apply(Native.OFFER, null, offer, 0, 0)
        free = Long.MAX_VALUE
        Transfers.answer(context, true)
        assertEquals(listOf(true), engine.answers)
        first.apply(Native.ACCEPTED, null, null, 0, 0)
        if (part > 0) File(staging(), "film.mp4.a1b2c3" + Storage.PART_SUFFIX).writeBytes(ByteArray(part))
        first.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        assertTrue(Transfers.retryReceive(context))
        val next = Transfers.current!!
        assertTrue(next !== first)
        next.apply(Native.OFFER, null, offer, 0, 0)
        return next
    }

    @Test
    fun whatIsAlreadyThereIsNotNeededASecondTime() {
        val next = stoppedAndContinued(part = 600)
        // 600 of the 1000 bytes are on the disk: room for the rest is enough.
        free = whole() - 600
        Transfers.answer(context, true)
        assertEquals("the continued offer is accepted", listOf(true, true), engine.answers)
        assertFalse(next.declinedHere)
    }

    @Test
    fun oneByteTooFewStillDeclines() {
        val next = stoppedAndContinued(part = 600)
        free = whole() - 600 - 1
        Transfers.answer(context, true)
        assertEquals(listOf(true, false), engine.answers)
        assertTrue(next.declinedHere)
        assertEquals("the page says what is still needed", whole() - 600, next.neededBytes)
    }

    @Test
    fun aFileThatWasThereBeforeTheTransferDoesNotCount() {
        // Left by an earlier transfer: nothing says that the engine will use it for this one.
        File(staging(), "old.bin").writeBytes(ByteArray(600))
        val next = stoppedAndContinued(part = 0)
        free = whole() - 1
        Transfers.answer(context, true)
        assertEquals(listOf(true, false), engine.answers)
        assertEquals(whole(), next.neededBytes)
    }
}
