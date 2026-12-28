package id.sentrixgroup.srsendd

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/** The daily check, run by the system when the constraints hold, and a check or an update the person asked for. */
class UpdateWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        Log.i("srsendd-update", "the check job is running")
        Updater.load(applicationContext)
        val asked = inputData.getBoolean(Updater.ASKED_NOW, false)
        val worked = Updater.run(applicationContext, asked, inputData.getBoolean(Updater.DOWNLOAD, false)) {
            // A download the person asked for goes on when the app is left: the
            // job shows a notification and the system keeps it running. Where the
            // system does not allow that, the download is an ordinary job, and
            // what it got is kept for the next try.
            if (asked) {
                try {
                    setForegroundAsync(Updater.downloading(applicationContext)).get(5, TimeUnit.SECONDS)
                } catch (e: Exception) {
                    Log.i("srsendd-update", "the download runs without a notification: ${e.javaClass.simpleName}")
                }
            }
        }
        return when {
            worked -> Result.success()
            // A full storage does not get better by asking again in a minute.
            Updater.failure == UpdateFailure.NoSpace -> Result.failure()
            else -> Result.retry()
        }
    }
}
