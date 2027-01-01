package id.sentrixgroup.srsendd.trial

import android.content.Context
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.shadows.ShadowLooper

@RunWith(RobolectricTestRunner::class)
class DirectWifiTest {
    /** Otherwise the one that was invited takes it for a group of another app, and does not begin again. */
    @Test
    fun aGroupThatCameByInvitationIsOursToo() {
        val app = RuntimeEnvironment.getApplication()
        app.packageManager.let { org.robolectric.Shadows.shadowOf(it).setSystemFeature("android.hardware.wifi.direct", true) }
        @Suppress("DEPRECATION")
        app.getSystemService(android.net.wifi.WifiManager::class.java).isWifiEnabled = true
        val prefs = app.getSharedPreferences("trial", Context.MODE_PRIVATE)
        val wifi = DirectWifi(app, null, "x", ByteArray(16)) {}
        var cleaned = false
        wifi.clean {
            assertNull(it?.words, it)
            cleaned = true
        }
        // One that the system does not answer is left behind after two seconds each.
        ShadowLooper.idleMainLooper(10, java.util.concurrent.TimeUnit.SECONDS)
        assertTrue("clean has ended", cleaned)
        assertFalse("before", prefs.getBoolean("ours", false))
        wifi.address {}
        assertTrue("after", prefs.getBoolean("ours", false))
    }
}
