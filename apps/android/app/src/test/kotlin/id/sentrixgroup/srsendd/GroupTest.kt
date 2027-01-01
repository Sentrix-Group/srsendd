package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** One send to several devices nearby: which transfer gets which ticket, and what holds until the last one ended. */
class GroupTest {
    private class Many : Engine {
        val sent = ArrayList<List<String>>()
        val stopped = ArrayList<Long>()
        val held = ArrayList<Pair<Long, Boolean>>()
        var starts = true

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
            if (!starts) return 0
            sent += paths.toList()
            return sent.size.toLong()
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long = 99

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {
            stopped += handle
        }

        override fun release(handle: Long) {}

        override fun hold(handle: Long, held: Boolean) {
            this.held += handle to held
        }
    }

    private val engine = Many()
    private lateinit var root: File
    private lateinit var copy: File

    @Before
    fun setUp() {
        Transfers.engine = engine
        Transfers.onMain = { it() }
        Transfers.onWorker = { it() }
        root = Files.createTempDirectory("srsendd-group").toFile()
        Transfers.sendRoot = File(root, "send").apply { mkdirs() }
        Transfers.shotRoot = File(root, "shots").apply { mkdirs() }
        Transfers.pendingShot = null
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.busy = false
        Link.cellular = false
        History.use(File(root, "history.bin"))
        History.enabled = { true }
        engine.stopped.clear()
        copy = File(Transfers.sendRoot, "copy").apply { mkdirs() }
        Transfers.collected(listOf(Pick("a.txt", false, listOf(Item("a.txt", 10, 0, copy) { -1 }))), emptyList(), thenSend = true)
    }

    @After
    fun tearDown() {
        Link.cellular = false
        Transfers.clear()
        Awake.release()
        History.enabled = { Prefs.keepHistory }
        root.deleteRecursively()
    }

    /** The ticket of this send, made up. The plain tests have no JSON, so what is offered is set here. */
    private fun Session.ticketComes() {
        apply(Native.TICKET, "ticket-$handle", null, 0, 0)
        offer = Summary(1, 10, false, listOf(TopEntry("a.txt", false, 1, 10)))
    }

    /** The send nobody has the ticket of gets one, made up, and it goes to the device [name]. */
    private fun hand(name: String, friend: String? = null): Session {
        val s = Transfers.unseen!!
        assertNull("a fresh one", s.ticket)
        s.ticketComes()
        Transfers.handTo(s, Nearby.Device("id-$name", name), friend)
        Transfers.handed(s)
        return s
    }

    private fun next(name: String, friend: String? = null): Session {
        Transfers.add()
        assertTrue(Transfers.adding)
        return hand(name, friend)
    }

    private fun Session.moves() = apply {
        apply(Native.CONNECTED, null, null, 0, 0)
        apply(Native.ACCEPTED, null, null, 0, 0)
        apply(Native.PROGRESS, null, null, 4, 10)
    }

    private fun Session.fails(why: Long) = apply(Native.FAILED, "x", null, why, 0)

    private fun Session.isDone() = apply(Native.DONE, null, null, 1, 10)

    @Test
    fun everyReceiverHasATransferAndATicketOfItsOwnFromTheSameContent() {
        val all = listOf(hand("one")) + (2..8).map { next("$it") }
        assertEquals(all, Transfers.sessions)
        assertEquals(8, all.map { it.ticket }.distinct().size)
        assertEquals(List(8) { listOf("a.txt") }, engine.sent)
        assertTrue("nothing was stopped", engine.stopped.isEmpty())
        assertFalse(Transfers.adding)
        assertNull(Transfers.unseen)
    }

    @Test
    fun eightIsTheMostAndOneThatFailedMakesRoom() {
        val all = listOf(hand("one")) + (2..8).map { next("$it") }
        assertTrue(Transfers.full)
        Transfers.add()
        assertFalse(Transfers.adding)
        assertEquals(8, engine.sent.size)
        all[3].fails(Native.DECLINED)
        assertFalse(Transfers.full)
        // The same device again takes the place of the try that failed.
        val again = next("4")
        assertEquals(8, Transfers.sessions.size)
        assertTrue(Transfers.sessions[3] === again)
        assertTrue(Transfers.full)
    }

    @Test
    fun oneThatFailsDeclinesOrIsStoppedLeavesTheOthersAlone() {
        val one = hand("one").moves()
        val two = next("two")
        val three = next("three").moves()
        two.fails(Native.DECLINED)
        Transfers.stop(three)
        three.fails(Native.CANCELLED)
        assertEquals("only the one that was stopped", listOf(three.handle), engine.stopped)
        assertEquals(Phase.Running, one.phase)
        assertTrue("still sending: nothing else starts", Transfers.sendText("x") == null && !Transfers.beginReceive("srs1abc", "/o", "/d"))
        one.isDone()
        assertEquals(listOf(Outcome.Done, Outcome.Cancelled, Outcome.Cancelled), History.entries.map { it.outcome })
        assertEquals("an entry for each, with its name", listOf("one", "three", "two"), History.entries.map { it.peer })
    }

    @Test
    fun theCopyGoesOnlyAfterThePersonLeavesAndAllHaveEnded() {
        val one = hand("one").moves()
        val two = next("two").moves()
        one.isDone()
        Transfers.sweep()
        assertTrue("the second still reads it", copy.exists())
        two.isDone()
        Transfers.sweep()
        assertTrue("one more receiver can still be added", copy.exists())
        Transfers.clear()
        assertFalse(copy.exists())
    }

    @Test
    fun aTicketThatWasShownOrHandedOverGoesToNoOtherDevice() {
        val first = Transfers.current!!
        assertTrue(Transfers.unseen === first)
        // Shown as a QR code: it stays usable for whoever has it, and the list gets another one.
        first.out = true
        Transfers.prepare()
        val second = Transfers.unseen!!
        assertTrue(second !== first)
        assertTrue(engine.stopped.isEmpty())
        // Handed over, but the device never came: used up as well.
        hand("one")
        assertEquals("the QR code ends when a device nearby is chosen", listOf(first.handle), engine.stopped)
        assertEquals(listOf(second), Transfers.sessions)
        Transfers.prepare()
        val third = hand("one")
        assertTrue(third !== second)
        assertEquals(listOf(third), Transfers.sessions)
        first.fails(Native.CANCELLED)
        second.fails(Native.CANCELLED)
        assertTrue("one send, one receiver, no entry for the tries", History.entries.isEmpty())
    }

    @Test
    fun aRequestThatEndsBeforeTheTicketArrivedLeavesNoReceiver() {
        val one = hand("one").moves()
        Transfers.add()
        val two = Transfers.unseen!!
        two.ticketComes()
        Transfers.handTo(two, Nearby.Device("id-two", "two"), null)
        Transfers.takeBack(two)
        assertEquals(listOf(one), Transfers.sessions)
        assertEquals(listOf(two.handle), engine.stopped)
        assertTrue("the list stays open", Transfers.adding)
        Transfers.prepare()
        assertTrue("with another ticket", Transfers.unseen!! !== two)
        // It came although no answer said so: then it is a receiver.
        val three = Transfers.unseen!!
        three.ticketComes()
        Transfers.handTo(three, Nearby.Device("id-three", "three"), null)
        three.apply(Native.CONNECTED, null, null, 0, 0)
        Transfers.takeBack(three)
        assertEquals(listOf(one, three), Transfers.sessions)
        assertFalse(Transfers.adding)
    }

    @Test
    fun leavingTheListStopsOnlyTheSendThatNobodyGot() {
        val one = hand("one").moves()
        Transfers.add()
        val spare = Transfers.unseen!!
        Transfers.stopAdding()
        assertEquals(listOf(spare.handle), engine.stopped)
        assertEquals(listOf(one), Transfers.sessions)
        assertTrue(History.entries.isEmpty())
    }

    @Test
    fun aTransferByQrCodeOrLinkGetsNoOtherReceiver() {
        Transfers.current!!.out = true
        Transfers.current!!.moves()
        Transfers.add()
        assertFalse(Transfers.adding)
        assertEquals(1, engine.sent.size)
    }

    @Test
    fun aDeviceThatIsReceivingIsNotAskedAgainAndTwoTrustedOnesAreTwo() {
        val one = hand("one", friend = "a").moves()
        Transfers.add()
        assertTrue(Transfers.sendingTo("id-one"))
        assertFalse(Transfers.sendingTo("id-two"))
        Transfers.stopAdding()
        one.fails(Native.LOST)
        // The same name, but another trusted device: the one that failed stays in the list.
        val two = next("one", friend = "b")
        assertEquals(listOf(one, two), Transfers.sessions)
        two.fails(Native.LOST)
        val again = next("another name", friend = "b")
        assertEquals(listOf(one, again), Transfers.sessions)
    }

    @Test
    fun mobileDataHoldsAllAsksOnceAndTheAnswerIsForAll() {
        val one = hand("one").moves()
        val two = next("two")
        Transfers.add()
        val spare = Transfers.unseen!!
        fun network(cellular: Boolean) {
            Link.cellular = cellular
            Transfers.mobileDataCheck()
        }
        network(cellular = true)
        assertEquals(listOf(one, two, spare).map { it.handle to true }, engine.held)
        assertNull("nobody is asked while the receivers may be on a network of this phone", Transfers.mobileQuestion)
        one.apply(Native.ONLY_FAR, null, null, 0, 0)
        two.apply(Native.ONLY_FAR, null, null, 0, 0)
        assertEquals("what is left for both receivers", 16L, Transfers.mobileQuestion)
        // A send that starts while the question is open waits for the answer too.
        Transfers.stopAdding()
        Transfers.add()
        assertEquals(Transfers.unseen!!.handle to true, engine.held.last())
        engine.held.clear()
        Transfers.continueOnMobile()
        assertEquals(listOf(one, two, Transfers.unseen!!).map { it.handle to false }, engine.held)
        assertNull(Transfers.mobileQuestion)
        engine.held.clear()
        network(cellular = false)
        network(cellular = true)
        hand("three")
        network(cellular = true)
        assertTrue("one yes for the whole send", engine.held.isEmpty())
    }

    @Test
    fun aNoToMobileDataStopsAll() {
        val one = hand("one").moves()
        val two = next("two")
        Link.cellular = true
        Transfers.mobileDataCheck()
        one.apply(Native.ONLY_FAR, null, null, 0, 0)
        two.apply(Native.ONLY_FAR, null, null, 0, 0)
        Transfers.stopOnMobile()
        assertEquals("all that were asked about", listOf(one.handle, two.handle), engine.stopped)
    }

    @Test
    fun theLocksStayUntilTheLastTransferThatNeedsThemHasEnded() {
        val one = hand("one").moves()
        val two = next("two").moves()
        // The second lost its device and waits for it while the first ends.
        two.apply(Native.LEFT, null, null, 0, 0)
        one.isDone()
        assertTrue(Awake.held)
        two.fails(Native.LOST)
        assertFalse(Awake.held)
    }

    @Test
    fun aSendThatCannotStartIsNoReceiverAndIsTriedAgain() {
        hand("one").moves()
        engine.starts = false
        Transfers.add()
        assertNull(Transfers.unseen)
        assertEquals(1, Transfers.sessions.size)
        engine.starts = true
        Transfers.prepare()
        next("two")
        assertEquals(2, Transfers.sessions.size)
    }
}
