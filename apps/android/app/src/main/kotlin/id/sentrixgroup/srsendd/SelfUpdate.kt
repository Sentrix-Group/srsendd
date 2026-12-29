package id.sentrixgroup.srsendd

import android.content.Context

/** Where the update check stands, for the Settings screen. */
enum class UpdateState {
    /** Nothing has happened yet, or the check is off. */
    Idle,
    Checking,
    UpToDate,

    /** A newer version is out. "Update" opens its APK in the browser. */
    Available,
    Failed,
}

/** Why a check did not work, as far as the app can tell. */
enum class UpdateFailure {
    /** GitHub could not be reached: no network, no name, no answer in time. */
    NoConnection,

    /** GitHub answered with an error of its own (HTTP 5xx). */
    NoAnswer,

    /** GitHub says no for now: too many requests (HTTP 403 or 429). */
    TooMany,

    /** The release information is not what its checksum list names. */
    NoMatch,

    /** Anything else. */
    Other,
}

/** The line Settings shows for a failed check. */
fun updateFailureText(failure: UpdateFailure?): Int = when (failure) {
    UpdateFailure.NoConnection -> R.string.updates_failed_connection
    UpdateFailure.NoAnswer -> R.string.updates_failed_server
    UpdateFailure.TooMany -> R.string.updates_failed_limit
    UpdateFailure.NoMatch -> R.string.updates_failed_mismatch
    UpdateFailure.Other, null -> R.string.updates_failed
}

/**
 * What the app needs from the update check. Only the GitHub build has one
 * ([Dist.updates]); the store build has none.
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

    /** The APK of the version found: "Update" opens it in the browser. */
    val apkUrl: String?

    /** Checks now because the person asked: also when the daily check is off. */
    fun checkNow(context: Context)
}
