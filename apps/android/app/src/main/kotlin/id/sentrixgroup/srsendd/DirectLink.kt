package id.sentrixgroup.srsendd

import java.net.Inet4Address

/** The addresses in the group and its network card. They stay in memory and are never shown. */
class DirectNet(val mine: Inet4Address, val owner: Inet4Address, val card: String, val isOwner: Boolean, val freq: Int = 0)

/** [again]: worth another try within the same step. [final]: the whole thing would fail the same way again. */
enum class DirectReason(val again: Boolean = false, val final: Boolean = false) {
    Refused(final = true),
    WifiOff(final = true),
    NoDirect(final = true),

    /** A group of another app: a screen on a TV, a printer. Not ours to end. */
    InUse(final = true),
    Busy(again = true),
    System(again = true),
    NoAddress,
    NoGroup,
    TimedOut,
    Lost,

    /** The group was still there after it was taken down. */
    Remains,
    Left(final = true),
}

/** Wi-Fi Direct of the phone. Every answer comes on the main thread, null for yes. */
interface DirectAir {
    enum class Event { Connected, Lost, Broke, NoAddress, WifiOff }

    var onEvent: (Event) -> Unit

    /** Clears what an earlier run left behind. */
    fun clean(done: (DirectReason?) -> Unit)

    fun create(done: (DirectReason?) -> Unit)

    fun join(retry: Boolean, done: (DirectReason?) -> Unit)

    /** Null while there is none yet. */
    fun address(done: (DirectNet?) -> Unit)

    fun close(done: (DirectReason?) -> Unit)

    /** The end: nothing is called after this. */
    fun shut()
}

/**
 * The network between two phones for one transfer: the sender makes a group,
 * the receiver joins it. [onReady] comes when this phone has its address there.
 * For a receiver it comes again after it lost the group and found it again: the
 * address may be another one, so it receives again with the same ticket. [onEnd]
 * comes once, when the group is down, with the reason if nobody asked for it.
 *
 * Every step has a limit. All on one thread; it knows nothing about Android.
 */
class DirectLink(
    private val air: DirectAir,
    private val host: Boolean,
    private val later: (Long, () -> Unit) -> (() -> Unit),
    private val onReady: (DirectNet) -> Unit,
    private val onEnd: (DirectReason?) -> Unit,
) {
    enum class Step { Clean, Create, Join, Address, Ready, Close, Over }

    var step = Step.Clean
        private set

    /** How often the group had to be made or joined again. For the tests. */
    var redone = 0
        private set

    private var gen = 0
    private var refusals = 0
    private var inARow = 0
    private var ours = false
    private var why: DirectReason? = null
    private var stopLimit: (() -> Unit)? = null
    private var stopAgain: (() -> Unit)? = null

    fun start() {
        air.onEvent = ::heard
        begin(Step.Clean)
    }

    /** The transfer is over, or the person left: takes the group down. */
    fun leave() {
        if (step != Step.Close && step != Step.Over) end(null)
    }

    private fun begin(next: Step) {
        gen++
        stopLimit?.invoke()
        stopAgain?.invoke()
        stopLimit = null
        stopAgain = null
        step = next
        refusals = 0
        val now = gen
        limitOf(next)?.let { stopLimit = later(it) { if (gen == now) failed(DirectReason.TimedOut) } }
        ask(retry = false)
    }

    private fun ask(retry: Boolean) {
        val now = gen
        val answer = { reason: DirectReason? -> if (gen == now) answered(reason) }
        try {
            when (step) {
                Step.Clean -> air.clean(answer)
                Step.Create -> {
                    ours = true
                    air.create(answer)
                }
                Step.Join -> {
                    ours = true
                    again(REJOIN)
                    air.join(retry, answer)
                }
                // The address comes a moment after the group.
                Step.Address -> air.address { net ->
                    if (gen != now) return@address
                    if (net == null) {
                        again(500)
                    } else {
                        inARow = 0
                        begin(Step.Ready)
                        onReady(net)
                    }
                }
                Step.Close -> if (ours) air.close(answer) else answer(null)
                Step.Ready, Step.Over -> {}
            }
        } catch (_: SecurityException) {
            answer(DirectReason.Refused)
        } catch (_: RuntimeException) {
            answer(DirectReason.System)
        }
    }

    private fun again(millis: Long) {
        stopAgain?.invoke()
        val now = gen
        stopAgain = later(millis) { if (gen == now) ask(retry = true) }
    }

    private fun answered(reason: DirectReason?) {
        when {
            step == Step.Close -> over(reason)
            reason != null -> if (reason.again && step != Step.Clean && ++refusals < TRIES) again(PAUSE) else failed(reason)
            step == Step.Clean -> begin(if (host) Step.Create else Step.Join)
            step == Step.Create -> begin(Step.Address)
            // A join that the system took is no more than that: the connection says when it is done.
        }
    }

    private fun heard(event: DirectAir.Event) {
        when (event) {
            DirectAir.Event.Connected -> if (step == Step.Join) begin(Step.Address)
            DirectAir.Event.Broke -> if (step == Step.Join) again(SOON) else if (step == Step.Address && host) failed(DirectReason.NoGroup)
            // The one that makes the group is in the address step before there is one.
            DirectAir.Event.Lost -> if (step == Step.Ready || step == Step.Address && !host) failed(DirectReason.Lost)
            DirectAir.Event.NoAddress -> if (step == Step.Address) failed(DirectReason.NoAddress)
            DirectAir.Event.WifiOff -> if (step != Step.Close && step != Step.Over) failed(DirectReason.WifiOff)
        }
    }

    /**
     * A group without an address or one that did not come is made again, with the
     * same name. The one that joined looks for it again. A group that was in use
     * is not made again: the address in the ticket would be another one.
     */
    private fun failed(reason: DirectReason) {
        if (step == Step.Close) return over(reason)
        val redo = !reason.final && !reason.again && inARow < REDOS &&
            if (host) step == Step.Create || step == Step.Address else step == Step.Address || step == Step.Ready
        if (redo) {
            inARow++
            redone++
            begin(Step.Clean)
        } else {
            end(reason)
        }
    }

    private fun end(reason: DirectReason?) {
        why = reason
        begin(Step.Close)
    }

    private fun over(closing: DirectReason?) {
        begin(Step.Over)
        air.shut()
        onEnd(why ?: closing)
    }

    private fun limitOf(s: Step): Long? = when (s) {
        Step.Clean, Step.Close -> 20_000L
        Step.Create -> 30_000L
        Step.Address -> if (host) 12_000L else 30_000L
        Step.Join -> 90_000L
        Step.Ready, Step.Over -> null
    }

    companion object {
        /** A step that the system refuses for the moment is tried this often. */
        const val TRIES = 6
        const val PAUSE = 3_000L
        const val SOON = 300L
        const val REJOIN = 30_000L
        const val REDOS = 3
    }
}
