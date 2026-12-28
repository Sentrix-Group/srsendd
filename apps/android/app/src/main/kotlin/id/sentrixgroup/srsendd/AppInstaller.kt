package id.sentrixgroup.srsendd

import android.content.Context
import android.content.pm.PackageInstaller
import android.net.Uri

/** How the install of a received app stands, for the dialog. */
enum class InstallState(val text: Int) {
    Installing(R.string.install_installing),
    Installed(R.string.install_done),
    NotAnApp(R.string.install_not_app),
    NoFit(R.string.install_no_fit),
    NoRoom(R.string.install_no_room),
    Conflict(R.string.install_conflict),
    Failed(R.string.install_failed),
    ;

    companion object {
        /** What an answer of the system installer means. Null when the person said no: nothing to say. */
        fun of(status: Int): InstallState? = when (status) {
            PackageInstaller.STATUS_SUCCESS -> Installed
            PackageInstaller.STATUS_FAILURE_ABORTED -> null
            PackageInstaller.STATUS_FAILURE_INVALID -> NotAnApp
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> NoFit
            PackageInstaller.STATUS_FAILURE_STORAGE -> NoRoom
            PackageInstaller.STATUS_FAILURE_CONFLICT -> Conflict
            else -> Failed
        }
    }
}

/** Installs a received app made of several parts. Only the GitHub build has one, see Dist. */
interface AppInstaller {
    /** Null when there is nothing to show. */
    val state: InstallState?

    /** Hands the file at [uri] to the system installer, which asks the person. Only after a tap. */
    fun install(context: Context, uri: Uri)

    /** The person closed the dialog. */
    fun dismiss()
}
