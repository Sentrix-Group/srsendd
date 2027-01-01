package id.sentrixgroup.srsendd.trial

import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.io.IOException
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread

/** Both are in the network of the group. */
fun sameNet(a: ByteArray, b: ByteArray, prefix: Int): Boolean {
    if (a.size != 4 || b.size != 4 || prefix !in 1..32) return false
    val mask = -1 shl (32 - prefix)
    return ByteBuffer.wrap(a).int and mask == ByteBuffer.wrap(b).int and mask
}

/**
 * Test data over plain TCP. The owner of the group listens on its address in
 * the group and nowhere else, and takes the first one that knows the token.
 * Then the driver sends [bytes], and after it the other one, each with a SHA-256.
 */
class Wire(private val token: ByteArray, private val bytes: Long, private val post: (() -> Unit) -> Unit, private val port: Int = PORT) : Talk {
    /** What belongs to one round: closing it ends its threads. */
    private class Round {
        @Volatile var closed = false
        @Volatile var server: ServerSocket? = null
        @Volatile var socket: Socket? = null
        @Volatile var stalled = false
        val moved = AtomicLong()

        fun close() {
            closed = true
            runCatching { server?.close() }
            runCatching { socket?.close() }
        }
    }

    private class Wrong(val reason: Reason) : IOException()

    private var round: Round? = null
    private var driver = false

    override fun meet(net: Net, hello: Hello?, done: (Hello?, Fail?) -> Unit) {
        close()
        val r = Round()
        round = r
        driver = hello != null
        thread(isDaemon = true, name = "meet") {
            try {
                val got = if (net.isOwner) accept(r, net, hello) else greet(dial(r, net), hello)
                post { done(got, null) }
            } catch (e: Exception) {
                r.close()
                post { done(null, reason(r, e)) }
            }
        }
    }

    private fun greet(socket: Socket, hello: Hello?): Hello {
        socket.tcpNoDelay = true
        socket.soTimeout = GREET
        val input = DataInputStream(socket.getInputStream())
        val output = DataOutputStream(socket.getOutputStream())
        if (hello != null) {
            output.write(ByteBuffer.allocate(16).putInt(hello.round).putInt(hello.total).putLong(bytes).array())
            if (input.readByte() != YES) throw Wrong(Reason.WrongPeer)
            socket.soTimeout = QUIET
            return hello
        }
        val got = Hello(input.readInt(), input.readInt())
        val fits = got.total in 1..Machine.MOST && got.round in 1..got.total && input.readLong() == bytes
        output.write(byteArrayOf(if (fits) YES else NO))
        if (!fits) throw Wrong(Reason.WrongPeer)
        socket.soTimeout = QUIET
        return got
    }

    /** One whose line breaks before both know the round does not end the wait: it comes back. */
    private fun accept(r: Round, net: Net, hello: Hello?): Hello {
        val server = ServerSocket()
        r.server = server
        server.reuseAddress = true
        server.bind(InetSocketAddress(net.mine, port), 2)
        server.soTimeout = 1000
        while (!r.closed) {
            val socket = try {
                server.accept()
            } catch (_: SocketTimeoutException) {
                continue
            }
            r.socket = socket
            if (r.closed) break
            if (sameNet(socket.inetAddress.address, net.mine.address, net.prefix) && knows(socket)) {
                try {
                    val got = greet(socket, hello)
                    // Nobody else gets in from here on.
                    server.close()
                    return got
                } catch (e: IOException) {
                    if (e is Wrong) throw e
                }
            }
            r.socket = null
            runCatching { socket.close() }
        }
        r.close()
        throw EOFException()
    }

    /** The one that came in has to say the token, all of it within a few seconds. */
    private fun knows(socket: Socket): Boolean = try {
        val end = System.nanoTime() + 5_000_000_000L
        val got = ByteArray(MAGIC.size + token.size)
        var at = 0
        while (at < got.size) {
            val left = (end - System.nanoTime()) / 1_000_000
            if (left <= 0) throw SocketTimeoutException()
            socket.soTimeout = left.toInt().coerceAtLeast(1)
            val n = socket.getInputStream().read(got, at, got.size - at)
            if (n < 0) throw EOFException()
            at += n
        }
        val same = MessageDigest.isEqual(got, MAGIC + token)
        if (same) socket.getOutputStream().write(byteArrayOf(YES))
        same
    } catch (_: IOException) {
        false
    }

    /** The owner may not listen yet: again until the step ends. */
    private fun dial(r: Round, net: Net): Socket {
        var last: Exception = EOFException()
        val end = System.nanoTime() + DIAL * 1_000_000_000L
        while (!r.closed && System.nanoTime() < end) {
            val socket = Socket()
            r.socket = socket
            try {
                socket.bind(InetSocketAddress(net.mine, 0))
                socket.connect(InetSocketAddress(net.owner, port), 5000)
                socket.soTimeout = 6000
                socket.getOutputStream().write(MAGIC + token)
                if (socket.getInputStream().read() == YES.toInt()) return socket
                last = Wrong(Reason.WrongPeer)
            } catch (e: IOException) {
                last = e
            }
            runCatching { socket.close() }
            Thread.sleep(700)
        }
        throw last
    }

    override fun data(progress: (Long, Long) -> Unit, done: (Moved?, Fail?) -> Unit) {
        val r = round
        val socket = r?.socket
        if (r == null || socket == null) {
            post { done(null, Fail(Reason.Lost)) }
            return
        }
        // Reading ends by itself after a while, writing does not: this ends both.
        thread(isDaemon = true, name = "watch") {
            var last = -1L
            var since = System.nanoTime()
            while (!r.closed) {
                val now = r.moved.get()
                if (now != last) {
                    last = now
                    since = System.nanoTime()
                    post { progress(now, bytes * 2) }
                } else if (System.nanoTime() - since > QUIET * 1_000_000L) {
                    r.stalled = true
                    r.close()
                }
                Thread.sleep(300)
            }
        }
        thread(isDaemon = true, name = "data") {
            try {
                val input = DataInputStream(socket.getInputStream().buffered(CHUNK))
                val output = socket.getOutputStream()
                val sent: Long
                val received: Long
                if (driver) {
                    sent = send(r, input, output)
                    received = receive(r, input, output)
                } else {
                    received = receive(r, input, output)
                    sent = send(r, input, output)
                }
                // Both have all: the group goes only when the other one knows that too.
                runCatching {
                    output.write(byteArrayOf(YES))
                    socket.soTimeout = 3000
                    input.read()
                }
                r.close()
                post { done(Moved(sent, received, bytes), null) }
            } catch (e: Exception) {
                val fail = reason(r, e)
                r.close()
                post { done(null, fail) }
            }
        }
    }

    /** Until the other one has checked it. */
    private fun send(r: Round, input: DataInputStream, output: java.io.OutputStream): Long {
        val start = System.nanoTime()
        val block = ByteArray(CHUNK).also(SecureRandom()::nextBytes)
        val stamp = ByteBuffer.wrap(block)
        val digest = MessageDigest.getInstance("SHA-256")
        var left = bytes
        while (left > 0) {
            // Another number in each block: no two are the same.
            stamp.putLong(0, left xor start)
            val n = minOf(left, CHUNK.toLong()).toInt()
            digest.update(block, 0, n)
            output.write(block, 0, n)
            left -= n
            r.moved.addAndGet(n.toLong())
        }
        output.write(digest.digest())
        output.flush()
        if (input.readByte() != YES) throw Wrong(Reason.Checksum)
        return (System.nanoTime() - start) / 1_000_000
    }

    /** Counted from the first byte, and thrown away after the sum. */
    private fun receive(r: Round, input: DataInputStream, output: java.io.OutputStream): Long {
        val block = ByteArray(CHUNK)
        val digest = MessageDigest.getInstance("SHA-256")
        var start = 0L
        var left = bytes
        while (left > 0) {
            val n = input.read(block, 0, minOf(left, CHUNK.toLong()).toInt())
            if (n < 0) throw EOFException()
            if (start == 0L) start = System.nanoTime()
            digest.update(block, 0, n)
            left -= n
            r.moved.addAndGet(n.toLong())
        }
        val sum = ByteArray(32).also(input::readFully)
        val same = MessageDigest.isEqual(sum, digest.digest())
        output.write(byteArrayOf(if (same) YES else NO))
        output.flush()
        if (!same) throw Wrong(Reason.Checksum)
        return (System.nanoTime() - start) / 1_000_000
    }

    private fun reason(r: Round, e: Exception): Fail = when {
        e is Wrong -> Fail(e.reason)
        r.stalled || e is SocketTimeoutException -> Fail(Reason.Stalled)
        else -> failOf(e)
    }

    override fun close() {
        round?.close()
        round = null
    }

    companion object {
        const val PORT = 47931
        const val BYTES = 200_000_000L

        /** Nothing moves for so many milliseconds: over. */
        const val QUIET = 25_000
        private const val GREET = 10_000
        private const val DIAL = 35
        private const val CHUNK = 256 * 1024
        private const val YES: Byte = 1
        private const val NO: Byte = 0
        private val MAGIC = "SRT1".toByteArray()
    }
}
