package id.sentrixgroup.srsendd.trial

import android.Manifest
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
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

/** The whole trial: the start, a run and its result. One page at a time, rebuilt in code. */
class MainActivity : ComponentActivity() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var page: LinearLayout
    private lateinit var env: Env
    private var five = false

    private var scanner: Scanner? = null
    private var scanning = false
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
        five = savedInstanceState?.getBoolean("five") == true
        val live = Live.now
        when {
            live != null -> running(live)
            savedInstanceState?.getBoolean("scanning") == true && missing(Role.QrGuest).isEmpty() -> scan()
            else -> home()
        }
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
        page.removeAllViews()
    }

    // ---- The start -----------------------------------------------------------

    private fun home() {
        clear()
        scanning = false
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
        if (TestDoor.OPEN) button("Uji cari polos") { PlainProbe(applicationContext).start() }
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
        if (Live.now != null) return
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
            // Before Android 13 the system searches and makes a group only with Location on.
            Build.VERSION.SDK_INT < 33 && !env.locationOn -> AlertDialog.Builder(this)
                .setTitle("Lokasi mati")
                .setMessage("Di Android 12 ke bawah, sambungan langsung biasanya hanya jalan kalau Lokasi menyala.")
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
        scanning = true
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
        if (Live.now != null) return
        val live = Live(applicationContext, role, ticket, token, if (role.driver) rounds() else ticket?.rounds ?: 1)
        running(live)
        live.start()
    }

    /** The page of a run, also of one that began before this page was made. */
    private fun running(live: Live) {
        clear()
        scanning = false
        back.isEnabled = true
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val machine = live.machine
        val run = live.run
        val title = words("", 22f, bold = true)
        val hint = words("")
        val picture = ImageView(this).apply {
            contentDescription = "Kode QR untuk HP satunya"
            visibility = View.GONE
        }
        if (live.role == Role.QrHost) add(picture, dp(320))
        val names = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        add(names)
        val steps = words("", 15f)
        button("Batal") { run.leave() }
        var shown = emptyMap<String, String>()
        var drawn = false
        val show = show@{
            live.result?.let { return@show result(live, it) }
            if (live.checking) {
                title.text = "Selesai. Mengecek jaringan..."
                hint.text = ""
            }
            val step = machine.step ?: return@show
            val first = machine.attempts.isEmpty()
            title.text = if (machine.total > 1) "Percobaan ${machine.round} dari ${machine.total}: ${step.words}" else step.words
            hint.text = when (step) {
                Step.Wait -> "Terlihat sebagai \"${live.name}\". Biarkan layar ini terbuka. Kalau ada undangan dari sistem, terima."
                Step.Search -> if (live.list.isEmpty()) "Di HP satunya, tekan \"Terlihat di sekitar\"." else if (first) "Tekan nama HP satunya." else "Mencari lagi HP yang tadi."
                Step.Invite -> "Lihat HP satunya dan terima undangannya."
                Step.Meet -> if (live.role == Role.QrHost && first) "Di HP satunya, tekan \"Scan QR dari HP lain\"." else "Tunggu sebentar."
                Step.Data -> if (run.size > 0) "${run.done * 100 / run.size}% dari ${run.size / 1_000_000} MB. Untuk mencoba layar mati, tekan tombol daya sekarang." else "Tunggu sebentar."
                else -> "Tunggu sebentar."
            }
            val code = live.code
            if (code != null && !drawn) {
                drawn = true
                picture.setImageDrawable(BitmapDrawable(resources, Qr.bitmap(code.text())).apply { paint.isFilterBitmap = false })
            }
            picture.visibility = if (drawn && first && step == Step.Meet) View.VISIBLE else View.GONE
            val choose = if (step == Step.Search && first) live.list else emptyMap()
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
                            setOnClickListener { live.pick(id) }
                        },
                    )
                }
            }
            steps.text = machine.notes.takeLast(12).joinToString("\n") { n ->
                "${n.attempt}. ${n.step.words}: ${Report.seconds(n.millis)}${n.fail?.let { ", gagal: " + it.words } ?: ""}"
            }
        }
        live.onChange = show
        show()
    }

    // ---- The result ----------------------------------------------------------------

    private fun result(live: Live, text: String) {
        clear()
        live.onChange = null
        val machine = live.machine
        back.isEnabled = true
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val good = machine.attempts.count { it.fail == null }
        words("Berhasil $good dari ${maxOf(machine.total, machine.attempts.size)}", 26f, bold = true)
        button("Salin hasil") {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Hasil", text))
            Toast.makeText(this, "Hasil disalin", Toast.LENGTH_SHORT).show()
        }
        button("Kembali ke awal") { forget() }
        words(text, 15f).setTextIsSelectable(true)
    }

    /** The result was read. */
    private fun forget() {
        Live.now = null
        home()
    }

    private fun stopOrHome() {
        val live = Live.now
        if (live == null) home() else if (live.result == null) live.run.leave() else forget()
    }

    // ---- Leaving ---------------------------------------------------------------------

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean("five", five)
        outState.putBoolean("scanning", scanning)
    }

    override fun onStart() {
        super.onStart()
        Live.now?.away(false)
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) Live.now?.away(true)
    }

    override fun onDestroy() {
        scanner?.close()
        main.removeCallbacksAndMessages(null)
        Live.now?.let {
            it.onChange = null
            // Closed by the person. A page that Android makes anew finds the run again.
            if (isFinishing) it.run.leave()
        }
        super.onDestroy()
    }
}
