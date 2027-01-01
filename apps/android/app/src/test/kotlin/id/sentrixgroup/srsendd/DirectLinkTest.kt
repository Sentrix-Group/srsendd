package id.sentrixgroup.srsendd

import java.net.Inet4Address
import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DirectLinkTest {
    private class Job(val at: Long, val block: () -> Unit)

    private var now = 0L
    private val jobs = ArrayList<Job>()

    private fun later(millis: Long, block: () -> Unit): () -> Unit {
        val job = Job(now + millis, block)
        jobs += job
        return { jobs -= job }
    }

    private fun pass(millis: Long) {
        val end = now + millis
        while (true) {
            val next = jobs.filter { it.at <= end }.minByOrNull { it.at } ?: break
            jobs -= next
            now = next.at
            next.block()
        }
        now = end
    }

    private class Air : DirectAir {
        val calls = ArrayList<String>()
        val says = HashMap<String, DirectReason?>()
        val silent = HashSet<String>()
        var net: DirectNet? = null
        var throws: RuntimeException? = null
        override var onEvent: (DirectAir.Event) -> Unit = {}

        private fun call(name: String, done: (DirectReason?) -> Unit) {
            calls += name
            throws?.let { throw it }
            if (name !in silent) done(says[name])
        }

        override fun clean(done: (DirectReason?) -> Unit) = call("clean", done)
        override fun create(done: (DirectReason?) -> Unit) = call("create", done)
        override fun join(retry: Boolean, done: (DirectReason?) -> Unit) = call("join", done)
        override fun address(done: (DirectNet?) -> Unit) = done(net)
        override fun close(done: (DirectReason?) -> Unit) = call("close", done)
        override fun shut() {
            calls += "shut"
        }
    }

    private val air = Air()
    private var ready = 0
    private val ends = ArrayList<DirectReason?>()

    private fun start(host: Boolean) = DirectLink(air, host, ::later, { ready++ }, { ends += it }).apply { start() }

    private fun net(host: Boolean): DirectNet {
        fun ip(last: Int) = InetAddress.getByAddress(byteArrayOf(192.toByte(), 0, 2, last.toByte())) as Inet4Address
        return DirectNet(ip(if (host) 1 else 2), ip(1), "p2p0", host)
    }

    private fun say(event: DirectAir.Event) = air.onEvent(event)

    private fun count(name: String) = air.calls.count { it == name }

    @Test
    fun theSenderMakesTheGroupAndIsReadyOnlyWithAnAddress() {
        val link = start(host = true)
        assertEquals(listOf("clean", "create"), air.calls)
        pass(1000)
        assertEquals(0, ready)
        air.net = net(true)
        pass(500)
        assertEquals(1, ready)
        pass(3_600_000)
        assertTrue("a transfer may take long", ends.isEmpty())
        link.leave()
        assertEquals(listOf("clean", "create", "close", "shut"), air.calls)
        assertEquals(listOf<DirectReason?>(null), ends)
        assertTrue("no clock is left", jobs.isEmpty())
    }

    @Test
    fun theReceiverWaitsForTheConnection() {
        air.net = net(false)
        start(host = false)
        pass(1000)
        assertEquals("the system took the join, no more", 0, ready)
        say(DirectAir.Event.Connected)
        assertEquals(1, ready)
    }

    @Test
    fun aGroupWithoutAnAddressIsMadeAgainAtMostThreeTimes() {
        start(host = true)
        repeat(3) { n ->
            assertEquals(n + 1, count("create"))
            say(DirectAir.Event.NoAddress)
        }
        assertEquals(4, count("create"))
        assertEquals(4, count("clean"))
        say(DirectAir.Event.NoAddress)
        assertEquals(4, count("create"))
        assertEquals(listOf<DirectReason?>(DirectReason.NoAddress), ends)
        assertEquals("close", air.calls[air.calls.size - 2])
    }

    @Test
    fun theReceiverFindsTheGroupAgainWhenItWasMadeAgain() {
        start(host = false)
        say(DirectAir.Event.Connected)
        say(DirectAir.Event.Lost)
        assertEquals(2, count("join"))
        air.net = net(false)
        say(DirectAir.Event.Connected)
        assertEquals(1, ready)
        say(DirectAir.Event.Lost)
        assertEquals(3, count("join"))
        say(DirectAir.Event.Connected)
        assertEquals("told again: the transfer dials again", 2, ready)
    }

    @Test
    fun aSenderThatLosesItsGroupEnds() {
        air.net = net(true)
        start(host = true)
        assertEquals(1, ready)
        say(DirectAir.Event.Lost)
        assertEquals(listOf<DirectReason?>(DirectReason.Lost), ends)
        assertEquals(1, count("create"))
    }

    @Test
    fun everyWaitHasAnEnd() {
        for (silent in listOf("clean", "create", "join", "close", "address")) for (host in listOf(true, false)) {
            air.calls.clear()
            air.silent.clear()
            air.silent += silent
            ends.clear()
            val link = start(host)
            if (silent == "address" && !host) repeat(4) { say(DirectAir.Event.Connected); pass(31_000) }
            if (silent == "close") link.leave()
            pass(400_000)
            assertEquals("$silent $host", 1, ends.size)
            assertEquals("$silent $host", "shut", air.calls.last())
            assertTrue(jobs.isEmpty())
        }
    }

    @Test
    fun whatTheSystemRefusesForAMomentIsAskedAgain() {
        air.says["create"] = DirectReason.Busy
        start(host = true)
        pass(6_500)
        assertEquals(3, count("create"))
        air.says.clear()
        air.net = net(true)
        pass(3_000)
        assertEquals(1, ready)
    }

    @Test
    fun whatTheSystemKeepsRefusingEnds() {
        air.says["create"] = DirectReason.Busy
        start(host = true)
        pass(60_000)
        assertEquals(DirectLink.TRIES, count("create"))
        assertEquals(listOf<DirectReason?>(DirectReason.Busy), ends)
    }

    @Test
    fun aGroupOfAnotherAppIsLeftAlone() {
        air.says["clean"] = DirectReason.InUse
        start(host = true)
        assertEquals(listOf("clean", "shut"), air.calls)
        assertEquals(listOf<DirectReason?>(DirectReason.InUse), ends)
    }

    @Test
    fun leavingTakesTheGroupDownAtEveryStep() {
        for (host in listOf(true, false)) for (silent in listOf("clean", "create", "join", "")) {
            air.calls.clear()
            air.silent.clear()
            air.silent += silent
            ends.clear()
            val link = start(host)
            val ours = "create" in air.calls || "join" in air.calls
            link.leave()
            link.leave()
            assertEquals(ours, "close" in air.calls)
            assertEquals(listOf<DirectReason?>(null), ends)
        }
    }

    @Test
    fun aJoinThatTheSystemGaveUpIsAskedAgainAtOnce() {
        start(host = false)
        say(DirectAir.Event.Broke)
        pass(DirectLink.SOON)
        assertEquals(2, count("join"))
        pass(DirectLink.REJOIN)
        assertEquals(3, count("join"))
    }

    @Test
    fun wifiThatGoesOffAndACallThatThrowsAreFailures() {
        air.net = net(true)
        start(host = true)
        say(DirectAir.Event.WifiOff)
        assertEquals(DirectReason.WifiOff, ends.single())
        ends.clear()
        air.throws = SecurityException("with an address in it")
        start(host = true)
        assertEquals(DirectReason.Refused, ends.single())
    }
}
