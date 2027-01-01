package id.sentrixgroup.srsendd.trial

import android.Manifest
import android.app.AlertDialog
import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.location.LocationManager
import android.net.wifi.WifiManager
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowAlertDialog
import org.robolectric.shadows.ShadowLooper

/** The real page with the Wi-Fi Direct of Robolectric, which makes no connection: what people see, and that it always ends. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = "w360dp-h780dp-xhdpi")
class PageTest {
    private val app = RuntimeEnvironment.getApplication()
    private val control = Robolectric.buildActivity(MainActivity::class.java)

    /** It lives as long as the process, and these tests share one. */
    @Before
    fun noRunFromBefore() {
        Live.now = null
        KeepService.leave = null
    }

    private fun open(permitted: Boolean = true, direct: Boolean = true): MainActivity {
        shadowOf(app.packageManager).setSystemFeature(PackageManager.FEATURE_WIFI_DIRECT, direct)
        @Suppress("DEPRECATION")
        app.getSystemService(WifiManager::class.java).isWifiEnabled = true
        if (permitted) {
            shadowOf(app).grantPermissions(Manifest.permission.NEARBY_WIFI_DEVICES, Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)
        }
        return control.setup().get()
    }

    private fun all(v: View): List<View> = listOf(v) + if (v is ViewGroup) (0 until v.childCount).flatMap { all(v.getChildAt(it)) } else emptyList()

    private fun MainActivity.texts() = all(window.decorView).filterIsInstance<TextView>().filter { it.isShown }.map { it.text.toString() }

    private fun MainActivity.tap(text: String) {
        all(window.decorView).filterIsInstance<TextView>().first { it.text.toString() == text && it.isClickable }.performClick()
        ShadowLooper.idleMainLooper()
    }

    private fun pass(seconds: Long) = repeat(seconds.toInt()) {
        ShadowLooper.idleMainLooper(1, java.util.concurrent.TimeUnit.SECONDS)
        // The look at the network has a thread of its own.
        Thread.sleep(5)
    }

    private fun MainActivity.untilResult(seconds: Long = 400) {
        for (i in 0 until seconds) {
            if ("Salin hasil" in texts()) return
            pass(1)
        }
        throw AssertionError("no result: ${texts()}")
    }

    private fun MainActivity.shot(name: String) {
        val v = window.decorView
        val picture = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
        v.draw(Canvas(picture))
        File("build/screens").apply { mkdirs() }.resolve("$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun dialog() = shadowOf(ShadowAlertDialog.getLatestAlertDialog() as AlertDialog)

    @Test
    fun theScannerReadsTheCodeThatIsDrawn() {
        val ticket = Ticket.new(5)
        val large = Qr.bitmap(ticket.text()).let { Bitmap.createScaledBitmap(it, it.width * 6, it.height * 6, false) }
        val pixels = IntArray(large.width * large.height).also { large.getPixels(it, 0, large.width, 0, 0, large.width, large.height) }
        val read = Qr.decode(ByteArray(pixels.size) { pixels[it].toByte() }, large.width, large.height)
        assertEquals(ticket.pass, Ticket.parse(read!!)!!.pass)
    }

    @Test
    fun nothingIsAskedBeforeATap() {
        val a = open(permitted = false)
        assertNull(shadowOf(a).lastRequestedPermission)
        a.shot("start")
        a.tap("Cari di sekitar")
        assertNotNull(shadowOf(a).lastRequestedPermission)
    }

    @Test
    fun aRefusalIsSaidInWords() {
        val a = open(permitted = false)
        a.tap("Kirim lewat QR")
        val asked = shadowOf(a).lastRequestedPermission
        a.onRequestPermissionsResult(asked.requestCode, asked.requestedPermissions, IntArray(asked.requestedPermissions.size) { PackageManager.PERMISSION_DENIED })
        ShadowLooper.idleMainLooper()
        assertEquals("Izin ditolak", dialog().title.toString())
        assertTrue("Kirim lewat QR" in a.texts())
    }

    @Test
    fun noWifiAndNoWifiDirectAreSaidInWords() {
        val a = open(direct = false)
        a.tap("Kirim lewat QR")
        assertEquals("Tidak bisa di HP ini", dialog().title.toString())
        shadowOf(app.packageManager).setSystemFeature(PackageManager.FEATURE_WIFI_DIRECT, true)
        @Suppress("DEPRECATION")
        app.getSystemService(WifiManager::class.java).isWifiEnabled = false
        a.tap("Kirim lewat QR")
        assertEquals("Wi-Fi mati", dialog().title.toString())
    }

    @Test
    @Config(sdk = [29])
    fun locationOffIsSaidOnAndroid10AndCanBeTried() {
        val a = open()
        shadowOf(app.getSystemService(LocationManager::class.java)).setLocationEnabled(false)
        shadowOf(app).grantPermissions(Manifest.permission.CAMERA)
        for (way in listOf("Kirim lewat QR", "Scan QR dari HP lain", "Terlihat di sekitar", "Cari di sekitar")) {
            a.tap(way)
            assertEquals(way, "Lokasi mati", dialog().title.toString())
            assertNull("nothing has begun", Live.now)
            (ShadowAlertDialog.getLatestAlertDialog() as AlertDialog).getButton(AlertDialog.BUTTON_POSITIVE).performClick()
            ShadowLooper.idleMainLooper()
            assertEquals(android.provider.Settings.ACTION_LOCATION_SOURCE_SETTINGS, shadowOf(a).nextStartedActivity.action)
        }
        a.tap("Cari di sekitar")
        (ShadowAlertDialog.getLatestAlertDialog() as AlertDialog).getButton(AlertDialog.BUTTON_NEUTRAL).performClick()
        ShadowLooper.idleMainLooper()
        assertTrue("Batal" in a.texts())
        a.tap("Batal")
        a.untilResult()
        assertTrue(a.texts().any { "Lokasi: mati" in it })
    }

    @Test
    fun everyWayEndsWithAResultThatCanBeCopied() {
        val a = open()
        for (way in listOf("Kirim lewat QR", "Cari di sekitar", "Terlihat di sekitar")) {
            a.tap(way)
            pass(3)
            a.shot(way.replace(' ', '-').lowercase())
            assertFalse(way, "Salin hasil" in a.texts() && "Batal" in a.texts())
            if ("Batal" in a.texts()) a.tap("Batal")
            a.untilResult()
            a.shot("hasil-" + way.replace(' ', '-').lowercase())
            a.tap("Salin hasil")
            val copied = app.getSystemService(ClipboardManager::class.java).primaryClip!!.getItemAt(0).text.toString()
            assertTrue(copied, "Percobaan 1: GAGAL" in copied)
            assertFalse(copied, "DIRECT-" in copied)
            assertNull(KeepService.leave)
            a.tap("Kembali ke awal")
            assertTrue(way in a.texts())
        }
    }

    @Test
    fun withoutAnybodyItEndsByItself() {
        val a = open()
        a.tap("Terlihat di sekitar")
        a.untilResult(600)
    }

    /** All within the 30 seconds that it waits for the address of its group, which never comes here. */
    @Test
    fun anotherAppInFrontEndsTheRunAfterAMoment() {
        val a = open()
        a.tap("Kirim lewat QR")
        control.pause().stop()
        pass(5)
        assertNotNull("a look at the settings is not leaving", KeepService.leave)
        pass(11)
        control.start().resume()
        a.untilResult()
        assertTrue(a.texts().toString(), a.texts().any { "GAGAL, dibatalkan" in it })
    }

    /** Android makes the page anew when the theme, the font or the screen changes. That is not leaving. */
    @Test
    fun aPageThatIsMadeAnewFindsTheRunAgain() {
        open().tap("Kirim lewat QR")
        pass(2)
        val live = Live.now!!
        control.recreate()
        ShadowLooper.idleMainLooper()
        val a = control.get()
        assertTrue(Live.now === live)
        assertTrue(a.texts().toString(), "Batal" in a.texts())
        assertTrue("nothing ended", live.machine.attempts.isEmpty())
        a.tap("Batal")
        a.untilResult()
        control.recreate()
        ShadowLooper.idleMainLooper()
        assertTrue("the result stays too", "Salin hasil" in control.get().texts())
    }

    @Test
    fun withTheScreenOffItGoesOn() {
        val a = open()
        a.tap("Kirim lewat QR")
        shadowOf(app.getSystemService(android.os.PowerManager::class.java)).turnScreenOn(false)
        control.pause().stop()
        pass(17)
        assertNotNull(KeepService.leave)
        control.start().resume()
        a.untilResult()
        assertTrue(a.texts().toString(), a.texts().any { "GAGAL, waktu habis" in it })
    }
}
