package id.sentrixgroup.srsendd

import android.content.Context

/** Where the self update stands, for the Settings screen. */
enum class UpdateState {
    /** Nothing has happened yet, or the check is off. */
    Idle,
    Checking,
    UpToDate,
    Downloading,

    /** A newer version is out. Nothing is downloaded until the person taps Update. */
    Available,

    /** A newer build is downloaded and checked; it installs when no transfer is running. */
    Waiting,

    /** The person has to allow this app to install updates, once, in the system settings. */
    NeedsPermission,
    Installing,
    Failed,
}

/** Why an update did not work, as far as the app can tell. */
enum class UpdateFailure {
    /** GitHub could not be reached: no network, no name, no answer in time. */
    NoConnection,

    /** GitHub answered with an error of its own (HTTP 5xx). */
    NoAnswer,

    /** GitHub says no for now: too many requests (HTTP 403 or 429). */
    TooMany,

    /** The download is not the file the release names, or not a newer build of this app with this app's key. */
    NoMatch,

    /** The system did not install it, or the person said no. */
    NotInstalled,

    /** The phone's storage is too full for the download. */
    NoSpace,

    /** Anything else. */
    Other,
}

/** The line Settings shows for a failed update. */
fun updateFailureText(failure: UpdateFailure?): Int = when (failure) {
    UpdateFailure.NoConnection -> R.string.updates_failed_connection
    UpdateFailure.NoAnswer -> R.string.updates_failed_server
    UpdateFailure.TooMany -> R.string.updates_failed_limit
    UpdateFailure.NoMatch -> R.string.updates_failed_mismatch
    UpdateFailure.NotInstalled -> R.string.updates_failed_install
    UpdateFailure.NoSpace -> R.string.updates_failed_space
    UpdateFailure.Other, null -> R.string.updates_failed
}

/**
 * What the app needs from the self update. Only the GitHub build has one
 * ([Dist.updates]); the store build has no updater code at all.
 */
interface SelfUpdate {
    /** Whether the person said yes to the daily check. Off until they do. */
    val enabled: Boolean

    /** Whether the question was asked already: it is asked once. */
    val asked: Boolean

    val state: UpdateState

    /** Why, when [state] is [UpdateState.Failed]. */
    val failure: UpdateFailure?

    /** The version found, when there is a newer one. */
    val version: String?

    /** Schedules the daily check when it is on. Called when the app starts. */
    fun start(context: Context)

    /** The answer to the question, or the switch in Settings. */
    fun choose(context: Context, on: Boolean)

    /** Where to read what the version found brought. */
    val notesUrl: String?

    /** Checks now because the person asked: also when the daily check is off. It only looks. */
    fun checkNow(context: Context)

    /** Downloads the version found, checks it and hands it to the system, which asks the person. */
    fun update(context: Context)

    /** A transfer ended: a waiting update may install. */
    fun onIdle(context: Context)

    /** Opens the system screen where the person lets this app install updates. */
    fun allowInstalls(context: Context)
}
