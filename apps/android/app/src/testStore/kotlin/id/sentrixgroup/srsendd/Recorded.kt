package id.sentrixgroup.srsendd

/** An engine that only remembers what the app asked of it, for the tests that run on the JVM alone. */
internal class Recorded : Engine {
    val texts = ArrayList<String?>()
    val sent = ArrayList<List<String>>()
    val received = ArrayList<String>()
    val answers = ArrayList<Boolean>()
    var near: Native.Listener? = null
    var nearHandle = 0L
    var nearStarts = 0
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

    override fun answer(handle: Long, accept: Boolean) {
        answers += accept
    }

    override fun stop(handle: Long) {}

    override fun release(handle: Long) {}

    private fun start(listener: Native.Listener): Long {
        near = listener
        nearStarts++
        nearHandle = next++
        return nearHandle
    }

    override fun nearVisible(listener: Native.Listener, known: Array<ByteArray>) = start(listener)

    override fun nearFind(listener: Native.Listener, known: Array<ByteArray>) = start(listener)
}

/** Made up: it has the form of a ticket and is nobody's. */
internal val MADE_UP_TICKET = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6)
