package id.sentrixgroup.srsendd

import android.content.Context
import androidx.work.Worker
import androidx.work.WorkerParameters

/** The daily check, run by the system when the constraints hold. */
class UpdateWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        Updater.start(applicationContext)
        return if (Updater.run(applicationContext)) Result.success() else Result.retry()
    }
}
