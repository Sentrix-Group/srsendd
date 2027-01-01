package id.sentrixgroup.srsendd.trial

import android.Manifest
import android.app.AlertDialog
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.BitmapDrawable
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.Button
import android.widget.CheckBox
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import java.util.concurrent.Executors

/** The whole trial: the start, a run and its result. One page at a time, rebuilt in code. */
class MainActivity : ComponentActivity() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var page: LinearLayout
    private lateinit var env: Env
    private var five = false

    private var run: Run? = null
    private var scanner: Scanner? = null
    private var update: () -> Unit = {}
    private var wanted: Role? = null

    private val ask = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { answered() }

    private val back = object : OnBackPressedCallback(false) {
        override fun handleOnBackPressed() = stopOrHome()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        env = Env(applicationContext)
        page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val edge = dp(20)
            setPadding(edge, edge, edge, edge)
        }
        val scroll = ScrollView(this).apply {
            setBackgroundColor(Color.WHITE)
            addView(page)
            setOnApplyWindowInsetsListener { v, insets ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                } else {
                    @Suppress("DEPRECATION")
                    v.setPadding(insets.systemWindowInsetLeft, insets.systemWindowInsetTop, insets.systemWindowInsetRight, insets.systemWindowInsetBottom)
                }
                insets
            }
        }
        setContentView(scroll)
        onBackPressedDispatcher.addCallback(this, back)
        home()
    }

    // ---- The pieces of a page ----------------------------------------------

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private fun add(view: View, height: Int = WRAP_CONTENT, gap: Int = 12) {
        page.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, height).apply { topMargin = dp(gap) })
    }

    private fun words(text: String, size: Float = 17f, bold: Boolean = false) = TextView(this).apply {
        this.text = text
        textSize = size
        setTextColor(Color.BLACK)
        if (bold) typeface = Typeface.DEFAULT_BOLD
        add(this)
    }

    private fun button(text: String, onClick: () -> Unit) = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 19f
        minHeight = dp(68)
        setOnClickListener { onClick() }
        add(this)
    }

    private fun clear() {
        scanner?.close()
        scanner = null
        update = {}
        page.removeAllViews()
    }

    // ---- The start -----------------------------------------------------------

    private fun home() {
        clear()
        back.isEnabled = false
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        words("srsendd trial", 26f, bold = true)
        words("Untuk mencoba apakah dua HP bisa tersambung langsung tanpa Wi-Fi yang sama. Yang dikirim data acak, tidak ada file Anda yang dibaca atau disimpan.")
        words("Dengan QR", 20f, bold = true)
        button("Kirim lewat QR") { want(Role.QrHost) }
        button("Scan QR dari HP lain") { want(Role.QrGuest) }
        words("Dengan daftar", 20f, bold = true)
        button("Cari di sekitar") { want(Role.ListSender) }
        button("Terlihat di sekitar") { want(Role.ListReceiver) }
        add(
            CheckBox(this).apply {
                text = "Ulangi 5 kali"
                textSize = 18f
                setTextColor(Color.BLACK)
                minHeight = dp(56)
                isChecked = five
                setOnCheckedChangeListener { _, on -> five = on }
            },
        )
        words("Centang di HP yang menekan \"Kirim lewat QR\" atau \"Cari di sekitar\". HP satunya mengikuti.", 15f)
    }

    // ---- Permissions and what has to be on -----------------------------------

    private fun needed(role: Role): List<String> = buildList {
        if (Build.VERSION.SDK_INT >= 33) {
            add(Manifest.permission.NEARBY_WIFI_DEVICES)
        } else {
            add(Manifest.permission.ACCESS_FINE_LOCATION)
            add(Manifest.permission.ACCESS_COARSE_LOCATION)
        }
        if (role == Role.QrGuest && !TestDoor.OPEN) add(Manifest.permission.CAMERA)
    }

    private fun has(permission: String) = checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    /** Without the coarse one: the fine one is what counts, and brings it along. */
    private fun missing(role: Role) = needed(role).filter { !has(it) && it != Manifest.permission.ACCESS_COARSE_LOCATION }

    private fun want(role: Role) {
        if (run != null) return
        wanted = role
        if (missing(role).isEmpty()) check(role) else ask.launch(needed(role).filter { !has(it) }.toTypedArray())
    }

    private fun answered() {
        val role = wanted ?: return
        val no = missing(role)
        if (no.isEmpty()) return check(role)
        val text = buildString {
            if (Manifest.permission.CAMERA in no) append("Tanpa izin kamera, QR tidak bisa di-scan. ")
            if (Manifest.permission.NEARBY_WIFI_DEVICES in no) append("Tanpa izin perangkat di sekitar, HP tidak bisa tersambung langsung. ")
            if (Manifest.permission.ACCESS_FINE_LOCATION in no) {
                append("Android 12 ke bawah menyebut ini izin lokasi. Aplikasi ini hanya memakainya untuk menyambungkan HP dan tidak membaca lokasi. Pilih yang akurat atau presisi. ")
            }
        }.trim()
        tell("Izin ditolak", text, "Buka pengaturan aplikasi") {
            open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
    }

    private fun check(role: Role) {
        when {
            !packageManager.hasSystemFeature(PackageManager.FEATURE_WIFI_DIRECT) ->
                tell("Tidak bisa di HP ini", "HP ini tidak punya Wi-Fi Direct.", null) {}
            !getSystemService(WifiManager::class.java).isWifiEnabled ->
                tell("Wi-Fi mati", "Nyalakan Wi-Fi dulu, lalu coba lagi. Tidak perlu tersambung ke jaringan mana pun.", "Buka pengaturan Wi-Fi") { open(Intent(Settings.Panel.ACTION_WIFI)) }
            // Before Android 13 the system searches only with Location on.
            role.list && Build.VERSION.SDK_INT < 33 && !env.locationOn -> AlertDialog.Builder(this)
                .setTitle("Lokasi mati")
                .setMessage("Di Android 12 ke bawah, pencarian perangkat biasanya hanya jalan kalau Lokasi menyala.")
                .setPositiveButton("Buka pengaturan Lokasi") { _, _ -> open(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)) }
                .setNeutralButton("Tetap coba") { _, _ -> begin(role) }
                .setNegativeButton("Batal", null)
                .show()
            else -> begin(role)
        }
    }

    private fun tell(title: String, text: String, yes: String?, onYes: () -> Unit) {
        AlertDialog.Builder(this).setTitle(title).setMessage(text).setNegativeButton("Tutup", null)
            .apply { if (yes != null) setPositiveButton(yes) { _, _ -> onYes() } }
            .show()
    }

    private fun open(intent: Intent) {
        runCatching { startActivity(intent) }.onFailure { runCatching { startActivity(Intent(Settings.ACTION_SETTINGS)) } }
    }

    // ---- A run -----------------------------------------------------------------

    private fun begin(role: Role) {
        when (role) {
            Role.QrHost -> Ticket.new(rounds()).let { start(role, it, it.token) }
            Role.QrGuest -> scan()
            Role.ListReceiver -> start(role, null, newToken())
            Role.ListSender -> start(role, null, ByteArray(0))
        }
    }

    private fun rounds() = if (five) 5 else 1

    private fun scan() {
        clear()
        back.isEnabled = true
        words("Arahkan kamera ke QR di HP satunya", 22f, bold = true)
        val found = { t: Ticket ->
            scanner?.close()
            start(Role.QrGuest, t, t.token)
        }
        if (TestDoor.OPEN) {
            val look = object : Runnable {
                override fun run() {
                    val t = TestDoor.ticket(this@MainActivity)?.let(Ticket::parse)
                    if (t != null) found(t) else main.postDelayed(this, 500)
                }
            }
            main.post(look)
        } else {
            scanner = Scanner(this, found) { words("Kamera tidak bisa dibuka.") }.also { add(it.view, dp(380)) }
        }
        button("Batal") { home() }
    }

    private fun start(role: Role, ticket: Ticket?, token: ByteArray) {
        if (run != null) return
        clear()
        back.isEnabled = true
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val app = applicationContext
        val phone = env.phone()
        val bytes = TestDoor.bytes(app)
        val label = "${Build.MODEL} ${(10..99).random()}"
        val seen = HashMap<Int, Seen>()
        val worker = Executors.newSingleThreadExecutor { Thread(it, "look").apply { isDaemon = true } }
        var before: Look? = null
        worker.execute {
            val look = env.look(first = true)
            main.post { before = look }
        }
        var list = emptyMap<String, String>()
        var show = {}
        val direct = DirectWifi(app, ticket, shownName(label), token) {
            list = it
            show()
        }
        // The sender in the list learns the token from the device that is tapped.
        var talk = Wire(token, bytes, { main.post(it) })
        val pipe = object : Talk {
            override fun meet(net: Net, hello: Hello?, done: (Hello?, Fail?) -> Unit) = talk.meet(net, hello, done)

            override fun data(progress: (Long, Long) -> Unit, done: (Moved?, Fail?) -> Unit) = talk.data(progress, done)

            override fun close() = talk.close()
        }
        val machine = Machine(role, if (role.driver) rounds() else ticket?.rounds ?: 1, SystemClock::elapsedRealtime)

        val screen = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (machine.step == Step.Data) seen.getOrPut(machine.attempt, ::Seen).screenOff = true
            }
        }
        app.registerReceiver(screen, IntentFilter(Intent.ACTION_SCREEN_OFF))

        var lastStep: Step? = null
        val changed = {
            val step = machine.step
            if (step != lastStep) {
                lastStep = step
                TestDoor.write(app, "step.txt", "${machine.attempt} $step")
                if (step == Step.Data) {
                    val now = seen.getOrPut(machine.attempt, ::Seen)
                    if (!getSystemService(PowerManager::class.java).isInteractive) now.screenOff = true
                    now.vpn = env.vpnOn
                    direct.band { now.band = it }
                    worker.execute {
                        val look = env.look(first = false)
                        main.post { now.during = look }
                    }
                }
            }
            show()
        }
        val finished = {
            runCatching { app.unregisterReceiver(screen) }
            show = {}
            clear()
            words("Selesai. Mengecek jaringan...", 20f, bold = true)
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
                    val text = Report.text(phone, role, machine.total, machine, run?.moved.orEmpty(), seen, before, look, back)
                    run = null
                    KeepService.leave = null
                    KeepService.stop(app)
                    TestDoor.write(app, "result.txt", text)
                    if (!isDestroyed) result(machine, text)
                }
                worker.shutdown()
            }
        }
        val r = Run(machine, direct, pipe, { millis, block ->
            val job = Runnable { block() }
            main.postDelayed(job, millis)
            val stop = { main.removeCallbacks(job) }
            stop
        }, changed, finished)
        run = r
        KeepService.leave = r::leave
        KeepService.start(app)

        // ---- What is on the page while it runs
        val title = words("", 22f, bold = true)
        val hint = words("")
        val picture = ImageView(this).apply {
            contentDescription = "Kode QR untuk HP satunya"
            visibility = View.GONE
        }
        if (role == Role.QrHost) {
            val code = BitmapDrawable(resources, Qr.bitmap(ticket!!.text())).apply { paint.isFilterBitmap = false }
            picture.setImageDrawable(code)
            add(picture, dp(320))
            TestDoor.write(app, "ticket.txt", ticket.text())
        }
        val names = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        add(names)
        val steps = words("", 15f)
        button("Batal") { r.leave() }
        var shown = emptyMap<String, String>()
        show = show@{
            val step = machine.step ?: return@show
            title.text = if (machine.total > 1) "Percobaan ${machine.round} dari ${machine.total}: ${step.words}" else step.words
            hint.text = when (step) {
                Step.Wait -> "Terlihat sebagai \"${shownName(label)}\". Biarkan layar ini terbuka. Kalau ada undangan dari sistem, terima."
                Step.Search -> if (list.isEmpty()) "Di HP satunya, tekan \"Terlihat di sekitar\"." else if (machine.attempt == 1) "Tekan nama HP satunya." else "Mencari lagi HP yang tadi."
                Step.Invite -> "Lihat HP satunya dan terima undangannya."
                Step.Meet -> if (role == Role.QrHost && machine.attempt == 1) "Di HP satunya, tekan \"Scan QR dari HP lain\"." else "Tunggu sebentar."
                Step.Data -> if (r.size > 0) "${r.done * 100 / r.size}% dari ${r.size / 1_000_000} MB. Untuk mencoba layar mati, tekan tombol daya sekarang." else "Tunggu sebentar."
                else -> "Tunggu sebentar."
            }
            picture.visibility = if (role == Role.QrHost && machine.attempt == 1 && step == Step.Meet) View.VISIBLE else View.GONE
            val choose = if (step == Step.Search && machine.attempt == 1) list else emptyMap()
            if (choose != shown) {
                shown = choose
                names.removeAllViews()
                for ((id, name) in choose) {
                    names.addView(
                        Button(this).apply {
                            text = name
                            isAllCaps = false
                            textSize = 19f
                            minHeight = dp(68)
                            setOnClickListener {
                                val other = direct.tokenOf(id) ?: return@setOnClickListener
                                talk = Wire(other, bytes, { main.post(it) })
                                r.pick(id)
                            }
                        },
                    )
                }
            }
            steps.text = machine.notes.takeLast(12).joinToString("\n") { n ->
                "${n.attempt}. ${n.step.words}: ${Report.seconds(n.millis)}${n.fail?.let { ", gagal: " + it.words } ?: ""}"
            }
        }
        r.start()
    }

    // ---- The result ----------------------------------------------------------------

    private fun result(machine: Machine, text: String) {
        clear()
        back.isEnabled = true
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val good = machine.attempts.count { it.fail == null }
        words("Berhasil $good dari ${maxOf(machine.total, machine.attempts.size)}", 26f, bold = true)
        button("Salin hasil") {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Hasil", text))
            Toast.makeText(this, "Hasil disalin", Toast.LENGTH_SHORT).show()
        }
        button("Kembali ke awal") { home() }
        words(text, 15f).setTextIsSelectable(true)
    }

    private fun stopOrHome() {
        val r = run
        if (r != null) r.leave() else home()
    }

    // ---- Leaving ---------------------------------------------------------------------

    private val gone = Runnable { run?.leave() }

    override fun onStart() {
        super.onStart()
        main.removeCallbacks(gone)
    }

    /** Another app is in front: the run ends after a moment. With the screen off it goes on, which is what is measured. */
    override fun onStop() {
        super.onStop()
        if (run != null && getSystemService(PowerManager::class.java).isInteractive) main.postDelayed(gone, 15_000)
    }

    override fun onDestroy() {
        main.removeCallbacks(gone)
        scanner?.close()
        run?.leave()
        super.onDestroy()
    }
}
