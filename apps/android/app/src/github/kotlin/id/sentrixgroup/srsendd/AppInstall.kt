package id.sentrixgroup.srsendd

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.widget.Toast
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.FileInputStream
import java.nio.ByteBuffer
import java.util.concurrent.Executors

/**
 * Installs a received ".apks" file with the system installer. It starts only
 * from a tap, and the system asks the person every time. Apart from the
 * update of this app: see Updater.
 */
object AppInstall : AppInstaller {
    override var state by mutableStateOf<InstallState?>(null)
        internal set

    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    override fun dismiss() {
        state = null
    }

    override fun install(context: Context, uri: Uri) {
        val app = context.applicationContext
        if (!app.packageManager.canRequestPackageInstalls()) {
            Toast.makeText(app, R.string.install_allow, Toast.LENGTH_LONG).show()
            app.startActivity(
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            return
        }
        if (state == InstallState.Installing) return
        state = InstallState.Installing
        worker.execute {
            val failed = send(app, uri)
            if (failed != null) main.post { state = failed }
        }
    }

    /** Streams the APKs into a session and commits it. Returns why not, or null when the system has it. */
    private fun send(context: Context, uri: Uri): InstallState? {
        var session: PackageInstaller.Session? = null
        return try {
            (context.contentResolver.openFileDescriptor(uri, "r") ?: return InstallState.Failed).use { fd ->
                val file = FileInputStream(fd.fileDescriptor)
                val channel = file.channel
                val tail = ByteBuffer.allocate(minOf(channel.size(), ApkSet.TAIL.toLong()).toInt())
                channel.position(channel.size() - tail.capacity())
                while (tail.hasRemaining() && channel.read(tail) >= 0) Unit
                val expected = ApkSet.entries(tail.array()) ?: throw ApkSet.NotAnApp()
                channel.position(0)
                val installer = context.packageManager.packageInstaller
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    // Never without a tap, whatever this app installed before.
                    params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
                }
                val id = installer.createSession(params)
                val open = installer.openSession(id)
                session = open
                ApkSet.read(file.buffered(), expected) { name, bytes ->
                    open.openWrite(name, 0, -1).use { out ->
                        bytes.copyTo(out)
                        open.fsync(out)
                    }
                }
                val answer = PendingIntent.getBroadcast(
                    context,
                    id,
                    Intent(context, AppInstallReceiver::class.java).setPackage(context.packageName),
                    // The system adds the confirmation intent to it: it has to be mutable.
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                )
                open.commit(answer.intentSender)
                open.close()
            }
            null
        } catch (e: Exception) {
            runCatching { session?.abandon() }
            runCatching { session?.close() }
            if (e is ApkSet.NotAnApp) InstallState.NotAnApp else InstallState.Failed
        }
    }
}
