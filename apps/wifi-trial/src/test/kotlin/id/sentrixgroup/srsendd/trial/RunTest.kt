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
        time.pass(250_000)
        assertEquals("one search that failed is not the end", Step.Wait, machine.step)
        time.pass(60_000)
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
            // The one that scans tries a second time. Nobody in the list is said in words of its own.
            val end = when (role) {
                Role.QrGuest -> listOf(Reason.TimedOut, Reason.TimedOut)
                Role.ListSender -> listOf(Reason.Nobody)
                else -> listOf(Reason.TimedOut)
            }
            assertEquals("$role $what", end, one.reasons())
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
            assertEquals("$stop", listOf(if (stop == Step.Invite) Reason.Declined else Reason.TimedOut), one.reasons())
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
        assertEquals(2 * Machine.TRIES, one.air.calls.count { it == "join" })
        assertEquals(listOf(Reason.Busy, Reason.Busy), one.reasons())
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
    fun aDeviceThatIsOutOfSightIsInvitedAgain() {
        var away = 2
        air.says["invite a"] = { if (away-- > 0) Fail(Reason.Away) else null }
        begin(Role.ListSender).pick("a")
        time.pass(2 * Machine.PAUSE)
        assertEquals(3, air.calls.count { it == "invite a" })
        air.onEvent(Event.Connected)
        talked(1, 1)
        assertEquals(listOf(null), reasons())
        ended(group = true)
        // And not for ever, with the right words.
        val one = RunTest()
        one.air.says["invite a"] = { Fail(Reason.Away) }
        one.begin(Role.ListSender).pick("a")
        one.time.pass(100_000)
        assertEquals(listOf(Reason.Away), one.reasons())
        one.ended(group = true)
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
        // It never stays: again within the round, and then no more.
        repeat(20) {
            one.air.onEvent(Event.Connected)
            one.air.onEvent(Event.Lost)
        }
        assertEquals(listOf(Reason.Lost, Reason.Lost), one.reasons())
        assertEquals(2 * (1 + Machine.REDOS), one.air.calls.count { it == "join" })
        one.ended(group = true)
    }

    @Test
    fun aGroupThatDoesNotComeIsMadeAgainInTheSameRound() {
        air.net = null
        begin(Role.QrHost, 2)
        time.pass(13_000)
        assertEquals(1, machine.round)
        assertTrue("no attempt is over yet", machine.attempts.isEmpty())
        air.net = Net(ip(1), ip(1), 24, true)
        time.pass(1_000)
        assertEquals(Step.Meet, machine.step)
        assertEquals(Hello(1, 2), wires.hello)
        talked(1, 2)
        assertEquals(1, machine.attempts.single().redone)
    }

    @Test
    fun aGroupThatTheSystemGaveUpIsMadeAgainAtOnce() {
        air.net = null
        begin(Role.QrHost)
        air.onEvent(Event.Broke)
        assertEquals(2, air.calls.count { it == "create" })
        assertEquals(Step.Address, machine.step)
        // And not for ever.
        repeat(10) { air.onEvent(Event.Broke) }
        assertEquals(listOf(Reason.NoGroup), reasons())
        ended(group = true)
    }

    @Test
    fun theOneThatScansStaysInTheRoundUntilTheyMet() {
        begin(Role.QrGuest, 3)
        // The first connection breaks before a word was said.
        air.onEvent(Event.Connected)
        air.onEvent(Event.Lost)
        assertEquals(Step.Join, machine.step)
        air.onEvent(Event.Connected)
        talked(1, 3)
        assertEquals(1, machine.attempts.single().round)
        assertEquals(1, machine.attempts.single().redone)
        // A whole attempt without the other one: it does not count as a round of the driver.
        time.pass(91_000)
        assertEquals(2, machine.attempts.size)
        assertNull(machine.attempts[1].round)
        assertEquals(2, machine.round)
        air.onEvent(Event.Connected)
        talked(2, 3)
        air.onEvent(Event.Connected)
        talked(3, 3)
        assertEquals(listOf(1, null, 2, 3), machine.attempts.map { it.round })
        ended(group = true)
    }

    @Test
    fun aGroupOfTheListWithoutAnAddressIsMadeAgainByBoth() {
        // The sender owns the group and gets no address. The receiver is in it and sees it go.
        val a = RunTest()
        val b = RunTest()
        a.air.net = null
        a.begin(Role.ListSender, 2).pick("b")
        b.begin(Role.ListReceiver)
        a.air.onEvent(Event.Connected)
        b.air.onEvent(Event.Connected)
        a.air.onEvent(Event.NoAddress("IPv4 0"))
        b.air.onEvent(Event.Lost)
        assertEquals(Step.Search, a.machine.step)
        assertEquals(Step.Wait, b.machine.step)
        assertEquals(1, a.machine.round)
        a.air.net = Net(ip(1), ip(1), 24, true)
        a.air.onEvent(Event.Seen(setOf("b")))
        assertEquals("nobody has to tap again", "invite b", a.air.calls.last())
        for (one in listOf(a, b)) {
            one.air.onEvent(Event.Connected)
            one.talked(1, 2)
            assertEquals(1, one.machine.attempts.single().redone)
            assertEquals(1, one.machine.attempts.single().round)
        }
        assertTrue(a.machine.notes.any { it.fail == Fail(Reason.NoAddress, "IPv4 0") })
        // And not for ever.
        a.air.net = null
        repeat(20) {
            a.air.onEvent(Event.Seen(setOf("b")))
            a.air.onEvent(Event.Connected)
            a.air.onEvent(Event.NoAddress("IPv4 0"))
        }
        assertEquals(listOf(null, Reason.NoAddress), a.reasons())
        assertEquals(Machine.REDOS, a.machine.attempts.last().redone)
        a.ended(group = true)
    }

    @Test
    fun aJoinThatTheSystemGaveUpIsAskedAgainAtOnce() {
        begin(Role.QrGuest)
        air.onEvent(Event.Broke)
        time.pass(Machine.SOON)
        assertEquals(2, air.calls.count { it == "join" })
        assertEquals(Step.Join, machine.step)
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
