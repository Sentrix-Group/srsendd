package id.sentrixgroup.srsendd

import android.content.Context
import android.content.pm.ApplicationInfo
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The page that says what a release brought, and when it opens by itself. Its lines are in the APK. */
object WhatsNew {
    private const val FILE = "settings"
    private const val SEEN = "whats_new_seen"

    /** When the app was first installed and last updated. A test says its own. */
    internal var times: (Context) -> Pair<Long, Long> = ::installTimes

    /** A build people install as a release. Nightly updates too often, and a debug build is a developer's. */
    internal var release: (Context) -> Boolean = ::isRelease

    internal fun installTimes(context: Context): Pair<Long, Long> = try {
        val info = context.packageManager.getPackageInfo(context.packageName, 0)
        info.firstInstallTime to info.lastUpdateTime
    } catch (_: Exception) {
        0L to 0L
    }

    internal fun isRelease(context: Context): Boolean =
        context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0 && !context.packageName.endsWith(".nightly")

    /**
     * Whether the page for the release [notes] opens by itself. [seen] is the
     * release whose page was shown last, null when none was. An app that was
     * never updated is a fresh install: there is nothing new to it.
     */
    fun due(notes: String, seen: String?, installed: Long, updated: Long, release: Boolean): Boolean =
        release && seen != notes && (seen != null || installed != updated)

    /** Asked once at a normal start. True opens the page; either way this release is not asked about again. */
    fun opensNow(context: Context): Boolean {
        if (!release(context)) return false
        val store = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        val notes = context.getString(R.string.whats_new_for)
        val (installed, updated) = times(context)
        val due = due(notes, store.getString(SEEN, null), installed, updated, true)
        store.edit().putString(SEEN, notes).apply()
        return due
    }

    /** For tests: as if no page was ever shown. */
    internal fun forget(context: Context) {
        context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().remove(SEEN).apply()
    }
}

/** What is new in this release. The line about apps is only for a build that can send them. */
@Composable
fun WhatsNewScreen(apps: Boolean, onClose: () -> Unit) {
    val lines = stringArrayResource(R.array.whats_new).toMutableList()
    if (apps) lines.add(1, stringResource(R.string.whats_new_apps))
    Frame(
        header = { SubHeader(stringResource(R.string.whats_new_title, stringResource(R.string.whats_new_for)), onClose) },
        footer = { PrimaryButton(stringResource(R.string.whats_new_ok), onClose, Modifier.testTag("whats-new-ok")) },
    ) {
        for (line in lines) {
            Row(Modifier.padding(horizontal = 4.dp, vertical = 9.dp).testTag("whats-new-line")) {
                T("> ", color = Colors.Gold, size = 16.sp)
                T(line, size = 16.sp, lineHeight = 1.35f)
            }
        }
    }
}
