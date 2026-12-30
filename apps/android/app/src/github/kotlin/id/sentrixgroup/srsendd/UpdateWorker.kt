package id.sentrixgroup.srsendd

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters

/** The daily check, run by the system when the constraints hold, and a check the person asked for. */
class UpdateWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        Log.i("srsendd-update", "the check job is running")
        Updater.load(applicationContext)
        val worked = Updater.run(applicationContext, inputData.getBoolean(Updater.ASKED_NOW, false))
        return if (worked) Result.success() else Result.retry()
    }
}
