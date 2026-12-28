package id.sentrixgroup.srsendd

import android.content.Context
import android.graphics.drawable.Drawable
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
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap

/**
 * An app on this phone that has an icon in the launcher. [split] marks one that
 * is made of several APKs: its main APK alone would not install elsewhere.
 */
class InstalledApp(val label: String, val version: String, val path: String, val size: Long, val split: Boolean, val icon: Drawable? = null)

/** Reads the apps of the launcher. Only the GitHub build has one, see Dist. */
fun interface AppLister {
    fun list(context: Context): List<InstalledApp>
}

object Apps {
    /** The file name an app is sent under. Its label comes from that app, so it is cleaned. */
    fun fileName(label: String, version: String): String {
        val name = "$label $version".map { if (it == '/' || it == '\\' || it == ':' || it.isISOControl()) '_' else it }.joinToString("")
        return name.trim().take(100).ifEmpty { "app" } + ".apk"
    }

    fun matching(apps: List<InstalledApp>, search: String): List<InstalledApp> {
        val wanted = search.trim()
        return if (wanted.isEmpty()) apps else apps.filter { it.label.contains(wanted, ignoreCase = true) }
    }
}

/** The apps of the launcher with a search field. [apps] is null while the list is read. */
@Composable
fun AppsScreen(apps: List<InstalledApp>?, onBack: () -> Unit, onPick: (InstalledApp) -> Unit) {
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
                    items(Apps.matching(apps, search)) { app -> AppRow(app) { onPick(app) } }
                }
            }
        }
    }
}

@Composable
private fun AppRow(app: InstalledApp, onPick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).testTag("app-row").focusRing()
            .clickable(enabled = !app.split, role = Role.Button, onClick = onPick)
            .alpha(if (app.split) 0.45f else 1f).padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val px = with(LocalDensity.current) { 40.dp.roundToPx() }
        val picture = remember(app.icon, px) { app.icon?.let { runCatching { it.toBitmap(px, px).asImageBitmap() }.getOrNull() } }
        Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
            if (picture != null) Image(picture, null, Modifier.fillMaxSize()) else PixelIcon(iconOf(Kind.Other), Colors.Gold)
        }
        Column(Modifier.weight(1f)) {
            T(Format.safe(app.label), size = 16.sp, weight = FontWeight.Medium, maxLines = 1)
            if (app.split) T(stringResource(R.string.app_split), color = Colors.Body, size = 13.sp)
        }
        T(Format.bytes(app.size), color = Colors.Body)
    }
}
