package id.sentrixgroup.srsendd

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.TrafficStats
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.SystemClock
import android.system.Os
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import java.io.DataInputStream
import java.io.File
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest
import java.util.Random
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * One end of a real transfer between two phones with a network of their own.
 * apps/android/scripts/direct-test.py starts it on two emulators, carries the
 * code from one to the other and reads result.txt. Without its arguments there
 * is nothing to do. No address, name or code is written but in code.txt and
 * scan.txt, which the script takes away.
 */
class DirectTransferTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private val args: Bundle = InstrumentationRegistry.getArguments()
    private val home = File(context.filesDir, "direct").apply { mkdirs() }
    private val begun = SystemClock.elapsedRealtime()
    private val lines = ArrayList<String>()

    private fun note(name: String, value: Any?) = synchronized(lines) {
        lines += "$name=$value"
        put("notes.txt", lines.joinToString("\n"))
    }

    /** In one go: the script looks for it all the time. */
    private fun put(name: String, text: String) {
        val file = File(home, "$name.new")
        file.writeText(text)
        file.renameTo(File(home, name))
    }

    private fun now() = SystemClock.elapsedRealtime() - begun

    private fun number(name: String, or: Long) = args.getString(name)?.toLong() ?: or

    private fun until(seconds: Long, found: () -> Boolean): Boolean {
        val end = SystemClock.elapsedRealtime() + seconds * 1000
        while (!found()) {
            if (SystemClock.elapsedRealtime() > end) return false
            Thread.sleep(50)
        }
        return true
    }

    /** The link, with its answers for a thread that waits. */
    private inner class Group(group: DirectGroup, host: Boolean) {
        @Volatile var net: DirectNet? = null
        @Volatile var ready = 0
        @Volatile var ended = false
        private val over = CountDownLatch(1)
        private lateinit var link: DirectLink

        init {
            onMain {
                link = DirectWifi.link(
                    context, group, host,
                    onReady = {
                        net = it
                        ready++
                        note("ready", now())
                    },
                    onEnd = {
                        ended = true
                        note("group_end", it?.name ?: "asked")
                        over.countDown()
                    },
                )
                link.start()
            }
        }

        /** Before the end: the other phone may take the group down while this one still counts. */
        fun count() = note("group_redone", link.redone)

        fun close() {
            onMain { link.leave() }
            note("group_closed", over.await(40, TimeUnit.SECONDS))
        }
    }

    private fun onMain(block: () -> Unit) = instrumentation.runOnMainSync(block)

    /** What the engine says, as numbers only. */
    private inner class Ear(val onEvent: (Int, String?, Long, Long) -> Unit) : Native.Listener {
        @Volatile var last: Pair<Int, Long>? = null
        @Volatile var done = 0L

        override fun onEvent(handle: Long, kind: Int, text: String?, extra: String?, a: Long, b: Long) {
            when (kind) {
                Native.PROGRESS -> {
                    if (done == 0L && a > 0) note("first_progress", now())
                    done = a
                    put("step.txt", "data $a")
                }
                // The text of these may hold an address or a name.
                Native.TICKET, Native.PEER, Native.OFFER, Native.FILE_DONE -> {}
                else -> note("event", "${now()} $kind $a")
            }
            if (kind == Native.DONE) note("moved", extra)
            onEvent(kind, text, a, b)
            if (kind == Native.DONE || kind == Native.FAILED) {
                note("end_ms", now())
                last = kind to a
            }
        }
    }

    private fun sha(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val block = ByteArray(1 shl 18)
            while (true) {
                val n = input.read(block)
                if (n < 0) break
                digest.update(block, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private fun networks() {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        fun kind(c: NetworkCapabilities?) = when {
            c == null -> "none"
            c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
            c.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "mobile"
            else -> "other"
        }
        note("default_network", kind(manager.activeNetwork?.let(manager::getNetworkCapabilities)))
        @Suppress("DEPRECATION")
        note("networks", manager.allNetworks.map { kind(manager.getNetworkCapabilities(it)) }.sorted().joinToString(","))
    }

    /** Bytes for each network card: which one carried the data. Only the names of the cards. */
    private fun cards(): Map<String, Long> = if (Build.VERSION.SDK_INT < 31) {
        emptyMap()
    } else {
        NetworkInterface.getNetworkInterfaces().asSequence().map { it.name }.filter { it != "lo" }
            .associateWith { TrafficStats.getRxBytes(it).coerceAtLeast(0) + TrafficStats.getTxBytes(it).coerceAtLeast(0) }
    }

    private fun carried(before: Map<String, Long>) {
        for ((card, bytes) in cards()) note("card_$card", bytes - (before[card] ?: 0))
    }

    /** What lies there: files and bytes. */
    private fun inside(dir: File) = dir.walkTopDown().filter { it.isFile }.toList().let { f -> "${f.size} ${f.sumOf { it.length() }}" }

    @Test
    fun oneEnd() {
        val role = args.getString("direct_role")
        assumeTrue("only for two phones", role != null)
        if (args.getString("batches") == "0") Os.setenv("SRSENDD_NO_BATCHES", "1", true)
        val locks = SystemLocks(context)
        // In front, as for a person: up to Android 12 the system makes no group for an app that is not.
        ActivityScenario.launch(MainActivity::class.java).use {
            locks.hold(1_800_000)
            try {
                networks()
                if (role == "host") host() else guest()
            } catch (e: Exception) {
                // Without the message: it can hold an address.
                note("broke", e.javaClass.simpleName)
            } finally {
                locks.release()
                put("result.txt", synchronized(lines) { lines.joinToString("\n") })
            }
        }
    }

    private fun source(size: Long): File {
        val file = File(home, "source.bin")
        if (file.length() != size) {
            val random = Random(SystemClock.elapsedRealtimeNanos())
            val block = ByteArray(1 shl 20)
            file.outputStream().use { out ->
                var left = size
                while (left > 0) {
                    random.nextBytes(block)
                    val n = minOf(left, block.size.toLong()).toInt()
                    out.write(block, 0, n)
                    left -= n
                }
            }
        }
        return file
    }

    private fun host() {
        val size = number("size", 20_000_000)
        val tcp = args.getString("tcp") == "1"
        val file = if (tcp) null else source(size)
        if (file != null) note("sha", sha(file))
        val start = now()
        note("start", start)
        val secret = DirectGroup.new()
        val group = Group(secret, host = true)
        if (!until(150) { group.net != null || group.ended } || group.net == null) return note("no_group", now())
        val net = group.net!!
        val before = cards()
        if (tcp) {
            plainSend(net, size) { put("code.txt", DirectCode(secret.at(net.freq), "srs" + "0".repeat(20)).text()) }
        } else {
            val ear = Ear { kind, text, _, _ ->
                if (kind == Native.TICKET) put("code.txt", DirectCode(secret.at(net.freq), text!!).text())
            }
            val opener = object : Native.Opener {
                override fun open(index: Int) = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).detachFd()
            }
            val handle = NativeEngine.startSend(ear, opener, arrayOf("big.bin"), longArrayOf(size), longArrayOf(0), null, only = net.mine.hostAddress)
            wait(ear, group, handle)
        }
        carried(before)
        group.close()
    }

    /** Until the transfer is over. A group that is gone for good, or a silence of two minutes after data began, ends it as a person would. */
    private fun wait(ear: Ear, group: Group, handle: Long) {
        val screen = context.getSystemService(PowerManager::class.java)
        var dark = 0L
        var seen = -1L
        var since = SystemClock.elapsedRealtime()
        val quiet = number("quiet", 120) * 1000
        until(number("limit", 900)) {
            if (ear.done != seen) {
                if (!screen.isInteractive && seen >= 0) dark += ear.done - seen
                seen = ear.done
                since = SystemClock.elapsedRealtime()
            }
            val dead = group.ended || seen > 0 && SystemClock.elapsedRealtime() - since > quiet
            if (dead && ear.last == null) {
                note("stopped_because", if (group.ended) "group" else "quiet")
                Native.stop(handle)
                until(20) { ear.last != null }
            }
            dead || ear.last != null
        }
        group.count()
        note("dark_bytes", dark)
        note("ended", ear.last?.let { "${it.first} ${it.second}" })
    }

    private fun guest() {
        val out = File(home, "out")
        val data = File(home, "data")
        if (args.getString("keep") != "1") {
            out.deleteRecursively()
            data.deleteRecursively()
        }
        out.mkdirs()
        data.mkdirs()
        put("step.txt", "waiting")
        val scan = File(home, "scan.txt")
        if (!until(200) { scan.exists() }) return note("no_code", now())
        val code = DirectCode.parse(scan.readText()) ?: return note("bad_code", now())
        note("start", now())
        val group = Group(code.group, host = false)
        if (!until(320) { group.net != null || group.ended } || group.net == null) return note("no_group", now())
        val before = cards()
        if (args.getString("tcp") == "1") {
            plainReceive(group.net!!, number("size", 0))
        } else {
            var handle = 0L
            val hold = number("hold", 0)
            val ear = Ear { kind, _, _, _ ->
                if (kind == Native.OFFER) {
                    note("offer", now())
                    Thread {
                        Thread.sleep(hold * 1000)
                        note("before_accept_out", inside(out))
                        note("before_accept_data", inside(data))
                        note("before_accept_bytes", cards().filter { it.key.contains("p2p") }.map { it.value - (before[it.key] ?: 0) }.sum())
                        note("answer", now())
                        NativeEngine.answer(handle, args.getString("refuse") != "1")
                    }.start()
                }
            }
            handle = NativeEngine.startReceive(ear, code.ticket, out.path, data.path, only = group.net!!.mine.hostAddress)
            wait(ear, group, handle)
            note("out", inside(out))
            File(out, "big.bin").takeIf { it.exists() }?.let { note("sha", sha(it)) }
        }
        carried(before)
        group.close()
    }

    // ---- The same over plain TCP, to compare: with a SHA-256 on both ends, without a disk. ----

    private fun plainSend(net: DirectNet, size: Long, listening: () -> Unit) = ServerSocket().use { server ->
        server.bind(InetSocketAddress(net.mine, PORT))
        server.soTimeout = 300_000
        listening()
        server.accept().use { socket ->
            val block = ByteArray(1 shl 18).also { Random(1).nextBytes(it) }
            val digest = MessageDigest.getInstance("SHA-256")
            val start = now()
            var left = size
            while (left > 0) {
                val n = minOf(left, block.size.toLong()).toInt()
                digest.update(block, 0, n)
                socket.getOutputStream().write(block, 0, n)
                left -= n
            }
            socket.getOutputStream().write(digest.digest())
            note("tcp_same", socket.getInputStream().read() == 1)
            note("tcp_ms", now() - start)
        }
    }

    private fun plainReceive(net: DirectNet, size: Long) = Socket().use { socket ->
        socket.bind(InetSocketAddress(net.mine, 0))
        socket.connect(InetSocketAddress(net.owner, PORT), 20_000)
        socket.soTimeout = 60_000
        val input = DataInputStream(socket.getInputStream())
        val block = ByteArray(1 shl 18)
        val digest = MessageDigest.getInstance("SHA-256")
        var first = 0L
        var left = size
        while (left > 0) {
            val n = input.read(block, 0, minOf(left, block.size.toLong()).toInt())
            check(n > 0)
            if (first == 0L) {
                first = now()
                note("first_progress", first)
            }
            digest.update(block, 0, n)
            left -= n
        }
        val same = MessageDigest.isEqual(ByteArray(32).also(input::readFully), digest.digest())
        socket.getOutputStream().write(if (same) 1 else 0)
        note("tcp_same", same)
        note("tcp_ms", now() - first)
    }

    private companion object {
        const val PORT = 47931
    }
}
