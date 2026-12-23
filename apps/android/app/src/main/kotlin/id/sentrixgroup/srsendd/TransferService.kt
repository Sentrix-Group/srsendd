package id.sentrixgroup.srsendd

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Keeps a transfer alive while the app is in the background: a foreground
 * service of type dataSync, started by the person's tap (offering, or
 * accepting). It holds the multicast lock that local discovery needs for as
 * long as an endpoint is open. The notification never carries the ticket.
 */
class TransferService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private var lock: WifiManager.MulticastLock? = null
    private val tick = object : Runnable {
        override fun run() {
            refresh()
            handler.postDelayed(this, 1000)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_CANCEL) {
            Transfers.clear()
            finish()
            return START_NOT_STICKY
        }
        channel(this)
        ServiceCompat.startForeground(
            this,
            ID,
            build(this, Transfers.current),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
        )
        if (lock == null) {
            lock = getSystemService(WifiManager::class.java)
                ?.createMulticastLock("srsendd")
                ?.apply {
                    setReferenceCounted(false)
                    acquire()
                }
        }
        handler.removeCallbacks(tick)
        handler.post(tick)
        // Not sticky: after a kill there is nothing to continue; resuming is the person's tap.
        return START_NOT_STICKY
    }

    /** Android limits dataSync to a few hours a day: stop cleanly and keep what arrived. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        Transfers.stop()
        val note = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentText(localized(this).getString(R.string.notification_timeout))
            .setStyle(NotificationCompat.BigTextStyle().bigText(localized(this).getString(R.string.notification_timeout)))
            .setContentIntent(open(this))
            .setAutoCancel(true)
            .build()
        getSystemService(NotificationManager::class.java).notify(ID_TIMEOUT, note)
        finish()
    }

    override fun onTimeout(startId: Int) = onTimeout(startId, 0)

    private fun refresh() {
        val session = Transfers.current
        if (session == null || session.phase == Phase.Done || session.phase == Phase.Failed) {
            finish()
            // Nothing is moving: a downloaded update may install now.
            Dist.updates?.onIdle(applicationContext)
            return
        }
        getSystemService(NotificationManager::class.java).notify(ID, build(this, session))
    }

    private fun finish() {
        handler.removeCallbacks(tick)
        lock?.let { if (it.isHeld) it.release() }
        lock = null
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        handler.removeCallbacks(tick)
        lock?.let { if (it.isHeld) it.release() }
        lock = null
        super.onDestroy()
    }

    companion object {
        const val CHANNEL = "transfers"
        const val ID = 1
        const val ID_TIMEOUT = 2
        const val ACTION_CANCEL = "id.sentrixgroup.srsendd.CANCEL"

        /** Starts the service. Only from a tap: Android refuses it from the background. */
        fun start(context: Context) {
            try {
                ContextCompat.startForegroundService(context, Intent(context, TransferService::class.java))
            } catch (_: Exception) {
                // Refused (for example no longer in the foreground): the transfer still runs while the app lives.
            }
        }

        fun channel(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, context.getString(R.string.channel_name), NotificationManager.IMPORTANCE_LOW).apply {
                    description = context.getString(R.string.channel_description)
                    setShowBadge(false)
                },
            )
        }

        private fun open(context: Context): PendingIntent = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** The notification for a session: files, percent, speed, time left, Open and Cancel. */
        fun build(context: Context, session: Session?): Notification {
            // In the language chosen in Settings, which the service context does not know.
            val ctx = localized(context)
            val title: String
            var percent = -1
            var text: String? = null
            when {
                session == null -> title = ctx.getString(R.string.app_name)
                session.phase == Phase.Waiting || session.phase == Phase.Starting && session.sending ->
                    title = ctx.getString(R.string.notification_waiting)
                else -> {
                    val offer = session.offer
                    val what = if (offer == null) "" else Notices.what(ctx, offer.files, offer.text)
                    title = ctx.getString(
                        if (session.sending) R.string.notification_sending else R.string.notification_receiving,
                        what,
                    )
                    if (session.phase == Phase.Running && session.reconnecting > 0) {
                        percent = session.percent
                        text = ctx.getString(
                            when (Link.lost(attempt = session.reconnecting)) {
                                Lost.NoNetwork -> R.string.notification_no_network
                                Lost.Reconnecting -> R.string.notification_reconnecting
                                Lost.NoAnswer -> R.string.notification_no_answer
                            },
                        )
                    } else if (session.phase == Phase.Running) {
                        percent = session.percent
                        text = Notices.detail(ctx, session.speed, session.total - session.done)
                    }
                }
            }
            val builder = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat)
                .setContentTitle(title)
                .setContentIntent(open(context))
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
                .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(0, ctx.getString(R.string.notification_open), open(context))
                .addAction(
                    0,
                    ctx.getString(R.string.notification_cancel),
                    PendingIntent.getService(
                        context,
                        1,
                        Intent(context, TransferService::class.java).setAction(ACTION_CANCEL),
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                    ),
                )
            if (percent >= 0) {
                builder.setContentText("$percent%" + if (text != null) ", $text" else "")
                builder.setProgress(100, percent, false)
            } else if (session != null && (session.phase == Phase.Waiting || session.phase == Phase.Connected || session.phase == Phase.Starting)) {
                builder.setProgress(0, 0, true)
            }
            return builder.build()
        }
    }
}

/** Texts shared by the notification; no Compose here. */
object Notices {
    fun what(context: Context, files: Long, text: Boolean): String =
        if (text) context.getString(R.string.one_text)
        else context.resources.getQuantityString(R.plurals.files, files.toInt().coerceAtLeast(1), files.toInt())

    /** "2,0 MB/s, 3 s left", or null while the speed is unknown. */
    fun detail(context: Context, speed: Double, remaining: Long): String? {
        if (speed < 1.0) return null
        val seconds = Format.secondsLeft(remaining, speed)
        val left = when {
            seconds < 0 -> null
            seconds < 90 -> context.getString(R.string.time_left_seconds, seconds.toInt().coerceAtLeast(1))
            seconds < 5400 -> context.getString(R.string.time_left_minutes, ((seconds + 30) / 60).toInt())
            else -> context.getString(R.string.time_left_hours, (seconds / 3600).toInt(), ((seconds % 3600) / 60).toInt())
        }
        val rate = context.getString(R.string.speed, Format.bytes(speed.toLong()))
        return if (left != null) "$rate, $left" else rate
    }
}
