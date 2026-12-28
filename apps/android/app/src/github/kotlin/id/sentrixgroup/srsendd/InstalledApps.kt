package id.sentrixgroup.srsendd

import android.content.Context
import android.content.Intent
import java.io.File

/** The apps with an icon in the launcher, which the manifest of this build may see. */
object InstalledApps : AppLister {
    override fun list(context: Context): List<InstalledApp> {
        val pm = context.packageManager
        val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return pm.queryIntentActivities(launcher, 0)
            .map { it.activityInfo.applicationInfo }
            .distinctBy { it.packageName }
            .mapNotNull { info ->
                val path = info.sourceDir ?: return@mapNotNull null
                val splits = info.splitSourceDirs?.toList().orEmpty()
                val version = runCatching { pm.getPackageInfo(info.packageName, 0).versionName }.getOrNull().orEmpty()
                InstalledApp(
                    label = info.loadLabel(pm).toString(),
                    version = version,
                    path = path,
                    size = (splits + path).sumOf { File(it).length() },
                    splits = splits,
                    icon = runCatching { info.loadIcon(pm) }.getOrNull(),
                )
            }
            .sortedBy { it.label.lowercase() }
    }
}
