package id.sentrixgroup.srsendd.trial

import android.content.Context
import android.location.LocationManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import java.net.InetSocketAddress
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** What the phone has besides the group. The look at the internet opens a connection and sends nothing. */
class Env(context: Context) {
    private val networks = context.getSystemService(ConnectivityManager::class.java)
    private val location = context.getSystemService(LocationManager::class.java)
    private var before: Network? = null

    val locationOn get() = location?.isLocationEnabled == true
    val vpnOn get() = all().any { it.second.hasTransport(NetworkCapabilities.TRANSPORT_VPN) }

    fun phone() = Phone(Build.MANUFACTURER, Build.MODEL, Build.VERSION.RELEASE, Build.VERSION.SDK_INT, locationOn, vpnOn)

    @Suppress("DEPRECATION")
    private fun all() = networks.allNetworks.mapNotNull { n -> networks.getNetworkCapabilities(n)?.let { n to it } }

    /** The normal Wi-Fi: the group has no internet of its own. */
    private fun wifi() = all().firstOrNull { (_, c) ->
        c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) && c.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) && !c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
    }?.first

    val hasWifi get() = wifi() != null

    /** Takes up to 6 seconds: not on the main thread. [first]: this is the Wi-Fi the later ones are compared with. */
    fun look(first: Boolean): Look {
        val now = wifi()
        if (first) before = now
        val active = networks.activeNetwork
        val caps = active?.let(networks::getNetworkCapabilities)
        val via = when {
            caps == null -> "tidak ada"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> "VPN"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "Wi-Fi"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "data seluler"
            else -> "lainnya"
        }
        return Look(now != null, before?.let { it == now }, active != null && reaches(), via)
    }

    private fun reaches(): Boolean {
        val pool = Executors.newSingleThreadExecutor { Thread(it, "internet").apply { isDaemon = true } }
        return try {
            pool.submit<Boolean> {
                java.net.Socket().use { it.connect(InetSocketAddress("srsendd.com", 443), 4000) }
                true
            }.get(6, TimeUnit.SECONDS)
        } catch (_: Exception) {
            false
        } finally {
            pool.shutdownNow()
        }
    }
}
