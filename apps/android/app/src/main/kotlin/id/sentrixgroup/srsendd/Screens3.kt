package id.sentrixgroup.srsendd

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.text.DateFormat
import java.util.Date

// ---- Pengaturan --------------------------------------------------------

@Composable
private fun SettingRow(
    label: String,
    modifier: Modifier = Modifier,
    value: String? = null,
    hint: String? = null,
    onClick: () -> Unit,
) {
    Column(
        modifier.fillMaxWidth().heightIn(min = 56.dp).focusRing().clickable(role = Role.Button, onClick = onClick).padding(horizontal = 4.dp, vertical = 10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            T(label, size = 16.sp, weight = FontWeight.Medium)
            // The value takes what the label leaves and sits against the arrow.
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
                if (value != null) T(value, color = Colors.Gold, size = 14.sp, align = TextAlign.End)
            }
            T(">", color = Colors.Gray, size = 16.sp)
        }
        if (hint != null) T(hint, Modifier.padding(top = 2.dp), size = 12.sp, color = Colors.Body)
    }
    Box(Modifier.fillMaxWidth().height(1.dp).background(Colors.Line))
}

/** A pixel switch: a bar with a block that sits left when off and right when on. */
@Composable
fun PixelSwitch(on: Boolean) {
    Box(Modifier.size(width = 48.dp, height = 24.dp).border(2.dp, if (on) Colors.Gold else Colors.Gray).padding(3.dp)) {
        Box(
            Modifier.align(if (on) Alignment.CenterEnd else Alignment.CenterStart).size(16.dp, 14.dp)
                .background(if (on) Colors.Gold else Colors.Gray),
        )
    }
}

/**
 * The self update of Settings; only the GitHub build passes one. The switch
 * is the daily check. The Version row checks when it is tapped, also with the
 * switch off, and shows [status] under its name.
 */
class UpdatesRow(
    val enabled: Boolean,
    val status: String,
    val needsPermission: Boolean,
    val onToggle: (Boolean) -> Unit,
    val onCheck: () -> Unit,
    val onAllow: () -> Unit,
)

@Composable
fun UpdateQuestionDialog(onAnswer: (Boolean) -> Unit) {
    Dialog(onDismissRequest = {}, properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnBackPress = false, dismissOnClickOutside = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp).testTag("update-question"),
        ) {
            T(stringResource(R.string.updates_question_title), Modifier.padding(bottom = 12.dp), size = 22.sp, weight = FontWeight.ExtraBold)
            T(stringResource(R.string.updates_question_text), Modifier.padding(bottom = 18.dp), color = Colors.Body)
            PrimaryButton(stringResource(R.string.updates_yes), { onAnswer(true) }, Modifier.padding(bottom = 10.dp).testTag("update-yes"))
            OutlineButton(stringResource(R.string.updates_no), { onAnswer(false) }, Modifier.fillMaxWidth().testTag("update-no"))
        }
    }
}

@Composable
fun SettingsScreen(
    languageName: String,
    location: String,
    version: String,
    keepHistory: Boolean,
    onLanguage: () -> Unit,
    onNotifications: () -> Unit,
    onLocation: () -> Unit,
    onKeepHistory: (Boolean) -> Unit,
    onPrivacy: () -> Unit,
    onLicenses: () -> Unit,
    onTab: (Tab) -> Unit,
    onWebsite: () -> Unit = {},
    onSource: () -> Unit = {},
    onFeedback: () -> Unit = {},
    onMadeBy: () -> Unit = {},
    updates: UpdatesRow? = null,
) {
    Frame(
        header = { RootHeader(title = stringResource(R.string.settings_title)) },
        tabs = { Tabs(Tab.Settings, onTab) },
    ) {
        SettingRow(stringResource(R.string.set_language), Modifier.testTag("set-language"), value = languageName, onClick = onLanguage)
        SettingRow(
            stringResource(R.string.set_notifications),
            Modifier.testTag("set-notifications"),
            hint = stringResource(R.string.set_notifications_hint),
            onClick = onNotifications,
        )
        SettingRow(stringResource(R.string.set_location), Modifier.testTag("set-location"), value = location, onClick = onLocation)
        val stateText = stringResource(if (keepHistory) R.string.state_on else R.string.state_off)
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("set-history").focusRing()
                .toggleable(keepHistory, role = Role.Switch, onValueChange = onKeepHistory)
                .padding(horizontal = 4.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            T(stringResource(R.string.set_history), Modifier.weight(1f), size = 16.sp, weight = FontWeight.Medium)
            T(stateText, color = Colors.Body, size = 14.sp)
            PixelSwitch(keepHistory)
        }
        if (updates != null) {
            val on = stringResource(if (updates.enabled) R.string.state_on else R.string.state_off)
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("set-updates").focusRing()
                    .toggleable(updates.enabled, role = Role.Switch, onValueChange = updates.onToggle)
                    .padding(horizontal = 4.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    T(stringResource(R.string.set_updates), size = 16.sp, weight = FontWeight.Medium)
                    T(stringResource(R.string.set_updates_hint), color = Colors.Body, size = 13.sp)
                }
                T(on, color = Colors.Body, size = 14.sp)
                PixelSwitch(updates.enabled)
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Colors.Line))
        T(stringResource(R.string.set_about), Modifier.padding(start = 4.dp, top = 22.dp, bottom = 6.dp).testTag("about-title"), size = 13.sp, color = Colors.Body, weight = FontWeight.Medium)
        T(stringResource(R.string.about_text), Modifier.padding(start = 4.dp, end = 4.dp, bottom = 10.dp).testTag("about-text"), size = 14.sp, color = Colors.Body)
        Box(Modifier.fillMaxWidth().height(1.dp).background(Colors.Line))
        SettingRow(stringResource(R.string.set_website), Modifier.testTag("set-website"), onClick = onWebsite)
        SettingRow(stringResource(R.string.set_source), Modifier.testTag("set-source"), onClick = onSource)
        SettingRow(stringResource(R.string.set_feedback), Modifier.testTag("set-feedback"), hint = stringResource(R.string.set_feedback_hint), onClick = onFeedback)
        SettingRow(stringResource(R.string.set_privacy), Modifier.testTag("set-privacy"), onClick = onPrivacy)
        SettingRow(stringResource(R.string.set_licenses), Modifier.testTag("set-licenses"), onClick = onLicenses)
        // With an updater a tap on the row checks for a new version; the store build shows plain text.
        val check = if (updates == null) Modifier else Modifier.focusRing().clickable(role = Role.Button, onClick = updates.onCheck)
        Column(Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("set-version").then(check).padding(horizontal = 4.dp, vertical = 10.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                T(stringResource(R.string.set_version), size = 16.sp, weight = FontWeight.Medium)
                T(version, Modifier.weight(1f).testTag("version"), color = Colors.Body, size = 14.sp, align = TextAlign.End)
            }
            if (updates != null) {
                T(updates.status, Modifier.padding(top = 2.dp).testTag("updates-status"), color = Colors.Body, size = 13.sp)
            }
        }
        if (updates != null && updates.needsPermission) {
            OutlineButton(stringResource(R.string.updates_allow), updates.onAllow, Modifier.padding(horizontal = 4.dp, vertical = 8.dp).testTag("updates-allow"))
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Colors.Line))
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(top = 18.dp).focusRing().clickable(role = Role.Button, onClick = onMadeBy).testTag("made-by").padding(horizontal = 4.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            androidx.compose.foundation.Image(
                androidx.compose.ui.res.painterResource(R.drawable.sentrix_group),
                contentDescription = null,
                modifier = Modifier.size(width = 23.dp, height = 22.dp),
            )
            T(stringResource(R.string.made_by), size = 14.sp, color = Colors.Body)
        }
    }
}

@Composable
fun LanguageDialog(current: String, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(stringResource(R.string.set_language), Modifier.padding(bottom = 16.dp), size = 22.sp, weight = FontWeight.ExtraBold)
            for ((tag, name) in listOf("" to R.string.lang_system, "id" to R.string.lang_id, "en" to R.string.lang_en)) {
                val label = stringResource(name)
                val picked = current == tag
                val mod = Modifier.padding(bottom = 10.dp).testTag("lang-" + tag.ifEmpty { "system" })
                if (picked) PrimaryButton(label, { onPick(tag) }, mod) else OutlineButton(label, { onPick(tag) }, mod.fillMaxWidth())
            }
        }
    }
}

/** Asked after "Camera": a photo or a video? The phone's own camera app takes it. */
@Composable
fun CameraDialog(onPhoto: () -> Unit, onVideo: () -> Unit, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 12.dp),
        ) {
            T(stringResource(R.string.camera), Modifier.padding(bottom = 16.dp), size = 22.sp, weight = FontWeight.ExtraBold)
            PrimaryButton(stringResource(R.string.camera_photo), onPhoto, Modifier.padding(bottom = 10.dp).testTag("shot-photo"))
            OutlineButton(stringResource(R.string.camera_video), onVideo, Modifier.padding(bottom = 10.dp).fillMaxWidth().testTag("shot-video"))
        }
    }
}

/** Asked after "Send feedback": by email, or on GitHub? */
@Composable
fun FeedbackDialog(onEmail: () -> Unit, onGithub: () -> Unit, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 12.dp).testTag("feedback-dialog"),
        ) {
            T(stringResource(R.string.set_feedback), Modifier.padding(bottom = 16.dp), size = 22.sp, weight = FontWeight.ExtraBold)
            PrimaryButton(stringResource(R.string.feedback_email), onEmail, Modifier.padding(bottom = 10.dp).testTag("feedback-email"))
            OutlineButton(stringResource(R.string.feedback_github), onGithub, Modifier.padding(bottom = 10.dp).fillMaxWidth().testTag("feedback-github"))
        }
    }
}

/** The phone has no mail app: the address, to copy and use elsewhere. */
@Composable
fun NoMailDialog(address: String, onCopy: () -> Unit, onDismiss: () -> Unit) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 12.dp).testTag("no-mail-dialog"),
        ) {
            T(stringResource(R.string.feedback_no_mail), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(stringResource(R.string.feedback_write_to), Modifier.padding(top = 8.dp), color = Colors.Body)
            T(address, Modifier.padding(top = 4.dp, bottom = 22.dp).testTag("feedback-address"), size = 16.sp, weight = FontWeight.Medium)
            PrimaryButton(stringResource(R.string.feedback_copy), onCopy, Modifier.padding(bottom = 10.dp).testTag("feedback-copy"))
            OutlineButton(stringResource(R.string.close), onDismiss, Modifier.padding(bottom = 10.dp).fillMaxWidth().testTag("feedback-close"))
        }
    }
}

/** Asked when the history is turned off: clear what is there? */
@Composable
fun HistoryOffDialog(onClear: () -> Unit, onKeep: () -> Unit) {
    Dialog(onDismissRequest = onKeep, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(stringResource(R.string.history_off_question), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(stringResource(R.string.history_off_text), Modifier.padding(top = 8.dp, bottom = 22.dp), color = Colors.Body)
            PrimaryButton(stringResource(R.string.history_delete), onClear, Modifier.padding(bottom = 10.dp).testTag("history-off-clear"))
            OutlineButton(stringResource(R.string.history_off_keep), onKeep, Modifier.fillMaxWidth().testTag("history-off-keep"))
        }
    }
}

// ---- Lisensi -----------------------------------------------------------

/** The packages, with a search. [packages] is null until the index is read. */
@Composable
fun LicensesScreen(
    packages: List<LicencePackage>?,
    query: String,
    onQuery: (String) -> Unit,
    onOpen: (LicencePackage) -> Unit,
    onBack: () -> Unit,
    state: LazyListState = rememberLazyListState(),
) {
    val shown = remember(packages, query) { matchingPackages(packages.orEmpty(), query) }
    val hint = stringResource(R.string.licenses_search)
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            SubHeader(stringResource(R.string.licenses_title), onBack)
            Box(
                Modifier.padding(horizontal = 20.dp).fillMaxWidth().heightIn(min = 54.dp).background(Colors.Panel).border(1.dp, Colors.Gray)
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                BasicTextField(
                    query,
                    onQuery,
                    Modifier.fillMaxWidth().testTag("licence-search").semantics { contentDescription = hint },
                    textStyle = TextStyle(fontFamily = Mono, fontSize = 15.sp, color = Colors.Text),
                    cursorBrush = SolidColor(Colors.Gold),
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    decorationBox = { inner ->
                        if (query.isEmpty()) T(hint, color = Colors.Gray)
                        inner()
                    },
                )
            }
            // A gap, so that a row is not cut right at the border of the box.
            Box(Modifier.height(12.dp))
            if (packages != null && shown.isEmpty()) {
                T(stringResource(R.string.licenses_none), Modifier.padding(20.dp).testTag("licence-none"), color = Colors.Body)
            }
            LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp).testTag("licenses"), state = state) {
                items(shown) { p -> LicenceRow(p, onOpen) }
            }
        }
    }
}

@Composable
private fun LicenceRow(p: LicencePackage, onOpen: (LicencePackage) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("licence-row").focusRing().clickable(role = Role.Button) { onOpen(p) }
            .padding(horizontal = 4.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            T(p.name, size = 16.sp, weight = FontWeight.Medium)
            T(listOf(p.version, p.license).filter { it.isNotEmpty() }.joinToString("  "), size = 12.sp, color = Colors.Body)
        }
        T(">", color = Colors.Gray, size = 16.sp)
    }
    Box(Modifier.fillMaxWidth().height(1.dp).background(Colors.Line))
}

/** The licence text of one package. [lines] are the lines of its file, null until it is read; only this one text is in memory. */
@Composable
fun LicenceTextScreen(p: LicencePackage, lines: List<String>?, onBack: () -> Unit) {
    // The lines of a paragraph as one, so that the screen wraps them once, not twice.
    val shown = remember(lines) { joinParagraphs(lines.orEmpty()) }
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            SubHeader(stringResource(R.string.licenses_title), onBack)
            LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp).testTag("licence-text")) {
                item {
                    Column(Modifier.padding(bottom = 12.dp)) {
                        T(listOf(p.name, p.version).filter { it.isNotEmpty() }.joinToString(" "), Modifier.testTag("licence-name"), size = 18.sp, weight = FontWeight.Bold)
                        T(p.license, size = 14.sp, color = Colors.Gold)
                        if (p.repository.isNotEmpty()) T(p.repository, size = 12.sp, color = Colors.Body)
                        if (p.text.isEmpty()) T(stringResource(R.string.licenses_no_file), Modifier.padding(top = 12.dp).testTag("licence-no-file"), color = Colors.Body)
                    }
                }
                items(shown) { line ->
                    T(line.ifEmpty { " " }, Modifier.testTag("licence-line"), size = 11.sp, color = Colors.Body, lineHeight = 1.4f)
                }
            }
        }
    }
}

// ---- Riwayat -----------------------------------------------------------

@Composable
private fun outcomeText(o: Outcome) = stringResource(
    when (o) {
        Outcome.Done -> R.string.outcome_done
        Outcome.Cancelled -> R.string.outcome_cancelled
        Outcome.Failed -> R.string.outcome_failed
    },
)

@Composable
fun HistoryScreen(
    entries: List<HistoryEntry>,
    onBack: () -> Unit,
    onOpen: (HistoryEntry) -> Unit,
    onDelete: (HistoryEntry) -> Unit,
    onClearAll: () -> Unit,
) {
    Frame(
        header = { SubHeader(stringResource(R.string.history_title), onBack) },
        footer = if (entries.isEmpty()) null else {
            { OutlineButton(stringResource(R.string.history_clear_all), onClearAll, Modifier.fillMaxWidth().testTag("history-clear-all"), color = Colors.Orange) }
        },
        center = entries.isEmpty(),
    ) {
        if (entries.isEmpty()) {
            T(stringResource(R.string.history_empty), Modifier.fillMaxWidth().testTag("history-empty"), align = TextAlign.Center, color = Colors.Body)
        } else {
            T(stringResource(R.string.history_note), Modifier.padding(bottom = 12.dp).testTag("history-note"), size = 12.sp, color = Colors.Body)
            for (entry in entries) HistoryRow(entry, onOpen, onDelete)
        }
    }
}

@Composable
private fun HistoryRow(entry: HistoryEntry, onOpen: (HistoryEntry) -> Unit, onDelete: (HistoryEntry) -> Unit) {
    val what = when {
        entry.text -> stringResource(R.string.one_text)
        else -> {
            val shown = entry.names.take(2).joinToString(", ") { Format.safe(it) }
            val more = entry.names.size - 2
            if (more > 0) shown + " " + stringResource(R.string.history_more, more) else shown
        }
    }
    val date = remember(entry.at) { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(entry.at)) }
    val meta = buildString {
        if (!entry.text) append(pluralStringResource(R.plurals.files, entry.files.coerceAtLeast(1), entry.files)).append("  ")
        append(Format.bytes(entry.bytes)).append("  ").append(date)
    }
    val direction = stringResource(if (entry.sent) R.string.history_sent else R.string.history_received)
    val openable = !entry.sent && entry.outcome == Outcome.Done && entry.paths.isNotEmpty()
    val deleteLabel = stringResource(R.string.history_delete)
    Row(
        Modifier.fillMaxWidth().padding(bottom = 10.dp).background(Colors.Panel).border(1.dp, Colors.Dash).testTag("history-entry"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f).heightIn(min = 64.dp).focusRing()
                .then(if (openable) Modifier.clickable(role = Role.Button) { onOpen(entry) } else Modifier)
                .padding(start = 12.dp, top = 10.dp, bottom = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            PixelIcon(if (entry.sent) Icons.up else Icons.down, Colors.Gold, 16.dp, Modifier.semantics { contentDescription = direction })
            Column(Modifier.weight(1f)) {
                T(what, size = 15.sp, weight = FontWeight.Bold, maxLines = 2)
                T(meta, size = 12.sp, color = Colors.Body)
                T(
                    outcomeText(entry.outcome),
                    size = 12.sp,
                    weight = FontWeight.Bold,
                    color = when (entry.outcome) {
                        Outcome.Done -> Colors.Green
                        Outcome.Cancelled -> Colors.Gold
                        Outcome.Failed -> Colors.Orange
                    },
                )
            }
        }
        Box(
            Modifier.size(52.dp).testTag("history-delete").focusRing().clickable(role = Role.Button) { onDelete(entry) }
                .semantics { contentDescription = deleteLabel },
            contentAlignment = Alignment.Center,
        ) { Sprite(R.drawable.sprite_x_white, 16.dp, 16.dp) }
    }
}

@Composable
fun ClearHistoryDialog(onClear: () -> Unit, onKeep: () -> Unit) {
    Dialog(onDismissRequest = onKeep, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(stringResource(R.string.history_clear_question), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(stringResource(R.string.history_clear_text), Modifier.padding(top = 8.dp, bottom = 22.dp), color = Colors.Body)
            PrimaryButton(stringResource(R.string.history_clear_all), onClear, Modifier.padding(bottom = 10.dp).testTag("history-confirm-clear"))
            OutlineButton(stringResource(R.string.cancel), onKeep, Modifier.fillMaxWidth().testTag("history-keep"))
        }
    }
}
