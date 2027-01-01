package id.sentrixgroup.srsendd

import android.content.Context
import android.content.pm.PackageManager
import android.net.wifi.WifiManager
import android.net.wifi.p2p.WifiP2pGroup
import android.net.wifi.p2p.WifiP2pManager
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowLooper

/** What is cleared away before a group is made: a group of ours that a crash left, and no other. */
@RunWith(RobolectricTestRunner::class)
class DirectWifiTest {
    private val app = RuntimeEnvironment.getApplication()
    private val manager = app.getSystemService(WifiP2pManager::class.java)

    /** The fake system keeps a group for each channel, the real one has one for all. */
    private val channel = manager.initialize(app, app.mainLooper, null)

    private fun clean(direct: Boolean = true, on: Boolean = true, meanwhile: (() -> Int) -> Unit = {}): DirectReason? {
        shadowOf(app.packageManager).setSystemFeature(PackageManager.FEATURE_WIFI_DIRECT, direct)
        @Suppress("DEPRECATION")
        app.getSystemService(WifiManager::class.java).isWifiEnabled = on
        var answer: DirectReason? = null
        var answers = 0
        DirectWifi(app, DirectGroup.new()).also { it.channel = channel }.clean {
            answer = it
            answers++
        }
        meanwhile { answers }
        ShadowLooper.idleMainLooper(20, TimeUnit.SECONDS)
        assertEquals("one answer", 1, answers)
        return answer
    }

    private fun group(): WifiP2pGroup? {
        var found: WifiP2pGroup? = null
        manager.requestGroupInfo(channel) { found = it }
        ShadowLooper.idleMainLooper()
        return found
    }

    private fun there(ours: Boolean) {
        app.getSharedPreferences("direct", Context.MODE_PRIVATE).edit().putBoolean("ours", ours).commit()
        shadowOf(manager).setGroupInfo(channel, WifiP2pGroup())
        assertNotNull("the fake shows it", group())
    }

    @Test
    fun aGroupOfAnotherAppStays() {
        there(ours = false)
        assertEquals(DirectReason.InUse, clean())
        assertNotNull(group())
    }

    @Test
    fun aGroupThatACrashLeftIsWaitedForUntilItIsGone() {
        there(ours = true)
        // The fake takes no group down by itself.
        assertNull(
            clean { answers ->
                ShadowLooper.idleMainLooper(4, TimeUnit.SECONDS)
                assertEquals("still there", 0, answers())
                shadowOf(manager).setGroupInfo(channel, null)
            },
        )
        assertFalse("nothing of ours is left", app.getSharedPreferences("direct", Context.MODE_PRIVATE).getBoolean("ours", true))
    }

    @Test
    fun aGroupThatDoesNotGoIsSaid() {
        there(ours = true)
        assertEquals(DirectReason.Remains, clean())
    }

    @Test
    fun withoutWifiOrWifiDirectItSaysSo() {
        assertEquals(DirectReason.NoDirect, clean(direct = false))
        assertEquals(DirectReason.WifiOff, clean(on = false))
    }
}
