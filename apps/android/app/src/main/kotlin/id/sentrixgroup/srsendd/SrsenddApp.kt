package id.sentrixgroup.srsendd

import android.app.Application
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities

class SrsenddApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Native.init(this)
        Transfers.init(this)
        Prefs.init(this)
        Native.deviceName(Prefs.shownDeviceName())
        History.init(filesDir)
        Dist.updates?.start(this)
        // Tells the engine when the phone changes network, so a transfer finds
        // a new path without waiting for a timeout.
        val manager = getSystemService(ConnectivityManager::class.java)
        Link.online = manager.activeNetwork != null
        manager.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    Link.online = true
                    Native.networkChanged()
                }

                // The default network callback reports a loss only when no other network took over.
                override fun onLost(network: Network) {
                    Link.online = false
                    Native.networkChanged()
                }

                override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) =
                    Native.networkChanged()

                override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) =
                    Native.networkChanged()
            },
        )
    }
}
