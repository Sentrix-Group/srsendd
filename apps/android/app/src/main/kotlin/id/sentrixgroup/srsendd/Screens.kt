package id.sentrixgroup.srsendd

import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import kotlin.math.floor
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// ---- Frame -------------------------------------------------------------

/** One screen: a header, a body that scrolls, and a footer that stays. */
@Composable
fun Frame(
    header: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    footer: (@Composable ColumnScope.() -> Unit)? = null,
    tabs: (@Composable () -> Unit)? = null,
    center: Boolean = false,
    body: @Composable ColumnScope.() -> Unit,
) {
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            header()
            // The footer is measured first: on a small screen it scrolls and the body gives way.
            Column(Modifier.weight(1f).fillMaxWidth()) {
                Column(
                    Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
                    verticalArrangement = if (center) Arrangement.Center else Arrangement.Top,
                    content = body,
                )
                if (footer != null) {
                    Column(
                        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 16.dp),
                        content = footer,
                    )
                }
            }
            tabs?.invoke()
        }
    }
}

@Composable
fun RootHeader(title: String? = null, onHistory: (() -> Unit)? = null) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(start = 20.dp, end = if (onHistory != null) 8.dp else 20.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Sprite(R.drawable.sprite_logo, 25.dp, 25.dp)
        T(title ?: stringResource(R.string.app_name), Modifier.weight(1f).semantics { heading() }, size = 20.sp, weight = FontWeight.ExtraBold)
        if (onHistory != null) {
            val label = stringResource(R.string.history_open)
            Box(
                Modifier.size(48.dp).testTag("history-button").focusRing().clickable(role = Role.Button, onClick = onHistory)
                    .semantics { contentDescription = label },
                contentAlignment = Alignment.Center,
            ) { PixelIcon(Icons.clock, Colors.Text, 24.dp) }
        }
    }
}

@Composable
fun SubHeader(title: String, onBack: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(start = 8.dp, end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val back = stringResource(R.string.back)
        Box(
            Modifier.size(48.dp).focusRing().clickable(role = Role.Button, onClick = onBack).semantics { contentDescription = back },
            contentAlignment = Alignment.Center,
        ) { Sprite(R.drawable.sprite_back, 22.dp, 18.dp) }
        T(title, Modifier.semantics { heading() }, size = 18.sp, weight = FontWeight.Bold, maxLines = 2)
    }
}

enum class Tab { Send, Receive, Settings }

@Composable
fun Tabs(active: Tab, onSelect: (Tab) -> Unit) {
    val label = stringResource(R.string.main_navigation)
    // The labels grow with the text size setting, but only up to 1.2 times: three
    // tabs share the width, and a bar that overflows cannot be used at all.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, minOf(density.fontScale, 1.2f))) {
        Row(
            Modifier.fillMaxWidth().background(Colors.Panel).border(BorderStroke(1.dp, Colors.Dash)).padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 12.dp)
                .semantics { contentDescription = label },
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for ((tab, icon, text) in listOf(
                Triple(Tab.Send, Icons.up, stringResource(R.string.tab_send)),
                Triple(Tab.Receive, Icons.down, stringResource(R.string.tab_receive)),
                Triple(Tab.Settings, Icons.gear, stringResource(R.string.tab_settings)),
            )) {
                val on = tab == active
                Column(
                    Modifier.weight(1f).heightIn(min = 56.dp).testTag("tab-" + tab.name.lowercase())
                        .background(if (on) Colors.Gold else Color.Transparent)
                        .border(1.dp, if (on) Colors.Gold else Colors.Gray)
                        .focusRing()
                        .clickable(role = Role.Tab, onClick = { onSelect(tab) })
                        .semantics { selected = on }
                        .padding(vertical = 6.dp, horizontal = 2.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
                ) {
                    PixelIcon(icon, if (on) Colors.Bg else Colors.Text, 16.dp)
                    T(text, size = 11.sp, weight = FontWeight.Bold, color = if (on) Colors.Bg else Colors.Text, maxLines = 1, align = TextAlign.Center)
                }
            }
        }
    }
}

// ---- Illustrations -----------------------------------------------------

/** Where the left edge of the big parcel is, in dp, on a picture [width] dp wide: between the two phones, in the centre at 0.5. */
fun driftLeft(width: Float, lap: Float): Float = 46f + (width - 162f).coerceAtLeast(0f) * lap

/**
 * Two phones with a dotted path and a parcel on it. [moving] is the look of a
 * running transfer. [drifting] is for the home screen: the big parcel goes
 * slowly along the line, with no hop.
 */
@Composable
fun Courier(modifier: Modifier = Modifier, moving: Boolean, drifting: Boolean = false) {
    val lap = if (moving) tripPosition() else 0.5f
    BoxWithConstraints(modifier.fillMaxWidth().height(84.dp)) {
        val w = maxWidth
        Sprite(R.drawable.sprite_phone, 42.dp, 78.dp, Modifier.align(Alignment.TopStart).offset(y = 6.dp))
        Sprite(R.drawable.sprite_phone, 42.dp, 78.dp, Modifier.align(Alignment.TopEnd).offset(y = 6.dp))
        DottedLine(Modifier.padding(start = 62.dp, end = 62.dp).fillMaxWidth().offset(y = 44.dp))
        val span = (w - 42.dp - 56.dp - 8.dp).coerceAtLeast(0.dp)
        val x = 46.dp + span * lap - 4.dp
        val y = if (moving) 28.dp - (kotlin.math.sin(lap * Math.PI) * 22).toFloat().dp else 20.dp
        if (moving) {
            Sprite(R.drawable.sprite_parcel, 56.dp, 40.dp, Modifier.offset(x, y))
        } else if (drifting && !reducedMotion()) {
            // Read where the layout is placed, not where it is composed: the screen is not built again for every frame.
            val trip = driftPosition()
            Sprite(
                R.drawable.sprite_parcel,
                70.dp,
                50.dp,
                Modifier.offset { IntOffset(driftLeft(w.value, trip.value).dp.roundToPx(), 20.dp.roundToPx()) },
            )
        } else {
            Sprite(R.drawable.sprite_parcel, 70.dp, 50.dp, Modifier.align(Alignment.TopCenter).offset(y = 20.dp))
        }
    }
}

// ---- Home, check, text -------------------------------------------------

@Composable
fun HomeScreen(
    onFiles: () -> Unit,
    onPhotos: () -> Unit,
    onFolder: () -> Unit,
    onText: () -> Unit,
    onTab: (Tab) -> Unit,
    onHistory: () -> Unit = {},
    onCamera: () -> Unit = {},
    onApps: (() -> Unit)? = null,
    update: String? = null,
    onUpdate: () -> Unit = {},
) {
    Frame(
        header = { RootHeader(onHistory = onHistory) },
        center = true,
        tabs = { Tabs(Tab.Send, onTab) },
        footer = {
            PrimaryButton(stringResource(R.string.pick_files), onFiles)
            Spacer(Modifier.height(12.dp))
            ChoiceRow(Icons.photo, stringResource(R.string.photos_videos), onPhotos)
            ChoiceRow(Icons.camera, stringResource(R.string.camera), onCamera, Modifier.testTag("choice-camera"))
            ChoiceRow(Icons.folder, stringResource(R.string.folder), onFolder)
            if (onApps != null) ChoiceRow(Icons.apps, stringResource(R.string.apps), onApps, Modifier.testTag("choice-apps"))
            ChoiceRow(Icons.text, stringResource(R.string.text), onText, Modifier.testTag("choice-text"))
        },
    ) {
        Box(Modifier.padding(bottom = 28.dp)) { Courier(moving = false, drifting = true) }
        TitleWithCursor(stringResource(R.string.home_title))
        Spacer(Modifier.height(10.dp))
        if (update == null) {
            T(stringResource(R.string.home_text), color = Colors.Body)
        } else {
            // A newer version is out: one line that opens Settings, where the Update button is.
            // It stands in place of the text, so that it is on the screen without scrolling.
            T(
                stringResource(R.string.updates_out, update),
                Modifier.heightIn(min = 48.dp).focusRing().clickable(role = Role.Button, onClick = onUpdate).testTag("home-update").padding(vertical = 12.dp),
                color = Colors.Gold,
            )
        }
    }
}

/** Where the left edge of the parcel is, in dp, on a picture [width] dp wide: from the left edge until it is behind the phone. */
fun arriveLeft(width: Float, lap: Float): Float = (((width - 63f) / 2f).coerceAtLeast(0f) + 6f) * lap

/** One phone with a dotted path from the left, and a parcel that goes along it into the phone. */
@Composable
fun Arrival(modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier.fillMaxWidth().height(117.dp)) {
        val w = maxWidth
        val phoneLeft = ((w - 63.dp) / 2).coerceAtLeast(0.dp)
        DottedLine(Modifier.width((phoneLeft - 8.dp).coerceAtLeast(0.dp)).offset(y = 55.dp))
        // Cut a little inside the phone: the parcel slides in and is gone.
        Box(Modifier.width(phoneLeft + 6.dp).height(117.dp).clipToBounds()) {
            if (reducedMotion()) {
                Sprite(R.drawable.sprite_parcel, 70.dp, 50.dp, Modifier.offset(x = arriveLeft(w.value, 0.35f).dp, y = 34.dp))
            } else {
                // Read where the layout is placed, not where it is composed: the screen is not built again for every frame.
                val trip = driftPosition()
                Sprite(
                    R.drawable.sprite_parcel,
                    70.dp,
                    50.dp,
                    Modifier.offset { IntOffset(arriveLeft(w.value, trip.value).dp.roundToPx(), 34.dp.roundToPx()) },
                )
            }
        }
        Sprite(R.drawable.sprite_phone, 63.dp, 117.dp, Modifier.align(Alignment.TopCenter))
    }
}

/** The Receive tab: nothing is on yet, the person chooses to scan or to paste. */
@Composable
fun ReceiveScreen(
    onScan: () -> Unit,
    onPaste: () -> Unit,
    onTab: (Tab) -> Unit,
    onHistory: () -> Unit = {},
    visibleAs: String? = null,
    onNoWifi: () -> Unit = {},
    /** Devices asked and did not go on, with a code shown or not: for a while a sender nearby gets no new one. */
    quiet: Boolean = false,
) {
    Frame(
        header = { RootHeader(onHistory = onHistory) },
        center = true,
        tabs = { Tabs(Tab.Receive, onTab) },
        footer = {
            // Senders on the same network see this device while the page is open.
            if (visibleAs != null) {
                T(
                    stringResource(R.string.visible_as, visibleAs),
                    Modifier.fillMaxWidth().padding(bottom = 14.dp).testTag("visible-as"),
                    color = Colors.Body,
                    align = TextAlign.Center,
                )
            }
            if (quiet) {
                T(
                    stringResource(R.string.near_quiet),
                    Modifier.fillMaxWidth().padding(bottom = 14.dp).testTag("near-quiet"),
                    color = Colors.Gold,
                    align = TextAlign.Center,
                )
            }
            PrimaryButton(stringResource(R.string.scan_qr), onScan, Modifier.testTag("receive-scan"))
            Spacer(Modifier.height(12.dp))
            ChoiceRow(Icons.text, stringResource(R.string.paste_link), onPaste, Modifier.testTag("receive-paste"))
            ChoiceRow(Icons.wifi, stringResource(R.string.no_wifi), onNoWifi, Modifier.testTag("no-wifi"))
        },
    ) {
        Box(Modifier.padding(bottom = 28.dp)) { Arrival() }
        TitleWithCursor(stringResource(R.string.receive_files))
        Spacer(Modifier.height(10.dp))
        T(stringResource(R.string.receive_text), color = Colors.Body)
    }
}

@Composable
private fun ChoiceRow(icon: List<String>, label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp).focusRing().clickable(role = Role.Button, onClick = onClick)
            .drawBottomLine().padding(horizontal = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PixelIcon(icon, Colors.Gold)
        T(label, Modifier.weight(1f), size = 16.sp, weight = FontWeight.Medium)
        T(">", color = Colors.Gray, size = 16.sp)
    }
}

private fun Modifier.drawBottomLine(): Modifier = this.drawBehind {
    drawRect(Colors.Line, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx()))
}

@Composable
fun whatText(files: Long, text: Boolean): String =
    if (text) stringResource(R.string.one_text) else pluralStringResource(R.plurals.files, files.toInt().coerceAtLeast(1), files.toInt())

/** The rows are made only while they are on the screen, so a list of hundreds stays light. */
@Composable
fun CheckScreen(
    picks: List<Pick>,
    reading: Boolean,
    onBack: () -> Unit,
    onRemove: (Int) -> Unit,
    onAdd: () -> Unit,
    onGo: () -> Unit,
    onOpen: (Pick) -> Unit = {},
    onCamera: () -> Unit = {},
    onApp: (() -> Unit)? = null,
    preparing: Boolean = false,
    /** Not 0: the photo picker gave back as many as it lets a person pick at once, this many. */
    pickedMost: Int = 0,
) {
    val files = picks.sumOf { it.files }.toLong()
    val bytes = picks.sumOf { it.bytes }
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            SubHeader(stringResource(R.string.check_title), onBack)
            Column(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp)) {
                Panel(Modifier.weight(1f, fill = false)) {
                    LazyColumn(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 10.dp, bottom = 6.dp).testTag("check-list")) {
                        itemsIndexed(picks) { i, pick -> CheckRow(pick, { onOpen(pick) }, { onRemove(i) }) }
                        if (reading) {
                            item { T(
                                    stringResource(if (preparing) R.string.preparing_app else R.string.loading),
                                    Modifier.padding(vertical = 14.dp).testTag("check-reading"),
                                    color = Colors.Body,
                                    size = 14.sp,
                                ) }
                        }
                        if (pickedMost > 0) {
                            item { T(stringResource(R.string.pick_limit, pickedMost), Modifier.padding(top = 12.dp).testTag("pick-limit"), color = Colors.Body, size = 13.sp) }
                        }
                        item {
                            T(
                                stringResource(R.string.add_file),
                                Modifier.fillMaxWidth().heightIn(min = 54.dp).testTag("check-add").focusRing().clickable(role = Role.Button, onClick = onAdd)
                                    .padding(top = 15.dp),
                                weight = FontWeight.Bold,
                                color = Colors.Gold,
                            )
                        }
                        item {
                            T(
                                stringResource(R.string.add_camera),
                                Modifier.fillMaxWidth().heightIn(min = 54.dp).testTag("check-camera").focusRing().clickable(role = Role.Button, onClick = onCamera)
                                    .padding(top = 15.dp),
                                weight = FontWeight.Bold,
                                color = Colors.Gold,
                            )
                        }
                        if (onApp != null) item {
                            T(
                                stringResource(R.string.add_app_row),
                                Modifier.fillMaxWidth().heightIn(min = 54.dp).testTag("check-app").focusRing().clickable(role = Role.Button, onClick = onApp)
                                    .padding(top = 15.dp),
                                weight = FontWeight.Bold,
                                color = Colors.Gold,
                            )
                        }
                    }
                }
            }
            Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 16.dp)) {
                Row(Modifier.fillMaxWidth().padding(bottom = 14.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                    T(stringResource(R.string.total), color = Colors.Body)
                    T(whatText(files, false) + ", " + Format.bytes(bytes), weight = FontWeight.Bold)
                }
                PrimaryButton(stringResource(R.string.choose_receiver), onGo, Modifier.testTag("check-go"))
            }
        }
    }
}

/** A file row opens the file or its preview on a tap; a folder row does nothing. The remove button is a target of its own. */
@Composable
private fun CheckRow(pick: Pick, onOpen: () -> Unit, onRemove: () -> Unit) {
    val item = if (pick.folder) null else pick.items.singleOrNull()
    val kind = item?.let { kindOf(it.mime, it.path) }
    val open = if (item == null) {
        Modifier
    } else {
        // A photo or a video opens as a preview in the app, every other file in the phone's app for it.
        val label = stringResource(if (previewable(pick)) R.string.open_preview else R.string.open_file)
        Modifier.focusRing().clickable(onClickLabel = label, role = Role.Button, onClick = onOpen)
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 58.dp).drawBottomLine().testTag("check-row").then(open),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Thumb(item?.uri, kind)
        Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
            T(Format.safe(pick.label), size = 14.sp)
            T(
                if (pick.folder) whatText(pick.files.toLong(), false) + ", " + Format.bytes(pick.bytes) else Format.bytes(pick.bytes),
                size = 13.sp,
                color = Colors.Body,
            )
        }
        val remove = stringResource(R.string.remove_item, Format.safe(pick.label))
        Box(
            Modifier.size(48.dp).testTag("check-remove").focusRing().clickable(role = Role.Button, onClick = onRemove).semantics { contentDescription = remove },
            contentAlignment = Alignment.Center,
        ) { Sprite(R.drawable.sprite_x_white, 16.dp, 16.dp) }
    }
}

internal fun iconOf(kind: Kind?): List<String> = when (kind) {
    null -> Icons.folder
    Kind.Photo -> Icons.photo
    Kind.Video -> Icons.video
    Kind.Audio -> Icons.audio
    Kind.Pdf -> Icons.pdf
    Kind.Document -> Icons.document
    Kind.Archive -> Icons.archive
    Kind.Other -> Icons.file
}

/**
 * The small picture of a photo or a video, with a play mark on a video; the
 * icon of the kind for everything else and until the picture is there. The
 * load belongs to the row: when the row leaves the screen it is cancelled.
 */
@Composable
private fun Thumb(uri: Uri?, kind: Kind?) {
    var picture by remember(uri) { mutableStateOf<ImageBitmap?>(null) }
    if (uri != null && (kind == Kind.Photo || kind == Kind.Video)) {
        val context = LocalContext.current
        val px = with(LocalDensity.current) { 40.dp.roundToPx() }
        LaunchedEffect(uri, px) { picture = Thumbs.load(context, uri, px)?.asImageBitmap() }
    }
    Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
        val shown = picture
        if (shown == null) {
            PixelIcon(iconOf(kind), Colors.Gold, modifier = Modifier.testTag("check-icon"))
        } else {
            Image(shown, null, Modifier.fillMaxSize().testTag("check-thumb"), contentScale = ContentScale.Crop)
            if (kind == Kind.Video) {
                Box(Modifier.size(20.dp).background(Colors.Bg.copy(alpha = 0.75f)), contentAlignment = Alignment.Center) {
                    PixelIcon(Icons.play, Colors.Text, 12.dp)
                }
            }
        }
    }
}

@Composable
fun TextScreen(onBack: () -> Unit, onGo: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    Frame(
        header = { SubHeader(stringResource(R.string.text_title), onBack) },
        footer = { PrimaryButton(stringResource(R.string.make_link), { onGo(text) }, Modifier.testTag("make-link")) },
    ) {
        T(stringResource(R.string.text_label), weight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        BasicTextField(
            text,
            { text = it },
            Modifier.fillMaxWidth().heightIn(min = 260.dp).background(Colors.Panel).border(1.dp, Colors.Gray).padding(14.dp)
                .testTag("text-input"),
            textStyle = TextStyle(fontFamily = Mono, fontSize = 15.sp, lineHeight = 24.sp, color = Colors.Text),
            cursorBrush = SolidColor(Colors.Gold),
        )
    }
}

// ---- Waiting -----------------------------------------------------------

@Composable
fun WaitingScreen(
    what: String,
    size: String,
    link: String?,
    copied: Boolean,
    onBack: () -> Unit,
    onCopy: () -> Unit,
    onShare: () -> Unit,
    otherTried: Int = 0,
    onFree: (() -> Unit)? = null,
    /** The link was copied or shared: say to come back, because some phones pause an app that is not on the screen. */
    linkOut: Boolean = false,
) {
    Frame(
        header = { SubHeader(stringResource(R.string.waiting_title), onBack) },
        footer = {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlineButton(
                    if (copied) stringResource(R.string.copied) else stringResource(R.string.copy_link),
                    onCopy,
                    Modifier.weight(1f).testTag("copy-link"),
                )
                PrimaryButton(stringResource(R.string.share), onShare, Modifier.weight(1f), height = 54.dp, size = 15.sp)
            }
            if (onFree != null) {
                OutlineButton(stringResource(R.string.free_for_other), onFree, Modifier.fillMaxWidth().padding(top = 12.dp).testTag("free"))
            }
            T(
                stringResource(if (linkOut) R.string.come_back else R.string.keep_open),
                Modifier.fillMaxWidth().padding(top = 16.dp).testTag("keep-open"),
                color = if (linkOut) Colors.Text else Colors.Body,
                align = TextAlign.Center,
            )
        },
    ) {
        if (otherTried > 0) {
            T(
                stringResource(R.string.other_tried),
                Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("other-tried"),
                color = Colors.Orange,
                align = TextAlign.Center,
            )
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            T(what, weight = FontWeight.Bold)
            T(size, color = Colors.Body)
        }
        Spacer(Modifier.height(14.dp))
        Box(Modifier.align(Alignment.CenterHorizontally).padding(end = 6.dp, bottom = 6.dp)) {
            if (link != null) QrBox(link) else T(stringResource(R.string.preparing), Modifier.padding(60.dp), color = Colors.Body)
        }
        TitleWithCursor(stringResource(R.string.waiting), Modifier.align(Alignment.CenterHorizontally).padding(top = 22.dp), size = 19.sp)
        Spacer(Modifier.height(6.dp))
        T(stringResource(R.string.waiting_hint), Modifier.fillMaxWidth(), color = Colors.Body, align = TextAlign.Center)
        Row(
            Modifier.fillMaxWidth().padding(top = 20.dp).border(1.dp, Colors.Gray).background(Colors.Panel).padding(horizontal = 14.dp, vertical = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            PixelIcon(Icons.wifi, Colors.Gold)
            T(stringResource(R.string.faster_wifi), size = 14.sp, lineHeight = 1.5f)
        }
    }
}

/**
 * The sender chooses a receiver: one that shows itself on the same network, or
 * anybody, with the QR code and the link. Without [onQr] this is one more
 * receiver, which only comes from the list.
 */
@Composable
fun ChooseScreen(
    what: String,
    size: String,
    devices: List<Nearby.Device>,
    asked: Nearby.Device?,
    failed: Boolean,
    onPick: (Nearby.Device) -> Unit,
    onQr: (() -> Unit)?,
    onBack: () -> Unit,
    /** The ticket for the next device is there. Before that nothing can be handed over. */
    ready: Boolean = true,
    /** The receivers that are getting it now: their ids and their names. */
    busyIds: Set<String> = emptySet(),
    busyNames: Set<String> = emptySet(),
    onNoWifi: () -> Unit = {},
) {
    Frame(
        header = { SubHeader(stringResource(if (onQr == null) R.string.add_receiver else R.string.choose_title), onBack) },
        footer = {
            T(stringResource(R.string.not_listed), Modifier.fillMaxWidth().padding(bottom = 10.dp), color = Colors.Body, align = TextAlign.Center)
            if (onQr != null) OutlineButton(stringResource(R.string.show_qr), onQr, Modifier.fillMaxWidth().testTag("show-qr"))
            else T(stringResource(R.string.add_not_listed), Modifier.fillMaxWidth().testTag("add-not-listed"), color = Colors.Body, align = TextAlign.Center)
        },
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            T(what, weight = FontWeight.Bold)
            T(size, color = Colors.Body)
        }
        T(stringResource(R.string.nearby), Modifier.padding(top = 22.dp, bottom = 4.dp), color = Colors.Gold, weight = FontWeight.Bold)
        if (failed) T(stringResource(if (onQr == null) R.string.add_failed else R.string.near_failed), Modifier.padding(vertical = 8.dp).testTag("near-failed"), color = Colors.Body)
        for (device in devices) {
            val getting = device.id in busyIds
            Row(
                Modifier.fillMaxWidth().heightIn(min = 60.dp).testTag("near-device").focusRing()
                    .clickable(enabled = asked == null && ready && !getting, role = Role.Button) { onPick(device) }
                    .drawBottomLine().padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                PixelIcon(Icons.wifi, Colors.Gold)
                Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                    T(Format.safe(device.name), size = 16.sp, weight = FontWeight.Medium)
                    T(
                        stringResource(
                            when {
                                getting -> R.string.near_getting
                                asked?.id == device.id || !ready -> R.string.preparing
                                device.name in busyNames -> R.string.near_name_getting
                                else -> R.string.same_network
                            },
                        ),
                        Modifier.testTag("near-state"),
                        color = Colors.Body,
                        size = 13.sp,
                    )
                }
            }
        }
        T(stringResource(R.string.looking), Modifier.padding(top = 14.dp, bottom = 14.dp).testTag("near-looking"), color = Colors.Body)
        ChoiceRow(Icons.wifi, stringResource(R.string.no_wifi), onNoWifi, Modifier.testTag("no-wifi"))
    }
}

/**
 * How two phones without a shared Wi-Fi get one: the hotspot of either of them.
 * [visibleAs]: this is the receiver, and senders see it while the page is open.
 */
@Composable
fun NoWifiScreen(onHotspot: () -> Unit, onWifi: () -> Unit, onBack: () -> Unit, visibleAs: String? = null) {
    Frame(header = { SubHeader(stringResource(R.string.no_wifi), onBack) }) {
        T(stringResource(R.string.no_wifi_text), color = Colors.Body)
        Step(R.string.no_wifi_first, R.string.no_wifi_first_text)
        OutlineButton(stringResource(R.string.no_wifi_open_hotspot), onHotspot, Modifier.fillMaxWidth().testTag("open-hotspot"))
        Step(R.string.no_wifi_second, R.string.no_wifi_second_text)
        OutlineButton(stringResource(R.string.lost_open_wifi), onWifi, Modifier.fillMaxWidth().testTag("open-wifi"))
        Step(R.string.no_wifi_both, R.string.no_wifi_both_text)
        if (visibleAs != null) T(stringResource(R.string.visible_as, visibleAs), Modifier.testTag("visible-as"), color = Colors.Body)
        Step(R.string.no_wifi_notes, R.string.no_wifi_data)
        T(stringResource(R.string.no_wifi_missing), Modifier.padding(bottom = 10.dp), color = Colors.Body)
        T(stringResource(R.string.no_wifi_off), Modifier.padding(bottom = 10.dp).testTag("no-wifi-off"), color = Colors.Body)
    }
}

@Composable
private fun Step(title: Int, text: Int) {
    T(stringResource(title), Modifier.padding(top = 22.dp, bottom = 4.dp).semantics { heading() }, color = Colors.Gold, weight = FontWeight.Bold)
    T(stringResource(text), Modifier.padding(bottom = 10.dp), color = Colors.Body)
}

/**
 * The code both people compare. With [name] this is the sender, who answers;
 * the receiver only looks. After the answer the sender waits for the receiver.
 * A trusted device has no [code]; with [renamed], its stored name, the sender
 * is asked whether it may have another one now. [sameName]: a trusted device
 * has this name, and this one did not prove to be it.
 */
@Composable
fun CodeScreen(
    code: String?,
    name: String?,
    waiting: Boolean,
    onSame: () -> Unit,
    onDiffer: () -> Unit,
    onBack: () -> Unit,
    renamed: String? = null,
    sameName: Boolean = false,
) {
    Frame(
        header = { SubHeader(stringResource(R.string.nearby), onBack) },
        center = true,
        footer = if (name == null || waiting) {
            null
        } else {
            {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    OutlineButton(stringResource(if (renamed == null) R.string.different else R.string.cancel), onDiffer, Modifier.weight(1f).testTag("code-different"), height = 60.dp, size = 17.sp)
                    PrimaryButton(stringResource(if (renamed == null) R.string.same_send else R.string.tab_send), onSame, Modifier.weight(1f).testTag("code-same"))
                }
            }
        },
    ) {
        if (code != null) T(
            code,
            Modifier.fillMaxWidth().testTag("near-code"),
            size = 64.sp,
            weight = FontWeight.Bold,
            color = Colors.Gold,
            align = TextAlign.Center,
            letterSpacing = 8.sp,
        )
        T(
            when {
                name == null -> stringResource(R.string.compare_code)
                waiting -> stringResource(R.string.waiting)
                renamed != null -> stringResource(R.string.trusted_renamed, Format.safe(renamed), Format.safe(name))
                else -> stringResource(R.string.same_code_question, Format.safe(name))
            },
            Modifier.fillMaxWidth().padding(top = 18.dp).testTag("code-text"),
            size = 17.sp,
            align = TextAlign.Center,
        )
        if (sameName && !waiting) {
            T(
                stringResource(R.string.trust_name_note),
                Modifier.fillMaxWidth().padding(top = 18.dp).testTag("name-note"),
                color = Colors.Orange,
                align = TextAlign.Center,
            )
        }
    }
}

/** A QR code, drawn from its modules: dark on light, with a hard shadow. */
@Composable
fun QrBox(link: String) {
    val modules = remember(link) { QrCode.modules(link) }
    val description = stringResource(R.string.qr_description)
    BoxWithConstraints {
        val side = minOf(maxWidth - 72.dp, 246.dp).coerceAtLeast(120.dp)
        Box(
            Modifier.drawBehind { drawRect(Colors.GoldShadow, Offset(6.dp.toPx(), 6.dp.toPx()), size) }
                .background(Colors.Text)
                .padding(16.dp),
        ) {
            Canvas(Modifier.size(side).semantics { contentDescription = description }) {
                val n = modules.size
                val cell = floor(size.width / n)
                // A whole pixel: half a pixel would give every module a soft edge.
                val offset = floor((size.width - cell * n) / 2f)
                for (y in 0 until n) for (x in 0 until n) {
                    if (modules[y][x]) drawRect(Colors.Bg, Offset(offset + x * cell, offset + y * cell), Size(cell, cell))
                }
            }
        }
    }
}
