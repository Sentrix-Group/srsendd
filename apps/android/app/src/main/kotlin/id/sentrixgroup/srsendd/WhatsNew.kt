package id.sentrixgroup.srsendd

import android.content.Context
import android.content.pm.ApplicationInfo
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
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

/** The older releases, newest first: the version, its date and its lines. See docs/releasing.md. */
private val OLDER = listOf(
    Triple("0.2.0", R.string.version_0_2_0_date, R.array.version_0_2_0),
    Triple("0.1.1", R.string.version_0_1_1_date, R.array.version_0_1_1),
    Triple("0.1.0", R.string.version_0_1_0_date, R.array.version_0_1_0),
)

/** The lines of an older release. In 0.2.0 the line about apps is only for a build that can send them. */
@Composable
private fun olderLines(version: String, lines: Int, apps: Boolean): List<String> {
    val all = stringArrayResource(lines).toMutableList()
    if (apps && version == "0.2.0") all.add(1, stringResource(R.string.version_0_2_0_apps))
    return all
}

@Composable
private fun Lines(lines: List<String>) {
    for (line in lines) {
        Row(Modifier.padding(horizontal = 4.dp, vertical = 9.dp).testTag("whats-new-line")) {
            T("> ", color = Colors.Gold, size = 16.sp)
            T(line, size = 16.sp, lineHeight = 1.35f)
        }
    }
}

/** What is new in this release, and the way to the older ones. */
@Composable
fun WhatsNewScreen(onAll: () -> Unit = {}, onClose: () -> Unit) {
    Frame(
        header = { SubHeader(stringResource(R.string.whats_new_title, stringResource(R.string.whats_new_for)), onClose) },
        footer = { PrimaryButton(stringResource(R.string.whats_new_ok), onClose, Modifier.testTag("whats-new-ok")) },
    ) {
        Lines(stringArrayResource(R.array.whats_new).toList())
        T(
            stringResource(R.string.whats_new_all),
            Modifier.heightIn(min = 48.dp).focusRing().clickable(role = Role.Button, onClick = onAll).testTag("whats-new-all").padding(horizontal = 4.dp, vertical = 12.dp),
            color = Colors.Gold,
        )
    }
}

/** Every release, newest first. This one has no date: it is not out while it is built. */
@Composable
fun AllVersionsScreen(apps: Boolean, onBack: () -> Unit) {
    Frame(header = { SubHeader(stringResource(R.string.all_versions), onBack) }) {
        VersionTitle(stringResource(R.string.whats_new_for))
        Lines(stringArrayResource(R.array.whats_new).toList())
        for ((version, date, lines) in OLDER) {
            VersionTitle("$version, ${stringResource(date)}")
            Lines(olderLines(version, lines, apps))
        }
    }
}

@Composable
private fun VersionTitle(text: String) {
    T(text, Modifier.padding(start = 4.dp, top = 18.dp, bottom = 4.dp).testTag("version-title"), size = 18.sp, weight = FontWeight.ExtraBold)
}
