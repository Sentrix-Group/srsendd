package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Remembers what the app asked the library to do. */
private class FakeEngine : Engine {
    val sent = ArrayList<List<String>>()
    val texts = ArrayList<String?>()
    val received = ArrayList<String>()
    val stopped = ArrayList<Long>()
    private var next = 1L

    override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
        sent += paths.toList()
        texts += text
        return next++
    }

    override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long {
        received += ticket
        return next++
    }

    override fun answer(handle: Long, accept: Boolean) {}

    override fun stop(handle: Long) {
        stopped += handle
    }
}

class TransfersFlowTest {
    private lateinit var engine: FakeEngine
    private lateinit var root: File

    private fun pick(name: String, temp: File? = null) = Pick(name, false, listOf(Item(name, 10, 0, temp) { -1 }))

    @Before
    fun setUp() {
        engine = FakeEngine()
        Transfers.engine = engine
        Transfers.onMain = { it() }
        Transfers.onWorker = { it() }
        root = Files.createTempDirectory("srsendd-test").toFile()
        Transfers.sendRoot = File(root, "send").apply { mkdirs() }
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.busy = false
    }

    @After
    fun tearDown() {
        Transfers.clear()
        Transfers.clearPicks()
        root.deleteRecursively()
    }

    // 1. A share sends only what was shared.
    @Test
    fun aShareDoesNotSendWhatWasLeftOnTheCheckScreen() {
        Transfers.collected(listOf(pick("old.jpg")), emptyList(), thenSend = false)
        assertEquals(1, Transfers.picks.size)
        Transfers.collected(listOf(pick("shared.jpg")), emptyList(), thenSend = true)
        assertEquals(listOf(listOf("shared.jpg")), engine.sent)
        assertEquals("the old pick is still there, unsent", listOf("old.jpg"), Transfers.picks.map { it.label })
    }

    // 2. A running transfer is not replaced.
    @Test
    fun aNewShareDoesNotReplaceARunningTransfer() {
        Transfers.sendText("first")
        val first = Transfers.current
        assertNotNull(first)
        assertNull(Transfers.sendText("second"))
        assertEquals(1, engine.texts.size)
        assertTrue(Transfers.current === first)
        assertTrue("the person is told", Transfers.busy)
        assertTrue("nothing was stopped", engine.stopped.isEmpty())
    }

    @Test
    fun aTicketDoesNotReplaceARunningTransfer() {
        Transfers.sendText("first")
        val first = Transfers.current
        Transfers.beginReceive("srs1abc", "/o", "/d")
        assertTrue(Transfers.current === first)
        assertTrue(engine.received.isEmpty())
        assertTrue(Transfers.busy)
    }

    @Test
    fun aFinishedSessionThatIsReplacedIsStopped() {
        Transfers.sendText("first")
        val first = requireNotNull(Transfers.current)
        first.apply(Native.DONE, null, null, 0, 0)
        Transfers.sendText("second")
        assertEquals(2, engine.texts.size)
        assertEquals(listOf(first.handle), engine.stopped)
        assertFalse(Transfers.busy)
    }

    // 3. Files that cannot be read are shown, not dropped.
    @Test
    fun unreadableFilesHoldTheOfferUntilThePersonDecides() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg", "c/d.jpg"), thenSend = true)
        assertTrue("nothing was offered", engine.sent.isEmpty())
        val u = requireNotNull(Transfers.unreadable)
        assertEquals(listOf("b.jpg", "c/d.jpg"), u.names)
        Transfers.continueUnreadable()
        assertEquals(listOf(listOf("a.jpg")), engine.sent)
        assertNull(Transfers.unreadable)
    }

    @Test
    fun droppingTheBatchSendsNothing() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg"), thenSend = true)
        Transfers.dismissUnreadable()
        assertTrue(engine.sent.isEmpty())
        assertTrue(Transfers.picks.isEmpty())
        assertNull(Transfers.unreadable)
    }

    @Test
    fun whenNothingCanBeReadTheScreenSaysSo() {
        Transfers.collected(emptyList(), listOf("b.jpg"), thenSend = true)
        val u = requireNotNull(Transfers.unreadable)
        assertTrue(u.readable.isEmpty())
        assertTrue(engine.sent.isEmpty())
    }

    @Test
    fun readableFilesFromAPickerWaitForTheDecisionToo() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg"), thenSend = false)
        assertTrue("not added before the decision", Transfers.picks.isEmpty())
        Transfers.continueUnreadable()
        assertEquals(listOf("a.jpg"), Transfers.picks.map { it.label })
    }

    // 4. Room and moving.
    @Test
    fun aMoveNeedsTheSizeOnceACopyTwice() {
        assertEquals(100, Storage.neededFor(100, move = true))
        assertEquals(200, Storage.neededFor(100, move = false))
    }

    @Test
    fun aTakenNameGetsANumber() {
        val taken = setOf("a.txt", "a (1).txt")
        assertEquals("b.txt", Storage.uniqueName("b.txt") { it in taken })
        assertEquals("a (2).txt", Storage.uniqueName("a.txt") { it in taken })
        assertEquals("noext (1)", Storage.uniqueName("noext") { it == "noext" })
    }

    @Test
    fun movingKeepsTheBytesAndNeverReplaces() {
        val from = File(root, "stage").apply { mkdirs() }
        val to = File(root, "out").apply { mkdirs() }
        File(to, "a.txt").writeText("old")
        val moved = Storage.moveInto(File(from, "a.txt").apply { writeText("new") }, to)
        assertEquals("old", File(to, "a.txt").readText())
        assertEquals("new", moved.readText())
        assertEquals("a (1).txt", moved.name)
        assertFalse(File(from, "a.txt").exists())
    }

    // 5. Copies in the cache.
    private fun copyDir(name: String) = File(Transfers.sendRoot, name).apply {
        mkdirs()
        File(this, "f").writeText("x")
    }

    @Test
    fun copiesNothingHoldsAreSwept() {
        val held = copyDir("held")
        val loose = copyDir("loose")
        Transfers.collected(listOf(pick("h", held)), emptyList(), thenSend = false)
        Transfers.sweep()
        assertTrue(held.exists())
        assertFalse(loose.exists())
    }

    @Test
    fun removingAPickDeletesItsCopy() {
        val dir = copyDir("one")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = false)
        Transfers.remove(0)
        assertFalse(dir.exists())
    }

    @Test
    fun aSentCopyStaysForSendAgainAndGoesOnClose() {
        val dir = copyDir("sent")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = true)
        assertTrue("held while it runs", dir.exists())
        Transfers.current!!.apply(Native.DONE, null, null, 0, 0)
        Transfers.sweep()
        assertTrue("still there for Kirim lagi", dir.exists())
        Transfers.clear()
        assertFalse("gone once the screen is closed", dir.exists())
    }

    @Test
    fun sendAgainKeepsTheCopyAndASecondSendDropsTheFirst() {
        val dir = copyDir("again")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = true)
        Transfers.current!!.apply(Native.FAILED, "x", null, Native.DECLINED, 0)
        Transfers.sendAgain()
        assertEquals(2, engine.sent.size)
        assertTrue(dir.exists())
    }

    // 4. A receive that was stopped or lost can be continued without the link.
    private fun acceptedReceive(): Session {
        Transfers.beginReceive("srs1abc", "/o", "/d")
        val s = Transfers.current!!
        s.apply(Native.ACCEPTED, null, null, 1000, 0)
        return s
    }

    @Test
    fun aStoppedReceiveCanBeContinuedWithTheSameTicket() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        assertTrue(s.continuable())
        assertEquals(Problem.Stopped, problemKind(s))
        assertTrue(Transfers.retry("/o", "/d"))
        assertEquals(listOf("srs1abc", "srs1abc"), engine.received)
    }

    @Test
    fun aLostReceiveCanBeContinuedToo() {
        val s = acceptedReceive()
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.FAILED, "connection lost", null, Native.LOST, 0)
        assertTrue(s.continuable())
    }

    @Test
    fun aReceiveIsNotContinuedAfterTheSenderStoppedWaiting() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        val later = s.endedAt + Session.CONTINUE_WINDOW_MS + 1
        assertTrue(!s.continuable(later))
    }

    @Test
    fun aReceiveThatWasNeverAcceptedOrWasDeclinedIsNotContinued() {
        Transfers.beginReceive("srs1abc", "/o", "/d")
        val never = Transfers.current!!
        never.apply(Native.FAILED, "lost", null, Native.LOST, 0)
        assertTrue(!never.continuable())
        Transfers.clear()
        val s = acceptedReceive()
        s.apply(Native.FAILED, "declined", null, Native.CANCELLED, 0)
        assertTrue("the sender cancelled", !s.continuable())
    }

    @Test
    fun theTicketIsForgottenWhenTheScreenIsClosed() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        Transfers.clear()
        assertTrue(!Transfers.retry("/o", "/d"))
        assertEquals(1, engine.received.size)
    }
}
