package id.sentrixgroup.srsendd

import android.app.Activity
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.os.Bundle
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

/** What a transfer can tell the person about: an offer came in, it finished, or it did not. */
enum class Cue { Incoming, Done, Failed }

/** What to do for a cue: play its sound, show a notification. */
data class AlertPlan(val sound: Boolean, val notify: Boolean)

/**
 * The two sounds of the app and the notifications for an app that is not on
 * screen. Nothing here touches the transfer: a sound or a notification that
 * fails is dropped.
 */
object Alerts {
    const val CHANNEL = "alerts"
    const val ID = 3

    private var app: Context? = null

    /** The activities that are started. Above zero the app is on screen. */
    private var started = 0

    val onScreen: Boolean get() = started > 0

    /**
     * The decision, and nothing else. A notification only when the app is not
     * on screen and the person allows them. A sound never for a failure, never
     * with the switch off or a quiet phone, and in the background only when the
     * notification shows too.
     */
    fun plan(cue: Cue, onScreen: Boolean, sounds: Boolean, loud: Boolean, notifications: Boolean): AlertPlan {
        val notify = !onScreen && notifications
        return AlertPlan(sound = cue != Cue.Failed && sounds && loud && (onScreen || notify), notify = notify)
    }

    /** A phone that rings: not on vibrate, not silent, and Do Not Disturb off. */
    fun loud(ringerMode: Int, interruptionFilter: Int): Boolean =
        ringerMode == AudioManager.RINGER_MODE_NORMAL &&
            (interruptionFilter == NotificationManager.INTERRUPTION_FILTER_ALL || interruptionFilter == NotificationManager.INTERRUPTION_FILTER_UNKNOWN)

    /** Which cue a session is at, or none. A transfer this person stopped or declined is not a failure to tell them about. */
    fun cueOf(phase: Phase, failure: Long, declinedHere: Boolean): Cue? = when (phase) {
        Phase.Offered -> Cue.Incoming
        Phase.Done -> Cue.Done
        Phase.Failed -> if (declinedHere || failure == Native.STOPPED) null else Cue.Failed
        else -> null
    }

    fun init(application: Application) {
        app = application
        application.registerActivityLifecycleCallbacks(
            object : Application.ActivityLifecycleCallbacks {
                override fun onActivityStarted(activity: Activity) {
                    started++
                    // The app is open: what the notification said is on the screen now.
                    dismiss()
                }

                override fun onActivityStopped(activity: Activity) {
                    started = (started - 1).coerceAtLeast(0)
                }

                override fun onActivityCreated(activity: Activity, state: Bundle?) {}
                override fun onActivityResumed(activity: Activity) {}
                override fun onActivityPaused(activity: Activity) {}
                override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
                override fun onActivityDestroyed(activity: Activity) {}
            },
        )
    }

    /** [session] changed its phase. Called for every change; each cue is told once. */
    fun changed(session: Session) {
        val context = app ?: return
        try {
            // An offer that is over takes its notification with it.
            if (session.phase != Phase.Offered && Cue.Incoming in session.told) dismiss()
            val cue = cueOf(session.phase, session.failure, session.declinedHere) ?: return
            // On screen the Done sound waits for the box to open: the screen calls opened().
            if (cue == Cue.Done && onScreen) return
            tell(context, session, cue)
        } catch (_: Exception) {
            // Never the transfer's problem.
        }
    }

    /** The box on the Done screen opened. */
    fun opened(session: Session) {
        val context = app ?: return
        try {
            tell(context, session, Cue.Done)
        } catch (_: Exception) {
        }
    }

    /**
     * The last transfer to several receivers ended: one sound or notification for
     * all of them. [last] ended now, and [have] of the [of] receivers have everything.
     */
    fun allEnded(last: Session, have: Int, of: Int) {
        val context = app ?: return
        try {
            if (have == 0) tell(context, last, Cue.Failed)
            else tell(context, last, Cue.Done, localized(context).getString(R.string.group_count, have, of))
        } catch (_: Exception) {
        }
    }

    private fun tell(context: Context, session: Session, cue: Cue, title: String? = null) {
        if (!session.told.add(cue)) return
        val todo = plan(cue, onScreen, Prefs.sounds, loud(context), notifications(context))
        if (todo.notify) show(context, session, cue, title)
        if (todo.sound) play(context, if (cue == Cue.Incoming) R.raw.incoming else R.raw.done)
    }

    private fun loud(context: Context): Boolean = loud(
        context.getSystemService(AudioManager::class.java).ringerMode,
        context.getSystemService(NotificationManager::class.java).currentInterruptionFilter,
    )

    /** Whether a notification of this channel would show: the app's notifications and the channel are both on. */
    private fun notifications(context: Context): Boolean {
        if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) return false
        channel(context)
        val made = context.getSystemService(NotificationManager::class.java).getNotificationChannel(CHANNEL)
        return made == null || made.importance != NotificationManager.IMPORTANCE_NONE
    }

    /** The channel has no sound of its own: the app plays it, so that the switch and the phone's mode decide. */
    fun channel(context: Context) {
        val ctx = localized(context)
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, ctx.getString(R.string.alerts_channel_name), NotificationManager.IMPORTANCE_DEFAULT).apply {
                setSound(null, null)
                enableVibration(false)
                setShowBadge(false)
            },
        )
    }

    /**
     * The notification for [cue]: the texts of its screen, no file names, and
     * nothing about the sender but this: when nobody tapped Receive, that it
     * was accepted automatically and the name stored for that trusted device.
     * [all] stands for several receivers.
     */
    fun build(context: Context, session: Session, cue: Cue, all: String? = null): android.app.Notification {
        val ctx = localized(context)
        val offer = session.offer
        val receivedText = !session.sending && session.receivedText != null
        val title = all ?: when (cue) {
            Cue.Incoming -> ctx.getString(R.string.offer_question, Notices.what(ctx, offer?.files ?: 1L, offer?.text == true))
            Cue.Done -> when {
                receivedText -> ctx.getString(R.string.done_text_received)
                !session.sending -> {
                    val count = session.files.toInt().coerceAtLeast(1)
                    ctx.resources.getQuantityString(R.plurals.done_received, count, count)
                }
                else -> ctx.getString(R.string.done_sent)
            }
            Cue.Failed -> ctx.getString(R.string.alert_failed)
        }
        val auto = session.autoFrom?.let { name -> ctx.getString(R.string.auto_from, Format.safe(name).ifEmpty { ctx.getString(R.string.trusted_no_name) }) }
        // A received text has no second line on its screen either.
        val text = when {
            auto != null && all == null -> auto
            cue == Cue.Done && !receivedText && all == null -> ctx.getString(if (session.sending) R.string.done_sent_text else R.string.done_received_text)
            else -> null
        }
        val open = PendingIntent.getActivity(
            context,
            2,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val builder = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(title)
            .setContentIntent(open)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
        if (text != null) builder.setContentText(text)
        return builder.build()
    }

    private fun show(context: Context, session: Session, cue: Cue, title: String?) {
        channel(context)
        context.getSystemService(NotificationManager::class.java).notify(ID, build(context, session, cue, title))
    }

    private fun dismiss() {
        try {
            app?.getSystemService(NotificationManager::class.java)?.cancel(ID)
        } catch (_: Exception) {
        }
    }

    /**
     * Plays one of the two sounds as a notification event. It asks for no
     * audio focus, so music goes on, and the player is let go when it ends.
     */
    private fun play(context: Context, sound: Int) {
        val player = MediaPlayer()
        try {
            player.setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_NOTIFICATION_EVENT)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build(),
            )
            context.resources.openRawResourceFd(sound).use { player.setDataSource(it.fileDescriptor, it.startOffset, it.length) }
            player.setOnCompletionListener { it.release() }
            player.setOnErrorListener { broken, _, _ ->
                broken.release()
                true
            }
            player.setOnPreparedListener { it.start() }
            player.prepareAsync()
        } catch (_: Exception) {
            player.release()
        }
    }
}
