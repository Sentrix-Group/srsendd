package id.sentrixgroup.srsendd

import android.content.Context
import android.content.Intent
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.drawable.toBitmap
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
                InstalledApp(
                    label = info.loadLabel(pm).toString(),
                    version = "",
                    path = path,
                    size = (splits + path).sumOf { File(it).length() },
                    splits = splits,
                    id = info.packageName,
                )
            }
            .sortedBy { it.label.lowercase() }
    }

    override fun version(context: Context, app: InstalledApp): String =
        runCatching { context.packageManager.getPackageInfo(app.id, 0).versionName }.getOrNull().orEmpty()

    override fun icon(context: Context, app: InstalledApp, px: Int): ImageBitmap? =
        runCatching { context.packageManager.getApplicationIcon(app.id).toBitmap(px, px).asImageBitmap() }.getOrNull()
}
