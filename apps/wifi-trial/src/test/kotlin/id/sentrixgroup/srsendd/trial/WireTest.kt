package id.sentrixgroup.srsendd.trial

import java.net.Inet4Address
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The socket and the test data between two of them on the loopback of this machine. */
class WireTest {
    private val size = 3_000_001L
    private val port = ServerSocket(0).use { it.localPort }
    private val token = newToken()
    private val here = InetAddress.getByName("127.0.0.1") as Inet4Address
    private val owner = Net(here, here, 8, true)
    private val guest = Net(here, here, 8, false)

    private fun wire(token: ByteArray = this.token, bytes: Long = size) = Wire(token, bytes, { it() }, port)

    private class Answer<T> {
        private val queue = LinkedBlockingQueue<Pair<T?, Fail?>>()
        val take: (T?, Fail?) -> Unit = { value, fail -> queue.put(value to fail) }

        fun get(seconds: Long = 20) = checkNotNull(queue.poll(seconds, TimeUnit.SECONDS)) { "no answer" }
    }

    private fun meet(a: Wire, b: Wire, driverOwns: Boolean): Pair<Answer<Hello>, Answer<Hello>> {
        val x = Answer<Hello>()
        val y = Answer<Hello>()
        a.meet(if (driverOwns) owner else guest, Hello(2, 5), x.take)
        b.meet(if (driverOwns) guest else owner, null, y.take)
        return x to y
    }

    @Test
    fun bothSendAndBothCheckWhoeverOwnsTheGroup() {
        for (driverOwns in listOf(true, false)) {
            val a = wire()
            val b = wire()
            val (x, y) = meet(a, b, driverOwns)
            assertEquals(Hello(2, 5), x.get().first)
            assertEquals(Hello(2, 5), y.get().first)
            val p = Answer<Moved>()
            val q = Answer<Moved>()
            a.data({ _, _ -> }, p.take)
            b.data({ _, _ -> }, q.take)
            assertEquals(size, p.get().first?.bytes)
            assertEquals(size, q.get().first?.bytes)
            a.close()
            b.close()
        }
    }

    @Test
    fun aStrangerDoesNotGetInAndDoesNotKeepTheOtherOneOut() {
        val a = wire()
        val x = Answer<Hello>()
        a.meet(owner, Hello(1, 1), x.take)
        val stranger = generateSequence { runCatching { Socket(here, port) }.getOrElse { Thread.sleep(50); null } ?: Unit }
            .take(100).filterIsInstance<Socket>().first()
        stranger.getOutputStream().write(ByteArray(20) { 7 })
        stranger.soTimeout = 5000
        assertTrue("it is sent away without a word", runCatching { stranger.getInputStream().read() }.getOrDefault(-1) == -1)
        val b = wire()
        val y = Answer<Hello>()
        b.meet(guest, null, y.take)
        assertNotNull(x.get().first)
        assertNotNull(y.get().first)
        assertTrue("the door is shut behind it", runCatching { Socket(here, port).close() }.isFailure)
        a.close()
        b.close()
    }

    @Test
    fun closingEndsTheWaitingAndTheData() {
        val a = wire()
        val x = Answer<Hello>()
        a.meet(owner, Hello(1, 1), x.take)
        Thread.sleep(200)
        a.close()
        assertNotNull(x.get(5).second)

        val c = wire(bytes = 2_000_000_000)
        val d = wire(bytes = 2_000_000_000)
        val (y, z) = meet(c, d, true)
        y.get()
        z.get()
        val p = Answer<Moved>()
        val q = Answer<Moved>()
        c.data({ _, _ -> }, p.take)
        d.data({ _, _ -> }, q.take)
        Thread.sleep(200)
        // The other phone vanishes.
        d.close()
        assertEquals(Reason.Lost, p.get(5).second?.reason)
        assertNotNull(q.get(5).second)
        c.close()
    }

    @Test
    fun changedDataIsNoticed() {
        val a = wire()
        val between = ServerSocket(0, 1, here)
        // A line that changes one byte far into the data.
        val other = Wire(token, size, { it() }, between.localPort)
        val x = Answer<Hello>()
        val y = Answer<Hello>()
        a.meet(owner, null, x.take)
        thread(isDaemon = true) {
            val left = between.accept()
            val right = generateSequence { runCatching { Socket(here, port) }.getOrElse { Thread.sleep(50); null } ?: Unit }
                .take(100).filterIsInstance<Socket>().first()
            thread(isDaemon = true) { runCatching { right.getInputStream().copyTo(left.getOutputStream()) } }
            runCatching {
                val buffer = ByteArray(8192)
                var seen = 0L
                while (true) {
                    val n = left.getInputStream().read(buffer)
                    if (n < 0) break
                    if (1_000_000 in seen until seen + n) buffer[(1_000_000 - seen).toInt()]++
                    seen += n
                    right.getOutputStream().write(buffer, 0, n)
                }
            }
        }
        other.meet(guest, Hello(1, 1), y.take)
        x.get()
        y.get()
        val p = Answer<Moved>()
        val q = Answer<Moved>()
        a.data({ _, _ -> }, p.take)
        other.data({ _, _ -> }, q.take)
        assertEquals(Reason.Checksum, p.get().second?.reason)
        assertEquals(Reason.Checksum, q.get().second?.reason)
        listOf(a, other).forEach { it.close() }
        between.close()
    }

    @Test
    fun onlyTheSameNetworkFits() {
        fun at(vararg n: Int) = n.map { it.toByte() }.toByteArray()
        assertTrue(sameNet(at(192, 0, 2, 1), at(192, 0, 2, 200), 24))
        assertFalse(sameNet(at(192, 0, 2, 1), at(192, 0, 3, 1), 24))
        assertTrue(sameNet(at(192, 0, 2, 1), at(192, 0, 3, 1), 23))
        assertFalse(sameNet(at(192, 0, 2, 1), at(192, 0, 2, 1), 0))
        assertFalse(sameNet(ByteArray(16), ByteArray(16), 24))
    }
}
