package id.sentrixgroup.srsendd

import android.app.Application
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.NetworkInterface

class SrsenddApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Native.init(this)
        Transfers.init(this)
        Prefs.init(this)
        Native.deviceName(Prefs.shownDeviceName())
        History.init(filesDir)
        Trusted.init(noBackupFilesDir)
        Alerts.init(this)
        Dist.updates?.start(this)
        // Tells the engine when the phone changes network, so a transfer finds
        // a new path without waiting for a timeout.
        val manager = getSystemService(ConnectivityManager::class.java)
        Link.online = manager.activeNetwork != null
        val now = manager.getNetworkCapabilities(manager.activeNetwork)
        Link.cellular = now?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true
        Link.vpn = now?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
        Transfers.networks = { networks(manager) }
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        Transfers.later = { millis, run -> main.postDelayed(run, millis) }
        networks(manager)
        manager.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    Link.online = true
                    networks(manager)
                    Native.networkChanged()
                }

                // The default network callback reports a loss only when no other network took over.
                override fun onLost(network: Network) {
                    Link.online = false
                    kind(cellular = false, vpn = false)
                    networks(manager)
                    Native.networkChanged()
                }

                override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
                    networks(manager)
                    Native.networkChanged()
                }

                override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                    kind(
                        cellular = capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),
                        vpn = capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN),
                    )
                    networks(manager)
                    Native.networkChanged()
                }
            },
        )
    }

    /**
     * Tells the engine which networks are this phone's own, see [Link.own]. Only Android knows which
     * interface is Wi-Fi, mobile data or a VPN. Also called every few seconds while a transfer is kept
     * to those networks: a hotspot that is switched on is no news from Android.
     */
    private fun networks(manager: ConnectivityManager) {
        val list = runCatching {
            @Suppress("DEPRECATION")
            val known = manager.allNetworks.mapNotNull { network ->
                val caps = manager.getNetworkCapabilities(network) ?: return@mapNotNull null
                val link = manager.getLinkProperties(network) ?: return@mapNotNull null
                Link.Known(
                    face = link.interfaceName,
                    wifi = caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                        caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET),
                    vpn = caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN),
                    cellular = caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),
                    addresses = link.linkAddresses.mapNotNull { a -> a.address.hostAddress?.let { "${it.substringBefore('%')}/${a.prefixLength}" } },
                )
            }
            val faces = NetworkInterface.getNetworkInterfaces().asSequence()
                .filter { it.isUp && !it.isLoopback }
                .map { face ->
                    Link.Face(
                        face.name,
                        face.interfaceAddresses
                            .filter { it.address is Inet4Address }
                            .mapNotNull { a -> a.address.hostAddress?.let { "$it/${a.networkPrefixLength}" } },
                    )
                }
                .toList()
            Link.own(known, faces)
        }.getOrDefault(emptyList())
        Native.networks(list.joinToString(","))
    }

    /**
     * What the default network is now. On mobile data a running transfer may
     * have to stop and ask; through a VPN it shows another hint.
     */
    private fun kind(cellular: Boolean, vpn: Boolean) = Transfers.onMain {
        Link.vpn = vpn
        Link.cellular = cellular
        Transfers.mobileDataCheck()
    }
}
