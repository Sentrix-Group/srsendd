package id.sentrixgroup.srsendd

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller

/** What the system installer answers to the install this app asked for. */
class InstallStatusReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (confirm != null) Updater.confirm(context, confirm)
            }
            // The app is replaced and stopped on success, so there is nothing to show.
            PackageInstaller.STATUS_SUCCESS -> {}
            else -> Updater.installFailed()
        }
    }
}
