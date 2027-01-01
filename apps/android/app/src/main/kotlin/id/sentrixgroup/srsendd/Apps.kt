package id.sentrixgroup.srsendd

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * An app on this phone that has an icon in the launcher. [splits] are the other
 * APKs of one that is made of several parts, and [size] is the sum of all.
 * [id] tells it from every other app; the list leaves [version] empty.
 */
class InstalledApp(val label: String, val version: String, val path: String, val size: Long, val splits: List<String> = emptyList(), val id: String = path)

/** Reads the apps of the launcher. Only the GitHub build has one, see Dist. */
fun interface AppLister {
    /** Name, path, size and parts only: the list must be there fast. */
    fun list(context: Context): List<InstalledApp>

    /** The version of one app, read when it is picked. */
    fun version(context: Context, app: InstalledApp): String = app.version

    /** The icon of one app at [px] pixels, read when its row comes on screen. Off the main thread. */
    fun icon(context: Context, app: InstalledApp, px: Int): ImageBitmap? = null
}

object Apps {
    /** The list as it was read last, kept while the app runs: the page shows it at once. */
    var known by mutableStateOf<List<InstalledApp>?>(null)

    /** The icons that were loaded, by the id of the app. Main thread only. */
    val icons = android.util.LruCache<String, ImageBitmap>(300)

    /** [app] with its version, for the name of the file it is sent as. */
    fun picked(context: Context, lister: AppLister?, app: InstalledApp): InstalledApp =
        InstalledApp(app.label, lister?.version(context, app) ?: app.version, app.path, app.size, app.splits, app.id)

    /** The file name an app is sent under. Its label comes from that app, so it is cleaned. */
    fun fileName(label: String, version: String, parts: Boolean = false): String {
        val name = "$label $version".map { if (it == '/' || it == '\\' || it == ':' || it.isISOControl()) '_' else it }.joinToString("")
        return SendName.clean(name.trim().take(100).ifEmpty { "app" } + if (parts) ".apks" else ".apk")
    }

    fun matching(apps: List<InstalledApp>, search: String): List<InstalledApp> {
        val wanted = search.trim()
        return if (wanted.isEmpty()) apps else apps.filter { it.label.contains(wanted, ignoreCase = true) }
    }
}

/** The apps of the launcher with a search field. [apps] is null while the list is read; [icon] loads the icon of a row. */
@Composable
fun AppsScreen(apps: List<InstalledApp>?, onBack: () -> Unit, icon: ((InstalledApp, Int) -> ImageBitmap?)? = null, onPick: (InstalledApp) -> Unit) {
    var search by rememberSaveable { mutableStateOf("") }
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            SubHeader(stringResource(R.string.add_app), onBack)
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).heightIn(min = 54.dp).background(Colors.Panel)
                    .border(1.dp, Colors.Gray).padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BasicTextField(
                    search,
                    { search = it },
                    Modifier.weight(1f).testTag("app-search"),
                    textStyle = TextStyle(fontFamily = Mono, fontSize = 15.sp, color = Colors.Text),
                    cursorBrush = SolidColor(Colors.Gold),
                    singleLine = true,
                    decorationBox = { inner ->
                        if (search.isEmpty()) T(stringResource(R.string.search), color = Colors.Gray)
                        inner()
                    },
                )
            }
            if (apps == null) {
                T(stringResource(R.string.loading_apps), Modifier.padding(horizontal = 20.dp, vertical = 14.dp), color = Colors.Body)
            } else {
                LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp).testTag("app-list")) {
                    // The key keeps a row and its icon with its app while the list scrolls or is searched.
                    items(Apps.matching(apps, search), key = { it.id }) { app -> AppRow(app, icon) { onPick(app) } }
                }
            }
        }
    }
}

@Composable
private fun AppRow(app: InstalledApp, icon: ((InstalledApp, Int) -> ImageBitmap?)?, onPick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).testTag("app-row").focusRing()
            .clickable(role = Role.Button, onClick = onPick).padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val px = with(LocalDensity.current) { 40.dp.roundToPx() }
        // Loaded in the background when the row comes on screen, and kept for the next time.
        val picture by produceState(Apps.icons.get(app.id), app.id, px) {
            if (value == null && icon != null) {
                value = withContext(Dispatchers.IO) { runCatching { icon(app, px) }.getOrNull() }?.also { Apps.icons.put(app.id, it) }
            }
        }
        Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
            val loaded = picture
            if (loaded != null) Image(loaded, null, Modifier.fillMaxSize().testTag("app-icon")) else PixelIcon(iconOf(Kind.Other), Colors.Gold, 40.dp)
        }
        T(Format.safe(app.label), Modifier.weight(1f), size = 16.sp, weight = FontWeight.Medium, maxLines = 1)
        T(Format.bytes(app.size), color = Colors.Body)
    }
}
