package id.sentrixgroup.srsendd.trial

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import java.util.concurrent.Executors

/**
 * The run that goes on, and its result. It belongs to the process and not to the
 * page: Android makes a page anew when the theme, the font or the screen changes,
 * and that must not end a transfer.
 */
class Live(private val app: Context, val role: Role, private val ticket: Ticket?, token: ByteArray, rounds: Int) {
    val name = shownName("${Build.MODEL} ${(10..99).random()}")
    val machine = Machine(role, rounds, SystemClock::elapsedRealtime)

    /** C: the devices found, by token. */
    var list = emptyMap<String, String>()
        private set

    /** B: what the code holds, once the group is there and its channel is known. */
    var code: Ticket? = null
        private set
    var checking = false
        private set
    var result: String? = null
        private set

    /** The page that shows it now, if any. */
    var onChange: (() -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())
    private val env = Env(app)
    private val phone = env.phone()
    private val power = app.getSystemService(PowerManager::class.java)
    private val seen = HashMap<Int, Seen>()
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "look").apply { isDaemon = true } }
    private var before: Look? = null
    private var lastStep: Pair<Int, Step?>? = null

    private val direct = DirectWifi(app, ticket, name, token) {
        list = it
        onChange?.invoke()
    }

    /** The sender in the list learns the token from the device that is tapped. */
    private var wire = wire(token)
    private val talk = object : Talk {
        override fun meet(net: Net, hello: Hello?, done: (Hello?, Fail?) -> Unit) = wire.meet(net, hello, done)

        override fun data(progress: (Long, Long) -> Unit, done: (Moved?, Fail?) -> Unit) = wire.data(progress, done)

        override fun close() = wire.close()
    }

    private val clock: Clock = { millis, block ->
        val job = Runnable { block() }
        main.postDelayed(job, millis)
        val stop = { main.removeCallbacks(job) }
        stop
    }
    val run = Run(machine, direct, talk, clock, ::changed, ::ended)

    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (machine.step == Step.Data) seen.getOrPut(machine.attempt, ::Seen).screenOff = true
        }
    }

    private fun wire(token: ByteArray) = Wire(token, TestDoor.bytes(app), { main.post(it) })

    fun start() {
        now = this
        worker.execute {
            val look = env.look(first = true)
            main.post { before = look }
        }
        app.registerReceiver(screen, IntentFilter(Intent.ACTION_SCREEN_OFF))
        KeepService.leave = run::leave
        KeepService.start(app)
        run.start()
    }

    fun pick(id: String) {
        wire = wire(unhex(id) ?: return)
        run.pick(id)
    }

    private fun changed() {
        val step = machine.step
        if (role.list && step != null) seen.getOrPut(machine.attempt, ::Seen).air = direct.air
        if (lastStep != machine.gen to step) {
            lastStep = machine.gen to step
            if (role == Role.QrHost && step == Step.Meet && code == null) {
                code = ticket!!.at(run.net?.freq ?: 0).also { TestDoor.write(app, "ticket.txt", it.text()) }
            }
            TestDoor.write(app, "step.txt", "${machine.attempt} $step")
            TestDoor.step(app, "${machine.attempt} $step")
            if (step == Step.Data) data(seen.getOrPut(machine.attempt, ::Seen))
        }
        onChange?.invoke()
    }

    private fun data(now: Seen) {
        if (!power.isInteractive) now.screenOff = true
        now.vpn = env.vpnOn
        direct.band { now.band = it }
        now.otherAddress = direct.otherAddress
        direct.named { now.unnamed = !it }
        worker.execute {
            val look = env.look(first = false)
            main.post { now.during = look }
        }
    }

    private fun ended() {
        runCatching { app.unregisterReceiver(screen) }
        main.removeCallbacks(gone)
        checking = true
        onChange?.invoke()
        worker.execute {
            val hadWifi = before?.wifi == true
            val from = SystemClock.elapsedRealtime()
            while (hadWifi && !env.hasWifi && SystemClock.elapsedRealtime() - from < 30_000) Thread.sleep(1000)
            val waited = SystemClock.elapsedRealtime() - from
            val look = env.look(first = false)
            val back = when {
                !hadWifi -> null
                !look.wifi -> "Wi-Fi biasa belum kembali setelah 30 detik"
                waited < 1000 -> "Wi-Fi biasa ada begitu grup bubar"
                else -> "Wi-Fi biasa kembali setelah ${Report.seconds(waited)}"
            }
            main.post {
                val text = Report.text(phone, role, machine.total, machine, run.moved, seen, before, look, back)
                KeepService.leave = null
                KeepService.stop(app)
                TestDoor.write(app, "result.txt", text)
                checking = false
                result = text
                onChange?.invoke()
            }
            worker.shutdown()
        }
    }

    private val gone = Runnable { run.leave() }

    /** Another app is in front: the run ends after a moment. With the screen off it goes on, which is what is measured. */
    fun away(yes: Boolean) {
        main.removeCallbacks(gone)
        if (yes && result == null && power.isInteractive) main.postDelayed(gone, 15_000)
    }

    companion object {
        /** From the tap until the result was read. */
        var now: Live? = null
    }
}
