package id.sentrixgroup.srsendd.trial

/** The addresses in the group. They stay in memory and are never shown. */
class Net(val mine: java.net.Inet4Address, val owner: java.net.Inet4Address, val prefix: Int, val isOwner: Boolean, val freq: Int = 0)

/** Wi-Fi Direct of the phone. Every answer comes on the thread of the caller's clock, at most once. */
interface Wifi {
    var onEvent: (Event) -> Unit

    /** Clears what an earlier run left behind. A group of somebody else is a failure. */
    fun clean(done: (Fail?) -> Unit)

    fun create(done: (Fail?) -> Unit)

    fun join(retry: Boolean, done: (Fail?) -> Unit)

    fun announce(done: (Fail?) -> Unit)

    /** Stays findable for the ones that search. */
    fun listen()

    fun search(done: (Fail?) -> Unit)

    fun invite(id: String, retry: Boolean, done: (Fail?) -> Unit)

    fun address(done: (Net?) -> Unit)

    fun close(group: Boolean, done: (Fail?) -> Unit)

    /** The end: nothing is called after this. */
    fun shut()
}

data class Hello(val round: Int, val total: Int)

data class Moved(val sentMillis: Long, val receivedMillis: Long, val bytes: Long)

/** The socket and the test data. */
interface Talk {
    /** [hello]: from the driver to the other one, which gets it as the answer. */
    fun meet(net: Net, hello: Hello?, done: (Hello?, Fail?) -> Unit)

    fun data(progress: (Long, Long) -> Unit, done: (Moved?, Fail?) -> Unit)

    fun close()
}

/** Runs the block after so many milliseconds, unless what it returns is called first. */
typealias Clock = (Long, () -> Unit) -> (() -> Unit)

/** Carries out what the [Machine] says. All on one thread. */
class Run(
    val machine: Machine,
    private val wifi: Wifi,
    private val talk: Talk,
    private val clock: Clock,
    private val changed: () -> Unit,
    private val finished: () -> Unit,
) {
    var done = 0L
        private set
    var size = 0L
        private set
    val moved = HashMap<Int, Moved>()

    private var stopLimit: (() -> Unit)? = null
    private var stopAgain: (() -> Unit)? = null
    private val waiting = ArrayDeque<Event>()
    private var working = false

    fun start() {
        wifi.onEvent = ::on
        working = true
        carryOut(machine.start())
        working = false
        drain()
    }

    fun leave() = on(Event.Leave)

    fun pick(id: String) = on(Event.Picked(id))

    private fun on(e: Event) {
        waiting += e
        if (!working) drain()
    }

    /** One after the other: an answer that comes at once must not overtake the acts before it. */
    private fun drain() {
        working = true
        while (waiting.isNotEmpty()) carryOut(machine.on(waiting.removeFirst()))
        working = false
        changed()
    }

    private fun carryOut(acts: List<Act>) {
        for (act in acts) {
            val gen = machine.gen
            when (act) {
                is Act.Limit -> {
                    // A new step or its end: the next try of before is off.
                    stopLimit?.invoke()
                    stopAgain?.invoke()
                    stopLimit = clock(act.millis) { on(Event.Limit(gen)) }
                }
                is Act.Again -> {
                    stopAgain?.invoke()
                    stopAgain = clock(act.millis) { on(Event.Again(gen)) }
                }
                is Act.Invite -> tried(gen) { wifi.invite(act.id, act.retry, answer(gen)) }
                is Act.Close -> tried(gen) {
                    talk.close()
                    wifi.close(act.group, answer(gen))
                }
                is Act.Do -> tried(gen) { step(act, gen) }
                Act.Finish -> {
                    stopLimit?.invoke()
                    stopAgain?.invoke()
                    runCatching { talk.close() }
                    runCatching { wifi.shut() }
                    finished()
                }
            }
        }
    }

    private fun step(act: Act.Do, gen: Int) {
        when (act.step) {
            Step.Clean -> wifi.clean(answer(gen))
            Step.Create -> wifi.create(answer(gen))
            Step.Join -> wifi.join(act.retry, answer(gen))
            Step.Announce -> wifi.announce(answer(gen))
            Step.Wait -> wifi.listen()
            Step.Search -> wifi.search(answer(gen))
            Step.Address -> ask(gen)
            Step.Meet -> talk.meet(net!!, if (machine.role.driver) Hello(machine.round, machine.total) else null) { hello, fail ->
                on(if (hello != null) Event.Met(gen, hello.round, hello.total) else Event.Bad(gen, fail ?: Fail(Reason.Lost)))
            }
            Step.Data -> {
                done = 0
                size = 0
                val attempt = machine.attempt
                talk.data({ now, of ->
                    if (machine.gen == gen) {
                        done = now
                        size = of
                        changed()
                    }
                }) { result, fail ->
                    if (result != null && machine.gen == gen) moved[attempt] = result
                    on(if (result != null) Event.Ok(gen) else Event.Bad(gen, fail ?: Fail(Reason.Lost)))
                }
            }
            Step.Invite, Step.Close -> error("has an act of its own")
        }
    }

    var net: Net? = null
        private set

    /** The address comes a moment after the group. The limit of the step ends the asking. */
    private fun ask(gen: Int) {
        wifi.address { found ->
            if (machine.gen != gen) return@address
            if (found == null) {
                clock(500) { if (machine.gen == gen) tried(gen) { ask(gen) } }
            } else {
                net = found
                on(Event.Ok(gen))
            }
        }
    }

    private fun answer(gen: Int): (Fail?) -> Unit = { fail -> on(if (fail == null) Event.Ok(gen) else Event.Bad(gen, fail)) }

    private fun tried(gen: Int, block: () -> Unit) {
        try {
            block()
        } catch (e: Exception) {
            on(Event.Bad(gen, failOf(e)))
        }
    }
}

private val ERRNO = Regex("""\bE[A-Z]{3,15}\b""")

/** What went wrong, without the message: that can hold an address. */
fun failOf(e: Exception): Fail {
    val errno = generateSequence<Throwable>(e) { it.cause }.take(5).mapNotNull { ERRNO.find(it.message.orEmpty())?.value }.firstOrNull()
    return Fail(if (e is SecurityException) Reason.Refused else if (e is java.io.IOException) Reason.Lost else Reason.System, errno ?: e.javaClass.simpleName)
}
