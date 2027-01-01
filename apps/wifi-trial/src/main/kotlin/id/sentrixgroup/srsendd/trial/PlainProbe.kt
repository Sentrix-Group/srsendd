package id.sentrixgroup.srsendd.trial

import android.annotation.SuppressLint
import android.content.Context
import android.net.wifi.p2p.WifiP2pManager
import android.os.Handler
import android.os.Looper

/**
 * Only for the two emulators: the plainest search that Android has, without services,
 * names or anything of ours. If this sees nobody, the list cannot either.
 */
@SuppressLint("MissingPermission")
class PlainProbe(private val context: Context) {
    private val handler = Handler(Looper.getMainLooper())
    private val manager = context.getSystemService(WifiP2pManager::class.java)
    private val channel = manager.initialize(context, Looper.getMainLooper(), null)
    private var most = 0
    private var taken = 0
    private var refused = 0
    private var searching = 0

    fun start() = tick(0)

    private fun tick(second: Int) {
        if (second % 30 == 0) {
            manager.discoverPeers(
                channel,
                object : WifiP2pManager.ActionListener {
                    override fun onSuccess() {
                        taken++
                    }

                    override fun onFailure(reason: Int) {
                        refused++
                    }
                },
            )
        }
        manager.requestPeers(channel) { most = maxOf(most, it.deviceList.size) }
        manager.requestDiscoveryState(channel) { if (it == WifiP2pManager.WIFI_P2P_DISCOVERY_STARTED) searching++ }
        if (second < SECONDS) {
            handler.postDelayed({ tick(second + 1) }, 1000)
        } else {
            manager.stopPeerDiscovery(channel, null)
            channel.close()
            TestDoor.write(context, "probe.txt", "devices=$most accepted=$taken refused=$refused searching=$searching/$SECONDS")
        }
    }

    private companion object {
        const val SECONDS = 90
    }
}
