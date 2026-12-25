package id.sentrixgroup.srsendd

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters

/** The daily check, run by the system when the constraints hold. */
class UpdateWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        Log.i("srsendd-update", "the check job is running")
        Updater.start(applicationContext)
        return if (Updater.run(applicationContext, inputData.getBoolean(Updater.ASKED_NOW, false))) Result.success() else Result.retry()
    }
}
