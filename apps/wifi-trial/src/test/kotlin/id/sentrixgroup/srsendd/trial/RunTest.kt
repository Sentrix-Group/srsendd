package id.sentrixgroup.srsendd.trial

import java.net.Inet4Address
import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The order of the steps, the limits, refusals and the clean-up, with a Wi-Fi, a socket and a clock that the test plays. */
class RunTest {
    private class Time {
        var now = 0L
        private class Job(val at: Long, val block: () -> Unit)
        private val jobs = ArrayList<Job>()

        val clock: Clock = { millis, block ->
            val job = Job(now + millis, block)
            jobs += job
            val stop = { jobs.remove(job); Unit }
            stop
        }

        fun pass(millis: Long) {
            val end = now + millis
            while (true) {
                val next = jobs.filter { it.at <= end }.minByOrNull { it.at } ?: break
                jobs.remove(next)
                now = next.at
                next.block()
            }
            now = end
        }
    }

    /** Null in [says]: no answer at all. */
    private class Air : Wifi {
        override var onEvent: (Event) -> Unit = {}
        val calls = ArrayList<String>()
        val says = HashMap<String, (() -> Fail?)?>()
        var net: Net? = Net(ip(2), ip(1), 24, false)

        private fun call(name: String, done: (Fail?) -> Unit) {
            calls += name
            if (name in says && says[name] == null) return
            done(says[name]?.invoke())
        }

        override fun clean(done: (Fail?) -> Unit) = call("clean", done)
        override fun create(done: (Fail?) -> Unit) = call("create", done)
        override fun join(retry: Boolean, done: (Fail?) -> Unit) = call("join", done)
        override fun announce(done: (Fail?) -> Unit) = call("announce", done)
        override fun listen() {
            calls += "listen"
        }
        override fun search(done: (Fail?) -> Unit) = call("search", done)
        override fun invite(id: String, retry: Boolean, done: (Fail?) -> Unit) = call("invite $id", done)
        override fun address(done: (Net?) -> Unit) {
            calls += "address"
            done(net)
        }
        override fun close(group: Boolean, done: (Fail?) -> Unit) = call("close $group", done)
        override fun shut() {
            calls += "shut"
        }
    }

    private class Wires : Talk {
        val calls = ArrayList<String>()
        var hello: Hello? = null
        var met: ((Hello?, Fail?) -> Unit)? = null
        var over: ((Moved?, Fail?) -> Unit)? = null
        override fun meet(net: Net, hello: Hello?, done: (Hello?, Fail?) -> Unit) {
            calls += "meet"
            this.hello = hello
            met = done
        }
        override fun data(progress: (Long, Long) -> Unit, done: (Moved?, Fail?) -> Unit) {
            calls += "data"
            over = done
        }
        override fun close() {
            calls += "close"
        }
    }

    private val time = Time()
    private val air = Air()
    private val wires = Wires()
    private var ends = 0
    private lateinit var machine: Machine

    private fun begin(role: Role, total: Int = 1): Run {
        machine = Machine(role, total) { time.now }
        return Run(machine, air, wires, time.clock, {}, { ends++ }).also { it.start() }
    }

    private fun talked(round: Int, total: Int, fail: Fail? = null) {
        wires.met!!(Hello(round, total), null)
        wires.over!!(if (fail == null) Moved(1000, 2000, 5) else null, fail)
    }

    private fun reasons() = machine.attempts.map { it.fail?.reason }

    /** However it ended: once, with the group taken down, and nothing asked of the Wi-Fi afterwards. */
    private fun ended(group: Boolean) {
        assertEquals(1, ends)
        assertTrue(machine.finished)
        assertEquals(listOf("close $group", "shut"), air.calls.takeLast(2))
        val calls = air.calls.size
        time.pass(3_600_000)
        assertEquals("nothing comes later", calls, air.calls.size)
        assertEquals(1, ends)
    }

    @Test
    fun theOneWithTheCodeMakesTheGroupFirst() {
        val run = begin(Role.QrHost)
        assertEquals(listOf("clean", "create", "address"), air.calls)
        assertEquals(Hello(1, 1), wires.hello)
        talked(1, 1)
        assertEquals(listOf(null), reasons())
        assertEquals(listOf(Step.Clean, Step.Create, Step.Address, Step.Meet, Step.Data, Step.Close), machine.notes.map { it.step })
        assertEquals(1000L, run.moved[1]!!.sentMillis)
        ended(group = true)
    }

    @Test
    fun theOneThatScansWaitsForTheConnection() {
        begin(Role.QrGuest)
        assertEquals(listOf("clean", "join"), air.calls)
        air.onEvent(Event.Lost)
        assertEquals(Step.Join, machine.step)
        air.onEvent(Event.Connected)
        assertNull("the driver says the round", wires.hello)
        talked(1, 1)
        ended(group = true)
    }

    @Test
    fun theListInvitesOnlyWhatWasTapped() {
        val run = begin(Role.ListSender)
        air.onEvent(Event.Seen(setOf("a", "b")))
        assertEquals(Step.Search, machine.step)
        run.pick("b")
        assertEquals(listOf("clean", "search", "invite b"), air.calls)
        air.onEvent(Event.Connected)
        talked(1, 1)
        ended(group = true)
    }

    @Test
    fun theDriverRunsFiveRoundsAndCountsTheGoodOnes() {
        val run = begin(Role.ListSender, 5)
        for (round in 1..5) {
            if (round == 1) run.pick("a") else air.onEvent(Event.Seen(setOf("other", "a")))
            air.onEvent(Event.Connected)
            assertEquals(Hello(round, 5), wires.hello)
            talked(round, 5, if (round == 3) Fail(Reason.Stalled) else null)
        }
        assertEquals(listOf(null, null, Reason.Stalled, null, null), reasons())
        assertEquals("each round is taken down", 5, air.calls.count { it == "close true" })
        ended(group = true)
    }

    @Test
    fun theOtherOneFollowsTheRoundsOfTheDriver() {
        begin(Role.ListReceiver)
        air.onEvent(Event.Connected)
        talked(1, 3)
        assertFalse(machine.finished)
        assertEquals(Step.Wait, machine.step)
        air.onEvent(Event.Connected)
        // The driver failed in its second round before it came here.
        talked(3, 3)
        assertEquals(listOf(null, null), reasons())
        ended(group = true)
    }

    @Test
    fun aReceiverNobodyComesBackToEndsByItselfAndCountsNoFailure() {
        begin(Role.ListReceiver)
        air.onEvent(Event.Connected)
        talked(1, 5)
        time.pass(200_000)
        assertEquals(listOf(null), reasons())
        assertTrue(machine.notes.all { it.attempt == 1 })
        ended(group = false)
    }

    @Test
    fun everyWaitHasAnEnd() {
        // What does not answer, for whom, and where it has to end.
        val silent = listOf(
            Triple(Role.QrHost, "clean", Step.Clean),
            Triple(Role.QrHost, "create", Step.Create),
            Triple(Role.QrGuest, "join", Step.Join),
            Triple(Role.ListReceiver, "announce", Step.Announce),
            Triple(Role.ListReceiver, "", Step.Wait),
            Triple(Role.ListSender, "search", Step.Search),
        )
        for ((role, what, step) in silent) {
            val one = RunTest()
            one.air.says[what] = null
            one.begin(role)
            one.time.pass(400_000)
            assertEquals("$role $what", listOf(Reason.TimedOut), one.reasons())
            assertEquals(step, one.machine.notes.first { it.fail != null }.step)
            one.ended(group = step == Step.Create || step == Step.Join)
        }
        for (stop in listOf(Step.Invite, Step.Address, Step.Meet, Step.Data)) {
            val one = RunTest()
            if (stop == Step.Address) one.air.net = null
            val run = one.begin(Role.ListSender)
            run.pick("a")
            if (stop != Step.Invite) one.air.onEvent(Event.Connected)
            if (stop == Step.Data) one.wires.met!!(Hello(1, 1), null)
            assertEquals(stop, one.machine.step)
            one.time.pass(1_000_000)
            assertEquals("$stop", listOf(Reason.TimedOut), one.reasons())
            assertTrue("the socket is closed", one.wires.calls.last() == "close")
            one.ended(group = true)
        }
    }

    @Test
    fun aCloseThatNeverAnswersIsLeftBehindAndSaid() {
        air.says["close true"] = null
        begin(Role.QrHost)
        talked(1, 1)
        time.pass(60_000)
        assertEquals(listOf(null), reasons())
        assertEquals(Reason.TimedOut, machine.notes.last().fail?.reason)
        ended(group = true)
    }

    @Test
    fun whatTheSystemRefusesForAMomentIsAskedAgain() {
        var busy = 2
        air.says["create"] = { if (busy-- > 0) Fail(Reason.Busy) else null }
        begin(Role.QrHost)
        assertEquals(Step.Create, machine.step)
        time.pass(7_000)
        assertEquals(Step.Meet, machine.step)
        assertEquals(3, machine.notes.first { it.step == Step.Create }.tries)
        talked(1, 1)
        ended(group = true)
        // And not for ever.
        val one = RunTest()
        one.air.says["join"] = { Fail(Reason.Busy) }
        one.begin(Role.QrGuest)
        one.time.pass(60_000)
        assertEquals(Machine.TRIES, one.air.calls.count { it == "join" })
        assertEquals(listOf(Reason.Busy), one.reasons())
        one.ended(group = true)
    }

    @Test
    fun whatCannotGetBetterEndsAllRounds() {
        for (reason in listOf(Reason.Refused, Reason.NoDirect, Reason.WifiOff)) {
            val one = RunTest()
            one.air.says["create"] = { Fail(reason) }
            one.begin(Role.QrHost, 5)
            assertEquals(listOf(reason), one.reasons())
            one.ended(group = true)
        }
    }

    @Test
    fun aGroupOfSomebodyElseIsLeftAlone() {
        air.says["clean"] = { Fail(Reason.InUse) }
        begin(Role.QrHost, 5)
        assertEquals(listOf(Reason.InUse), reasons())
        ended(group = false)
    }

    @Test
    fun aRefusedInvitationCountsAfterAMoment() {
        val run = begin(Role.ListSender)
        run.pick("a")
        air.onEvent(Event.Declined)
        assertEquals(Step.Invite, machine.step)
        time.pass(Machine.GRACE)
        assertEquals(listOf(Reason.Declined), reasons())
        ended(group = true)
        // It was on its way after all.
        val one = RunTest()
        one.begin(Role.ListSender).pick("a")
        one.air.onEvent(Event.Declined)
        one.time.pass(2_000)
        one.air.onEvent(Event.Connected)
        one.talked(1, 1)
        assertEquals(listOf(null), one.reasons())
    }

    @Test
    fun leavingTakesTheGroupDownAtEveryStep() {
        for (after in 0..3) {
            val one = RunTest()
            val run = one.begin(Role.ListSender, 5)
            if (after > 0) run.pick("a")
            if (after > 1) one.air.onEvent(Event.Connected)
            if (after > 2) one.wires.met!!(Hello(1, 5), null)
            run.leave()
            run.leave()
            assertEquals(listOf(Reason.Left), one.reasons())
            one.ended(group = after > 0)
        }
    }

    @Test
    fun theWifiGoesOffOrTheOtherOneVanishes() {
        begin(Role.QrGuest, 5)
        air.onEvent(Event.Connected)
        air.onEvent(Event.WifiOff)
        assertEquals(listOf(Reason.WifiOff), reasons())
        ended(group = true)
        val one = RunTest()
        one.begin(Role.QrGuest)
        one.air.onEvent(Event.Connected)
        one.air.onEvent(Event.Lost)
        assertEquals(listOf(Reason.Lost), one.reasons())
        one.ended(group = true)
    }

    @Test
    fun anAnswerThatComesTooLateChangesNothing() {
        begin(Role.QrHost, 2)
        val old = wires.met!!
        old(null, Fail(Reason.WrongPeer))
        assertEquals(2, machine.round)
        old(Hello(1, 2), null)
        assertEquals(Step.Meet, machine.step)
        assertFalse(machine.finished)
        talked(2, 2)
        assertEquals(listOf(Reason.WrongPeer, null), reasons())
        ended(group = true)
    }

    @Test
    fun aCallThatThrowsIsAFailureInWords() {
        air.says["create"] = { throw SecurityException("package 192.0.2.7 refused") }
        begin(Role.QrHost)
        assertEquals("izin ditolak (SecurityException)", machine.attempts.single().fail!!.words)
        ended(group = true)
    }

    private companion object {
        fun ip(last: Int) = InetAddress.getByAddress(byteArrayOf(192.toByte(), 0, 2, last.toByte())) as Inet4Address
    }
}
