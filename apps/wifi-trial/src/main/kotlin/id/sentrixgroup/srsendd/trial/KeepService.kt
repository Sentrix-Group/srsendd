package id.sentrixgroup.srsendd.trial

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/** Keeps a run alive with the screen off, with the same means as the real app: this service, a wake lock and a Wi-Fi lock. */
class KeepService : Service() {
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, "Percobaan", NotificationManager.IMPORTANCE_LOW))
        val note = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle("Percobaan sedang berjalan")
            .setOngoing(true)
            .build()
        startForeground(1, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        if (wake == null) {
            wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "srsendd:trial")
                .apply { setReferenceCounted(false) }
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT < 34) {
                wifi = getSystemService(WifiManager::class.java)?.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "srsendd:trial")
                    ?.apply { setReferenceCounted(false) }
            }
        }
        wake?.acquire(HOLD)
        runCatching { wifi?.acquire() }
        // The start came just after the end: it must not stay.
        if (leave == null) stopSelf()
        return START_NOT_STICKY
    }

    /** Swiped away: the group goes too. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        leave?.invoke()
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        leave?.invoke()
        stopSelf()
    }

    override fun onDestroy() {
        runCatching { wake?.release() }
        runCatching { wifi?.release() }
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "run"
        private const val HOLD = 60 * 60_000L

        /** Ends the run that is going on. Null when there is none. */
        var leave: (() -> Unit)? = null

        fun start(context: Context) {
            runCatching { context.startForegroundService(Intent(context, KeepService::class.java)) }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, KeepService::class.java))
        }
    }
}
