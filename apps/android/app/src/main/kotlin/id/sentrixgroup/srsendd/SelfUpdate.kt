package id.sentrixgroup.srsendd

import android.content.Context

/** Where the self update stands, for the Settings screen. */
enum class UpdateState {
    /** Nothing has happened yet, or the check is off. */
    Idle,
    Checking,
    UpToDate,
    Downloading,

    /** A newer build is downloaded and checked; it installs when no transfer is running. */
    Waiting,

    /** The person has to allow this app to install updates, once, in the system settings. */
    NeedsPermission,
    Installing,
    Failed,
}

/**
 * What the app needs from the self update. Only the GitHub build has one
 * ([Dist.updates]); the store build has no updater code at all.
 */
interface SelfUpdate {
    /** Whether the person said yes. Off until they do. */
    val enabled: Boolean

    /** Whether the question was asked already: it is asked once. */
    val asked: Boolean

    val state: UpdateState

    /** The version found, when there is a newer one. */
    val version: String?

    /** Schedules the daily check when it is on. Called when the app starts. */
    fun start(context: Context)

    /** The answer to the question, or the switch in Settings. */
    fun choose(context: Context, on: Boolean)

    /** Checks now because the person asked: also when the daily check is off. Installs what it finds. */
    fun checkNow(context: Context)

    /** A transfer ended: a waiting update may install. */
    fun onIdle(context: Context)

    /** Opens the system screen where the person lets this app install updates. */
    fun allowInstalls(context: Context)
}
