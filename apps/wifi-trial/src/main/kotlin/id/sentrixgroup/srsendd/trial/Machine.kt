package id.sentrixgroup.srsendd.trial

/** What this phone does. The [driver] counts the rounds and sends first; the other one follows. */
enum class Role(val driver: Boolean, val words: String) {
    QrHost(true, "Kirim lewat QR (membuat grup)"),
    QrGuest(false, "Scan QR (masuk ke grup)"),
    ListSender(true, "Cari di sekitar (mengundang)"),
    ListReceiver(false, "Terlihat di sekitar (diundang)"),
    ;

    val list get() = this == ListSender || this == ListReceiver
}

enum class Step(val words: String) {
    Clean("Bersihkan sisa grup"),
    Create("Buat grup"),
    Join("Masuk ke grup"),
    Announce("Umumkan diri"),
    Wait("Tunggu undangan"),
    Search("Cari perangkat"),
    Invite("Undang perangkat"),
    Address("Tunggu alamat"),
    Meet("Sambungkan soket"),
    Data("Kirim dan terima data"),
    Close("Bubarkan grup"),
}

/** [again]: worth another try within the same step. [final]: another round would fail the same way. */
enum class Reason(val words: String, val again: Boolean = false, val final: Boolean = false) {
    Refused("izin ditolak", final = true),
    WifiOff("Wi-Fi mati", final = true),
    NoDirect("perangkat ini tidak punya Wi-Fi Direct", final = true),
    InUse("Wi-Fi Direct sedang dipakai aplikasi lain", final = true),
    Busy("sistem sedang sibuk", again = true),
    System("ditolak sistem tanpa alasan", again = true),
    Away("perangkatnya tidak terlihat lagi", again = true),
    NoAddress("grup tidak punya alamat"),
    NoGroup("grup gagal terbentuk"),
    Nobody("tidak ada yang terlihat", final = true),
    Declined("undangan ditolak atau tidak dijawab"),
    TimedOut("waktu habis"),
    Lost("sambungan putus"),
    Stalled("data berhenti mengalir"),
    WrongPeer("yang tersambung bukan perangkat pasangannya"),
    Checksum("data yang sampai berbeda"),
    Remains("grup masih ada setelah dibubarkan"),
    Left("dibatalkan", final = true),
}

/** [detail] is only ever a class name, an errno name or counts of our own, never a message: those can hold addresses. */
data class Fail(val reason: Reason, val detail: String? = null) {
    val words get() = reason.words + if (detail != null) " ($detail)" else ""
}

/** One step of one attempt: how long it took, how many tries, and why it failed. */
data class Note(val attempt: Int, val step: Step, val millis: Long, val tries: Int, val fail: Fail?)

/**
 * One attempt. [round]: the number the driver gave it, which both phones agree on; null when they never
 * met. [redone]: how often the group had to be made or joined again before that.
 */
data class Attempt(val number: Int, val fail: Fail?, val round: Int?, val redone: Int)

sealed interface Event {
    /** The step with this number did its work, or failed. An answer to an earlier step is ignored. */
    data class Ok(val gen: Int) : Event

    data class Bad(val gen: Int, val fail: Fail) : Event

    data class Limit(val gen: Int) : Event

    data class Again(val gen: Int) : Event

    /** The other phone answered on the socket. The driver says which round it is. */
    data class Met(val gen: Int, val round: Int, val total: Int) : Event

    /** The phone is in a group, or no longer. */
    data object Connected : Event

    data object Lost : Event

    /** The system gave up making or joining the group, and says so. */
    data object Broke : Event

    /** The group is ours and up, but its network card got no address in time. [shape]: what there was, in counts. */
    data class NoAddress(val shape: String) : Event

    /** The invited device no longer counts as invited. */
    data object Declined : Event

    data class Seen(val ids: Set<String>) : Event

    data class Picked(val id: String) : Event

    data object WifiOff : Event

    data object Leave : Event
}

sealed interface Act {
    /** One clock for the step and one for the next try: a new one replaces the old one. */
    data class Limit(val millis: Long) : Act

    data class Again(val millis: Long) : Act

    data class Do(val step: Step, val retry: Boolean = false) : Act

    data class Invite(val id: String, val retry: Boolean = false) : Act

    /** [group]: there may be a group of ours. Somebody else's is left alone. */
    data class Close(val group: Boolean) : Act

    data object Finish : Act
}

/** The order of the steps, their limits, and what follows a failure. It knows nothing about Android. */
class Machine(val role: Role, total: Int, private val now: () -> Long) {
    var step: Step? = null
        private set
    var round = 1
        private set
    var total = total
        private set
    var gen = 0
        private set
    var finished = false
        private set
    val notes = ArrayList<Note>()
    val attempts = ArrayList<Attempt>()

    /** The attempt that runs now. The follower may need more of them than there are rounds. */
    val attempt get() = attempts.size + 1

    private var since = 0L
    private var tries = 1
    private var refusals = 0

    /** Times that this attempt began again, attempts in a row without the other phone, and whether it was there. */
    private var redone = 0
    private var alone = 0
    private var met = false
    private var ours = false
    private var fail: Fail? = null
    private var failedAt: Step? = null
    private var why: Reason? = null
    private var left = false
    private var picked: String? = null

    /** The device in the list was tapped: from then on it is found again without asking. */
    val chosen get() = picked != null

    /** The receiver in the list does not know how many rounds come until the driver says so. */
    private var told = role != Role.ListReceiver

    fun start(): List<Act> = enter(Step.Clean)

    fun on(e: Event): List<Act> {
        if (finished || step == null) return emptyList()
        return when (e) {
            is Event.Ok -> if (e.gen == gen) ok() else emptyList()
            is Event.Bad -> if (e.gen == gen) bad(e.fail) else emptyList()
            is Event.Limit -> if (e.gen == gen) limit() else emptyList()
            is Event.Again -> if (e.gen == gen) again() else emptyList()
            is Event.Met -> if (e.gen == gen && step == Step.Meet) met(e) else emptyList()
            Event.Connected -> if (step == Step.Join || step == Step.Announce || step == Step.Wait || step == Step.Invite) {
                ours = true
                enter(Step.Address)
            } else {
                emptyList()
            }
            Event.Broke -> when {
                step == Step.Join -> listOf(Act.Again(SOON))
                step == Step.Address && role == Role.QrHost -> failed(Fail(Reason.NoGroup))
                step == Step.Invite -> declined()
                else -> emptyList()
            }
            // In the data step the socket finds out by itself, and says more about it.
            // The one that makes the group by code is in the address step before there is one.
            Event.Lost -> if (step == Step.Meet || step == Step.Address && role != Role.QrHost) failed(Fail(Reason.Lost)) else emptyList()
            is Event.NoAddress -> if (step == Step.Address) failed(Fail(Reason.NoAddress, e.shape)) else emptyList()
            Event.Declined -> if (step == Step.Invite) declined() else emptyList()
            is Event.Seen -> if (step == Step.Search && picked != null && picked in e.ids) enter(Step.Invite) else emptyList()
            is Event.Picked -> if (step == Step.Search) {
                picked = e.id
                enter(Step.Invite)
            } else {
                emptyList()
            }
            Event.WifiOff -> if (step != Step.Close) failed(Fail(Reason.WifiOff)) else emptyList()
            Event.Leave -> {
                left = true
                if (step != Step.Close) failed(Fail(Reason.Left)) else emptyList()
            }
        }
    }

    /** It may still be on its way: a moment, then it counts. */
    private fun declined(): List<Act> {
        if (why != null) return emptyList()
        why = Reason.Declined
        return listOf(Act.Limit(GRACE))
    }

    private fun enter(next: Step): List<Act> {
        step?.let { note(it, if (it == failedAt) fail else null) }
        return begin(next)
    }

    private fun begin(next: Step): List<Act> {
        step = next
        since = now()
        tries = 1
        refusals = 0
        why = null
        gen++
        val acts = ArrayList<Act>()
        acts += Act.Limit(limitOf(next))
        when (next) {
            Step.Create, Step.Join, Step.Invite -> ours = true
            else -> {}
        }
        acts += when (next) {
            Step.Invite -> Act.Invite(picked!!)
            Step.Close -> Act.Close(ours)
            else -> Act.Do(next)
        }
        repeatAfter(next)?.let { acts += Act.Again(it) }
        return acts
    }

    private fun note(step: Step, fail: Fail?) {
        notes += Note(attempt, step, now() - since, tries, fail)
    }

    private fun ok(): List<Act> = when (step) {
        Step.Clean -> enter(
            when (role) {
                Role.QrHost -> Step.Create
                Role.QrGuest -> Step.Join
                Role.ListSender -> Step.Search
                Role.ListReceiver -> Step.Announce
            },
        )
        Step.Create -> enter(Step.Address)
        Step.Announce -> enter(Step.Wait)
        Step.Address -> enter(Step.Meet)
        Step.Data -> enter(Step.Close)
        Step.Close -> next(null)
        // Accepted by the system, no more than that: the connection says when it is done.
        else -> emptyList()
    }

    private fun met(e: Event.Met): List<Act> {
        met = true
        if (!role.driver) {
            round = e.round
            total = e.total
            told = true
        }
        return enter(Step.Data)
    }

    private fun bad(f: Fail): List<Act> {
        if (step == Step.Close) return next(f)
        val same = step == Step.Create || step == Step.Announce || step == Step.Search || step == Step.Join || step == Step.Invite || step == Step.Wait
        if (same && f.reason.again && ++refusals < TRIES) return listOf(Act.Again(PAUSE))
        return failed(f)
    }

    private fun again(): List<Act> {
        val s = step!!
        if (s == Step.Invite && why != null) return emptyList()
        tries++
        val act = if (s == Step.Invite) Act.Invite(picked!!, retry = true) else Act.Do(s, retry = true)
        return listOfNotNull(act, repeatAfter(s)?.let { Act.Again(it) })
    }

    private fun limit(): List<Act> =
        if (step == Step.Close) next(Fail(Reason.TimedOut)) else failed(Fail(if (step != Step.Invite) Reason.TimedOut else if (why == null && refusals > 0) Reason.Away else Reason.Declined))

    /**
     * Both know how to find each other again: by the name of the group, or by the token in the list. So what
     * goes wrong before they met is done again within the round. Otherwise one phone would count a round that the other one never saw.
     */
    private fun redo(f: Fail): Boolean = !f.reason.final && !f.reason.again && redone < REDOS && when (role) {
        Role.QrHost -> step == Step.Create || step == Step.Address || step == Step.Meet && f.reason == Reason.Lost
        Role.QrGuest -> (step == Step.Address || step == Step.Meet) && f.reason != Reason.WrongPeer
        else -> (step == Step.Address || step == Step.Meet) && f.reason != Reason.WrongPeer
    }

    private fun failed(cause: Fail): List<Act> {
        val f = if (step == Step.Search && picked == null && cause.reason == Reason.TimedOut) Fail(Reason.Nobody) else cause
        if (redo(f)) {
            note(step!!, f)
            redone++
            return begin(Step.Clean)
        }
        fail = f
        failedAt = step
        return enter(Step.Close)
    }

    /** The group is down, or could not be taken down: the round is over. */
    private fun next(closing: Fail?): List<Act> {
        note(Step.Close, closing)
        val f = fail
        val at = failedAt
        fail = null
        failedAt = null
        ours = false
        // The one in the list waited for a round that never came: that is no attempt.
        val nobody = role == Role.ListReceiver && f != null && (at == Step.Clean || at == Step.Announce || at == Step.Wait)
        if (nobody && attempts.isNotEmpty() && (f.reason == Reason.Left || f.reason == Reason.TimedOut)) {
            notes.removeAll { it.attempt == attempt }
        } else {
            attempts += Attempt(attempt, f, if (met || role.driver) round else null, redone)
        }
        // The one that scans stays in its round until the two have met: the driver counts.
        val missed = role == Role.QrGuest && !met
        alone = if (missed) alone + 1 else 0
        met = false
        redone = 0
        val end = left || f?.reason?.final == true || nobody || alone >= 2 || attempts.size >= MOST || told && !missed && round >= total
        if (end) {
            finished = true
            step = null
            return listOf(Act.Finish)
        }
        if (!missed) round++
        return begin(Step.Clean)
    }

    private fun limitOf(s: Step): Long = 1000L * when (s) {
        Step.Clean -> 20
        Step.Create -> 30
        Step.Join -> 90
        Step.Announce -> 20
        // Longer than two searches of the sender: one that found nobody must not end it all.
        Step.Wait -> 300
        Step.Search -> 120
        Step.Invite -> 90
        Step.Address -> if (role == Role.QrHost) 12 else 30
        Step.Meet -> if (role == Role.QrHost) if (round == 1) 240 else 120 else 40
        Step.Data -> 900
        Step.Close -> 20
    }

    /** Steps that are asked for again while nothing happens: a search ends by itself after a while. */
    private fun repeatAfter(s: Step): Long? = when (s) {
        Step.Join, Step.Wait -> 30_000L
        // A question that the other one did not hear is not always asked again by the system.
        Step.Search -> 6_000L
        else -> null
    }

    companion object {
        /** A step that the system refuses for the moment is tried this often. */
        const val TRIES = 6
        const val PAUSE = 3_000L
        const val SOON = 300L
        const val REDOS = 3
        const val GRACE = 20_000L

        /** No phone goes on for ever, whatever the other one says. */
        const val MOST = 10
    }
}
