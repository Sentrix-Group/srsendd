package id.sentrixgroup.srsendd

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import kotlinx.coroutines.delay
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.unit.IntOffset
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.em
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import java.text.DateFormat
import java.util.Date

// ---- Receive: scan, or paste ------------------------------------------

/** What the line under the camera box says. */
enum class ScanNote { Hint, WrongCode, NoCodeInPicture }

/** The line under the camera box: the hint, or what was wrong with the last code or picture. */
class ScanNotes {
    var note by mutableStateOf(ScanNote.Hint)
        private set

    /** Rises each time a wrong code is seen, so that its two seconds start again. */
    var seen by mutableIntStateOf(0)
        private set

    fun wrongCode() {
        note = ScanNote.WrongCode
        seen++
    }

    fun noCodeInPicture() {
        note = ScanNote.NoCodeInPicture
    }

    fun clear() {
        note = ScanNote.Hint
    }
}

/** How high the camera box is, in px: what the page has left over the hint, and never under its smallest. */
fun scanBoxHeight(page: Int, hint: Int, smallest: Int): Int = maxOf(smallest, page - hint)

/** The camera, looking for the sender's code. Only this page turns the camera on. */
@Composable
fun ScanScreen(
    cameraAllowed: Boolean,
    onBack: () -> Unit,
    notes: ScanNotes = remember { ScanNotes() },
    onGallery: () -> Unit = {},
    onPaste: () -> Unit = {},
    camera: @Composable (Modifier) -> Unit,
) {
    // A wrong code is said for two seconds after it was last seen.
    LaunchedEffect(notes.seen) {
        if (notes.note == ScanNote.WrongCode) {
            delay(2000)
            if (notes.note == ScanNote.WrongCode) notes.clear()
        }
    }
    // Frame's body scrolls, so nothing in it can fill the height. This page lays itself out.
    FullWidth(Modifier.background(Colors.Bg)) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            SubHeader(stringResource(R.string.scan_qr), onBack)
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val page = constraints.maxHeight
                Layout(
                    modifier = Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
                    content = {
                        Box(
                            Modifier.fillMaxWidth().background(Colors.Camera).border(1.dp, Colors.Dash).clipToBounds().testTag("scan-box"),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (cameraAllowed) camera(Modifier.matchParentSize())
                            Box(Modifier.testTag("scan-frame")) { Sprite(R.drawable.sprite_scan_frame, 232.dp, 232.dp) }
                        }
                        val wrong = notes.note != ScanNote.Hint
                        T(
                            stringResource(
                                when (notes.note) {
                                    ScanNote.Hint -> R.string.scan_hint
                                    ScanNote.WrongCode -> R.string.scan_wrong_code
                                    ScanNote.NoCodeInPicture -> R.string.scan_no_code_in_picture
                                },
                            ),
                            Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp).testTag("scan-hint"),
                            weight = FontWeight.Medium,
                            color = if (wrong) Colors.Orange else Colors.Text,
                            align = TextAlign.Center,
                        )
                    },
                ) { measurables, constraints ->
                    // The hint first: the box takes what is left of the page, and the page scrolls when that is too little.
                    val loose = constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity)
                    val hint = measurables[1].measure(loose)
                    val inner = page - 16.dp.roundToPx()
                    val box = measurables[0].measure(Constraints.fixed(constraints.maxWidth, scanBoxHeight(inner, hint.height, 280.dp.roundToPx())))
                    layout(constraints.maxWidth, box.height + hint.height) {
                        box.place(0, 0)
                        hint.place(0, box.height)
                    }
                }
            }
            // Side by side, and under each other when the texts would not fit.
            BoxWithConstraints(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 16.dp)) {
                val gallery = stringResource(R.string.scan_gallery)
                val paste = stringResource(R.string.paste_link)
                if (maxWidth < 320.dp || LocalDensity.current.fontScale > 1.3f) {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlineButton(gallery, onGallery, Modifier.fillMaxWidth().testTag("scan-gallery"))
                        OutlineButton(paste, onPaste, Modifier.fillMaxWidth().testTag("scan-paste"))
                    }
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        OutlineButton(gallery, onGallery, Modifier.weight(1f).testTag("scan-gallery"))
                        OutlineButton(paste, onPaste, Modifier.weight(1f).testTag("scan-paste"))
                    }
                }
            }
        }
    }
}

/** A field for the link. [initial] is a link that arrived from outside. */
@Composable
fun PasteScreen(initial: String, badLink: Boolean, onBack: () -> Unit, onPasted: () -> Unit = {}, onOpen: (String) -> Unit) {
    val context = LocalContext.current
    // Kept when the screen turns, under a name of its own: the place in the tree changes with every link that arrives.
    var link by rememberSaveable(initial, key = "paste-link") { mutableStateOf(initial) }
    Frame(
        header = { SubHeader(stringResource(R.string.paste_link), onBack) },
        // The frame ends above the keyboard, so the button stays in reach.
        footer = { PrimaryButton(stringResource(R.string.open), { onOpen(link) }, Modifier.testTag("receive")) },
    ) {
        T(stringResource(R.string.paste_label), Modifier.padding(top = 10.dp, bottom = 8.dp), weight = FontWeight.Bold)
        Row(
            Modifier.fillMaxWidth().heightIn(min = 54.dp).background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicTextField(
                link,
                { link = it },
                Modifier.weight(1f).testTag("ticket-input"),
                textStyle = TextStyle(fontFamily = Mono, fontSize = 15.sp, color = Colors.Text),
                cursorBrush = SolidColor(Colors.Gold),
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { onOpen(link) }),
                decorationBox = { inner ->
                    if (link.isEmpty()) T(stringResource(R.string.link_hint), color = Colors.Gray)
                    inner()
                },
            )
            // The clipboard is read only on this tap. It fills the field and opens nothing.
            Box(
                Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp).testTag("paste-clipboard").focusRing()
                    .clickable(role = Role.Button) {
                        val clip = context.getSystemService(android.content.ClipboardManager::class.java).primaryClip
                        val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()?.trim().orEmpty()
                        if (text.isNotEmpty()) {
                            link = text
                            onPasted()
                        }
                    }
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.Center,
            ) {
                T(stringResource(R.string.paste), weight = FontWeight.Bold, color = Colors.Gold)
            }
        }
        if (badLink) {
            T(
                stringResource(R.string.bad_link_title) + ". " + stringResource(R.string.bad_link_text),
                Modifier.padding(top = 10.dp).testTag("bad-link"),
                color = Colors.Orange,
                size = 14.sp,
            )
        }
    }
}

// ---- Offer -------------------------------------------------------------

@Composable
fun OfferScreen(
    offer: Summary,
    folder: String,
    onDecline: () -> Unit,
    onAccept: () -> Unit,
    from: String? = null,
    code: String? = null,
    /** The ticket came from a trusted device; [from] is then the name that was stored. */
    trusted: Boolean = false,
    /** A trusted device has the name [from], and this one did not prove to be it. */
    sameName: Boolean = false,
) {
    val what = whatText(offer.files, offer.text)
    Frame(
        header = { SubHeader(stringResource(R.string.offer_title), onDecline) },
        footer = {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                OutlineButton(stringResource(R.string.decline), onDecline, Modifier.weight(1f).testTag("decline"), height = 60.dp, size = 17.sp)
                PrimaryButton(stringResource(R.string.accept), onAccept, Modifier.weight(1f).testTag("accept"))
            }
        },
    ) {
        // The parcel hops while the screen waits for an answer. With animations off it stands still.
        val hop = if (reducedMotion()) null else hopPosition()
        Sprite(
            R.drawable.sprite_parcel,
            84.dp,
            60.dp,
            Modifier.padding(top = 20.dp).align(Alignment.CenterHorizontally).testTag("offer-parcel")
                // Read where the layout is placed, not where it is composed: the screen is not built again for every frame.
                .offset { IntOffset(0, if (hop == null) 0 else -Motion.hopLift(hop.value).dp.roundToPx()) },
        )
        H1(
            stringResource(R.string.offer_question, what),
            Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 18.dp).testTag("offer"),
            align = TextAlign.Center,
        )
        // What the sender calls itself. Anybody can claim any name, so the note below stays.
        if (from != null) {
            T(
                stringResource(R.string.offer_from, Format.safe(from)),
                Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("offer-from"),
                weight = FontWeight.Bold,
                align = TextAlign.Center,
            )
        }
        // The code the two people compared, when the offer came from a device nearby.
        if (code != null) {
            T(
                stringResource(R.string.offer_code, code),
                Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("offer-code"),
                color = Colors.Gold,
                weight = FontWeight.Bold,
                align = TextAlign.Center,
            )
        }
        if (trusted) {
            T(
                stringResource(R.string.offer_trusted),
                Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("offer-trusted"),
                color = Colors.Gold,
                weight = FontWeight.Bold,
                align = TextAlign.Center,
            )
        }
        if (sameName) {
            T(
                stringResource(R.string.trust_name_note),
                Modifier.fillMaxWidth().padding(bottom = 12.dp).testTag("name-note"),
                color = Colors.Orange,
                align = TextAlign.Center,
            )
        }
        Panel {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                for (entry in offer.top) {
                    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        T(Format.safe(entry.name) + if (entry.folder) "/" else "", Modifier.weight(1f))
                        T(Format.bytes(entry.bytes), color = Colors.Body)
                    }
                }
                val shown = offer.top.sumOf { it.files }
                if (!offer.text && offer.files > shown) {
                    T(stringResource(R.string.more_items, (offer.files - shown).toInt()), Modifier.padding(vertical = 8.dp), color = Colors.Body)
                }
                Row(
                    Modifier.fillMaxWidth().padding(top = 6.dp).drawDashedTop().padding(top = 12.dp, bottom = 4.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    T(stringResource(R.string.total), weight = FontWeight.Bold)
                    T(Format.bytes(offer.bytes), weight = FontWeight.Bold)
                }
            }
        }
        T(
            stringResource(R.string.offer_note, folder),
            Modifier.fillMaxWidth().padding(top = 16.dp).testTag("offer-note"),
            color = Colors.Body,
            align = TextAlign.Center,
        )
    }
}

private fun Modifier.drawDashedTop(): Modifier = this.drawBehind {
    var x = 0f
    val on = 4.dp.toPx()
    while (x < size.width) {
        drawRect(Colors.Dash, Offset(x, 0f), Size(minOf(on, size.width - x), 1.dp.toPx()))
        x += on * 2
    }
}

// ---- Moving, lost ------------------------------------------------------

/** One line of the log: "> label   value". */
class Line(val label: String, val value: String, val color: Color)

/**
 * A label at the start and its value at the end of one line. A value that is
 * too long for that, like the name of a route in large text on a small
 * screen, goes on a line of its own under the label and wraps there, so
 * neither is cut off.
 */
@Composable
private fun LabelAndValue(modifier: Modifier, label: @Composable () -> Unit, value: @Composable () -> Unit) {
    Layout(
        content = {
            label()
            value()
        },
        modifier = modifier,
    ) { measurables, constraints ->
        val gap = 10.dp.roundToPx()
        val width = constraints.maxWidth
        val loose = Constraints(maxWidth = width)
        val wantLabel = measurables[0].maxIntrinsicWidth(Constraints.Infinity)
        val wantValue = measurables[1].maxIntrinsicWidth(Constraints.Infinity)
        // Side by side when the value fits whole and leaves the label its own width, or half the line if it is long.
        if (wantValue + gap + minOf(wantLabel, width / 2) <= width) {
            val v = measurables[1].measure(loose)
            val l = measurables[0].measure(Constraints(maxWidth = width - gap - v.width))
            layout(width, maxOf(l.height, v.height)) {
                l.placeRelative(0, 0)
                v.placeRelative(width - v.width, 0)
            }
        } else {
            val l = measurables[0].measure(loose)
            val v = measurables[1].measure(loose)
            layout(width, l.height + v.height) {
                l.placeRelative(0, 0)
                v.placeRelative(width - v.width, l.height)
            }
        }
    }
}

@Composable
private fun LogPanel(lines: List<Line>, minHeight: androidx.compose.ui.unit.Dp = 156.dp, modifier: Modifier = Modifier, dither: Boolean = true) {
    Panel(modifier, dither = dither) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp).heightIn(min = minHeight)) {
            for (line in lines) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    T(">", color = Colors.Gold, size = 14.sp, lineHeight = 26f / 14f)
                    if (line.value.isEmpty()) {
                        T(line.label, Modifier.weight(1f), size = 14.sp, lineHeight = 26f / 14f, maxLines = 4)
                    } else {
                        LabelAndValue(
                            Modifier.weight(1f),
                            label = { T(line.label, size = 14.sp, lineHeight = 26f / 14f, maxLines = 4) },
                            value = { T(line.value, size = 14.sp, weight = FontWeight.Bold, color = line.color, lineHeight = 26f / 14f) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun MovingScreen(
    title: String,
    percent: Int,
    speed: String?,
    left: String?,
    lines: List<Line>,
    onBack: () -> Unit,
    onCancel: () -> Unit,
    /** Set while a sender waits for the other device to accept: the line to show where the progress will be. */
    waiting: String? = null,
    /** A line under the progress, for two people who may sit next to each other on different networks. */
    hint: String? = null,
    /** Nobody tapped Receive for this one: the line that says so, with the stored name of the trusted device. */
    auto: String? = null,
    onFree: (() -> Unit)? = null,
    /** One more receiver nearby. Not with [onFree]: that is for the QR code and the link. */
    onAdd: (() -> Unit)? = null,
    /** The offer to trust the other device. The transfer goes on whatever happens to it. */
    trust: TrustOffer? = null,
    onTrustClose: () -> Unit = {},
) {
    Frame(
        header = { SubHeader(title, onBack) },
        footer = {
            T(
                stringResource(R.string.keep_open),
                Modifier.fillMaxWidth().padding(bottom = 14.dp),
                color = Colors.Body,
                align = TextAlign.Center,
            )
            if (onFree != null) {
                OutlineButton(stringResource(R.string.free_for_other), onFree, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("free"))
            }
            if (onAdd != null) {
                OutlineButton(stringResource(R.string.add_receiver), onAdd, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("add-receiver"))
            }
            OutlineButton(stringResource(R.string.cancel), onCancel, Modifier.fillMaxWidth().testTag("stop"))
        },
    ) {
        Courier(Modifier.padding(top = 14.dp, bottom = 22.dp), moving = waiting == null)
        if (waiting != null) {
            // No percent and no bar yet: "0%" would say that it had begun.
            T(waiting, Modifier.fillMaxWidth().padding(bottom = 22.dp).testTag("waiting-accept"), size = 20.sp, weight = FontWeight.Bold, lineHeight = 1.3f)
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.SpaceBetween) {
                T("$percent%", Modifier.testTag("progress"), size = 60.sp, weight = FontWeight.ExtraBold, lineHeight = 1f, letterSpacing = (-0.05).em)
                Column(horizontalAlignment = Alignment.End) {
                    if (speed != null) T(speed, lineHeight = 1.4f, align = TextAlign.End)
                    if (left != null) T(left, color = Colors.Body, lineHeight = 1.4f, align = TextAlign.End)
                }
            }
            Blocks(percent, 20.dp, Modifier.padding(top = 16.dp, bottom = 22.dp), label = stringResource(R.string.progress_description))
        }
        if (auto != null) {
            T(auto, Modifier.fillMaxWidth().padding(bottom = 18.dp).testTag("auto-from"), color = Colors.Gold, lineHeight = 1.4f)
        }
        if (hint != null) {
            T(hint, Modifier.fillMaxWidth().padding(bottom = 18.dp).testTag("nearby-hint"), color = Colors.Body, lineHeight = 1.4f)
        }
        if (trust != null) TrustPanel(trust, onTrustClose)
        LogPanel(lines)
    }
}

/** One receiver of a send to several, as its row says it. */
class Receiver(val session: Session, val name: String, val percent: Int?, val state: String, val color: Color, val active: Boolean, val done: Boolean)

/**
 * A send to several receivers: a row for each while something runs, and at the
 * end who has it and who has not.
 */
@Composable
fun GroupScreen(
    receivers: List<Receiver>,
    onBack: () -> Unit,
    /** Null at the limit: then a line says so. */
    onAdd: (() -> Unit)?,
    onStop: (Receiver) -> Unit,
    onStopAll: () -> Unit,
    onFinish: () -> Unit,
    hint: String? = null,
    trust: TrustOffer? = null,
    onTrustClose: () -> Unit = {},
) {
    val running = receivers.any { it.active }
    val have = receivers.count { it.done }
    Frame(
        header = { SubHeader(stringResource(if (running) R.string.sending else R.string.done_bar), onBack) },
        footer = {
            if (running) {
                T(stringResource(R.string.keep_open), Modifier.fillMaxWidth().padding(bottom = 14.dp), color = Colors.Body, align = TextAlign.Center)
                OutlineButton(stringResource(R.string.stop_all), onStopAll, Modifier.fillMaxWidth().testTag("stop-all"))
            } else {
                OutlineButton(stringResource(R.string.finish), onFinish, Modifier.fillMaxWidth().testTag("close"))
            }
        },
    ) {
        H1(stringResource(R.string.group_count, have, receivers.size), Modifier.padding(top = 8.dp, bottom = 10.dp).testTag("group-count"))
        if (hint != null) T(hint, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("nearby-hint"), color = Colors.Body, lineHeight = 1.4f)
        if (trust != null) TrustPanel(trust, onTrustClose)
        if (running) {
            for (r in receivers) ReceiverRow(r, onStop)
        } else {
            val (yes, no) = receivers.partition { it.done }
            for ((title, list) in listOf(R.string.group_have to yes, R.string.group_have_not to no)) {
                if (list.isEmpty()) continue
                T(stringResource(title), Modifier.padding(top = 12.dp, bottom = 4.dp).semantics { heading() }, color = Colors.Gold, weight = FontWeight.Bold)
                for (r in list) ReceiverRow(r, onStop)
            }
        }
        // In the part that scrolls: on a small screen the rows need the room.
        if (onAdd != null) {
            OutlineButton(stringResource(R.string.add_receiver), onAdd, Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 8.dp).testTag("add-receiver"))
        } else {
            T(stringResource(R.string.group_full, Transfers.MOST), Modifier.fillMaxWidth().padding(vertical = 18.dp).testTag("group-full"), color = Colors.Body)
        }
    }
}

@Composable
private fun ReceiverRow(r: Receiver, onStop: (Receiver) -> Unit) {
    val stop = stringResource(R.string.stop_receiver, r.name)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).testTag("receiver"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            LabelAndValue(
                Modifier,
                label = { T(r.name, Modifier.testTag("receiver-name"), size = 16.sp, weight = FontWeight.Medium) },
                value = { T(if (r.percent != null) "${r.percent}%" else "", Modifier.testTag("receiver-percent"), weight = FontWeight.Bold) },
            )
            T(r.state, Modifier.testTag("receiver-state"), color = r.color, size = 14.sp)
            if (r.percent != null) Blocks(r.percent, 8.dp, Modifier.padding(top = 6.dp), label = stringResource(R.string.progress_description))
        }
        if (r.active) {
            Box(
                Modifier.size(48.dp).testTag("receiver-stop").focusRing().clickable(role = Role.Button) { onStop(r) }.semantics { contentDescription = stop },
                contentAlignment = Alignment.Center,
            ) { Sprite(R.drawable.sprite_x_white, 16.dp, 16.dp) }
        }
    }
}

/** "Trust this device" inside the page of a transfer. It covers nothing, and leaving it alone stores nothing. */
@Composable
fun TrustPanel(offer: TrustOffer, onClose: () -> Unit) {
    val name = Format.safe(offer.name).ifEmpty { stringResource(R.string.trusted_no_name) }
    Panel(Modifier.padding(bottom = 18.dp).testTag("trust-panel"), dither = false) {
        Column(Modifier.padding(16.dp)) {
            when (offer.step) {
                TrustOffer.Step.Offer -> {
                    TrustText(stringResource(R.string.trust_question, name), stringResource(R.string.trust_text))
                    OutlineButton(stringResource(R.string.trust_this), { offer.trust() }, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("trust-yes"), color = Colors.Gold)
                    OutlineButton(stringResource(R.string.updates_no), onClose, Modifier.fillMaxWidth().testTag("trust-close"))
                }
                TrustOffer.Step.Compare -> {
                    TrustText(stringResource(R.string.trust_compare), stringResource(R.string.trust_compare_text, offer.code.orEmpty()))
                    OutlineButton(stringResource(R.string.trust_compare_yes), { offer.compared(true) }, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("trust-same"))
                    OutlineButton(stringResource(R.string.trust_compare_no), { offer.compared(false) }, Modifier.fillMaxWidth().testTag("trust-different"))
                }
                TrustOffer.Step.SameName -> {
                    val old = Trusted.named(offer.name)
                    val day = remember(old) { DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(old?.added ?: 0)) }
                    TrustText(stringResource(R.string.trust_same_name, name), stringResource(R.string.trust_same_name_text, day))
                    OutlineButton(stringResource(R.string.trust_replace), { offer.store(old?.id) }, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("trust-replace"), color = Colors.Gold)
                    if (Trusted.full) {
                        T(stringResource(R.string.trust_full, Trusted.LIMIT), Modifier.padding(bottom = 10.dp).testTag("trust-full"), color = Colors.Body)
                    } else {
                        OutlineButton(stringResource(R.string.trust_keep_both), { offer.store(null) }, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("trust-keep-both"))
                    }
                    OutlineButton(stringResource(R.string.updates_no), onClose, Modifier.fillMaxWidth().testTag("trust-close"))
                }
                TrustOffer.Step.Full -> TrustEnd(stringResource(R.string.trust_full, Trusted.LIMIT), "trust-full", onClose)
                TrustOffer.Step.Differed -> TrustEnd(stringResource(R.string.trust_differed), "trust-differed", onClose)
                TrustOffer.Step.Stored -> TrustEnd(stringResource(R.string.trust_stored, name), "trust-stored", onClose)
                TrustOffer.Step.NotStored -> TrustEnd(stringResource(R.string.trust_not_stored), "trust-not-stored", onClose)
            }
        }
    }
}

@Composable
private fun TrustText(title: String, text: String) {
    T(title, Modifier.padding(bottom = 6.dp).testTag("trust-title").semantics { heading() }, size = 17.sp, weight = FontWeight.Bold, lineHeight = 1.3f)
    T(text, Modifier.padding(bottom = 14.dp).testTag("trust-text"), color = Colors.Body)
}

/** The last word of the offer, and a button that takes it away. */
@Composable
private fun TrustEnd(text: String, tag: String, onClose: () -> Unit) {
    T(text, Modifier.padding(bottom = 14.dp).testTag(tag))
    OutlineButton(stringResource(R.string.close), onClose, Modifier.fillMaxWidth().testTag("trust-close"))
}

/** The receiver is looking for the sender and nothing has been offered yet: no percent, no speed. */
@Composable
fun ContactingScreen(onBack: () -> Unit, onCancel: () -> Unit) {
    var seconds by remember { mutableStateOf(0) }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        while (true) {
            kotlinx.coroutines.delay(1_000)
            seconds++
        }
    }
    val slow = seconds >= SLOW_CONTACT_SECONDS
    Frame(
        header = { SubHeader(stringResource(R.string.receive_title), onBack) },
        footer = { OutlineButton(stringResource(R.string.cancel), onCancel, Modifier.fillMaxWidth().testTag("stop")) },
    ) {
        Courier(Modifier.padding(top = 14.dp, bottom = 22.dp), moving = true)
        H1(stringResource(if (slow) R.string.contacting_slow_title else R.string.contacting_title), Modifier.padding(bottom = 8.dp).testTag("contacting-title"))
        T(stringResource(if (slow) R.string.contacting_slow_text else R.string.contacting_text), Modifier.testTag("contacting-text"), color = Colors.Body)
    }
}

/** After this long without an answer the screen says the sender may be done or closed. */
const val SLOW_CONTACT_SECONDS = 12

@Composable
fun LostScreen(
    percent: Int,
    attempt: Int,
    kind: Lost,
    taps: Int,
    onBack: () -> Unit,
    onAction: () -> Unit,
) {
    // Every tap shows something for a moment, also when the engine has nothing new to say.
    var answered by remember { mutableStateOf(false) }
    androidx.compose.runtime.LaunchedEffect(taps) {
        if (taps > 0) {
            answered = true
            kotlinx.coroutines.delay(3_000)
            answered = false
        }
    }
    val title = when (kind) {
        Lost.NoNetwork -> R.string.lost_title_no_network
        Lost.Looking -> R.string.lost_title_looking
        Lost.Reconnecting -> R.string.lost_title
        Lost.NoAnswer -> R.string.lost_title_no_answer
    }
    val text = when (kind) {
        Lost.NoNetwork -> R.string.lost_text_no_network
        Lost.Looking -> R.string.lost_text_looking
        Lost.Reconnecting -> R.string.lost_text
        Lost.NoAnswer -> R.string.lost_text_no_answer
    }
    val button = when (kind) {
        Lost.NoNetwork, Lost.Looking -> R.string.lost_open_wifi
        Lost.Reconnecting -> R.string.reconnect_now
        Lost.NoAnswer -> R.string.lost_try_again
    }
    Frame(
        header = { SubHeader(stringResource(R.string.lost_bar), onBack) },
        footer = { PrimaryButton(stringResource(button), onAction, Modifier.testTag("reconnect")) },
    ) {
        Box(Modifier.fillMaxWidth().height(84.dp)) {
            Sprite(R.drawable.sprite_phone, 42.dp, 78.dp, Modifier.align(Alignment.TopStart).padding(top = 6.dp))
            Sprite(R.drawable.sprite_phone, 42.dp, 78.dp, Modifier.align(Alignment.TopEnd).padding(top = 6.dp))
            DottedLine(Modifier.align(Alignment.TopStart).padding(start = 62.dp, top = 44.dp).width(66.dp))
            DottedLine(Modifier.align(Alignment.TopEnd).padding(end = 62.dp, top = 44.dp).width(66.dp))
            Sprite(R.drawable.sprite_x_orange, 40.dp, 40.dp, Modifier.align(Alignment.TopCenter).padding(top = 27.dp))
        }
        H1(stringResource(title), Modifier.padding(top = 26.dp, bottom = 8.dp).testTag("lost_title"))
        T(stringResource(text), color = Colors.Body)
        Blocks(percent, 20.dp, Modifier.padding(top = 24.dp, bottom = 12.dp), label = stringResource(R.string.progress_description))
        T(stringResource(R.string.stopped_at, percent))
        Box(Modifier.padding(top = 22.dp)) {
            val line = when {
                answered && (kind == Lost.NoNetwork || kind == Lost.Looking) -> stringResource(R.string.lost_opened_settings)
                answered -> stringResource(R.string.lost_trying_now)
                kind == Lost.NoNetwork -> stringResource(R.string.lost_waiting_network)
                kind == Lost.Looking -> stringResource(R.string.lost_looking)
                kind == Lost.NoAnswer -> stringResource(R.string.lost_no_answer_attempts, attempt)
                else -> stringResource(R.string.reconnecting, attempt)
            }
            LogPanel(
                listOf(Line(line, "", Colors.Text)),
                minHeight = 0.dp,
                // The design draws this one as a plain box.
                dither = false,
            )
        }
    }
}

// ---- Done --------------------------------------------------------------

@Composable
fun DoneScreen(
    received: Boolean,
    count: Int,
    facts: List<Pair<String, String>>,
    text: String?,
    canOpen: Boolean,
    onOpen: () -> Unit,
    onCopyText: () -> Unit,
    onFinish: () -> Unit,
    onOpened: () -> Unit = {},
    appFile: Boolean = false,
    files: List<Listed> = emptyList(),
    onOpenFile: ((Listed) -> Unit)? = null,
    unplaced: Int = 0,
    placing: Boolean = false,
    onPlaceAgain: () -> Unit = {},
    trust: TrustOffer? = null,
    onTrustClose: () -> Unit = {},
    onAdd: (() -> Unit)? = null,
) {
    Frame(
        header = { SubHeader(stringResource(R.string.done_bar), onFinish) },
        footer = {
            if (onAdd != null) OutlineButton(stringResource(R.string.add_receiver), onAdd, Modifier.fillMaxWidth().padding(bottom = 10.dp).testTag("add-receiver"))
            if (unplaced > 0) {
                PrimaryButton(stringResource(if (placing) R.string.preparing else R.string.try_again), onPlaceAgain, Modifier.padding(bottom = 10.dp).testTag("place-again"))
            }
            if (received && canOpen) {
                // Several files are in one folder, and that is what opens. So does an app: it is installed from there.
                if (appFile) T(stringResource(R.string.app_file_hint), Modifier.padding(bottom = 10.dp).testTag("app-file-hint"), color = Colors.Body)
                PrimaryButton(stringResource(if (count > 1 || appFile) R.string.open_folder else R.string.open_file), onOpen, Modifier.padding(bottom = 10.dp).testTag("open-file"))
            }
            if (text != null) OutlineButton(stringResource(R.string.copy_text), onCopyText, Modifier.fillMaxWidth().padding(bottom = 10.dp))
            OutlineButton(stringResource(R.string.finish), onFinish, Modifier.fillMaxWidth().testTag("close"))
        },
        center = true,
    ) {
        DonePicture(Modifier.align(Alignment.CenterHorizontally), onOpened)
        H1(
            when {
                received && text != null -> stringResource(R.string.done_text_received)
                received -> pluralStringResource(R.plurals.done_received, count.coerceAtLeast(1), count)
                else -> stringResource(R.string.done_sent)
            },
            Modifier.fillMaxWidth().padding(top = 28.dp, bottom = if (received && text != null) 22.dp else 8.dp).testTag("done"),
            align = TextAlign.Center,
        )
        // A received text has no second line: there is no file to be complete or damaged.
        if (!(received && text != null)) {
            T(
                stringResource(if (received) R.string.done_received_text else R.string.done_sent_text),
                Modifier.fillMaxWidth().padding(bottom = 22.dp).testTag("done-line"),
                color = Colors.Body,
                align = TextAlign.Center,
            )
        }
        if (unplaced > 0) {
            Panel(Modifier.padding(bottom = 16.dp)) {
                T(pluralStringResource(R.plurals.done_unplaced, unplaced, unplaced), Modifier.padding(16.dp).testTag("unplaced"))
            }
        }
        if (text != null) {
            Panel(Modifier.padding(bottom = 16.dp)) {
                T(Format.safe(text), Modifier.padding(16.dp).testTag("received-text"))
            }
        }
        if (trust != null) TrustPanel(trust, onTrustClose)
        Facts(facts)
        // Several files: each can be opened from here.
        if (received && count > 1) FileList(files, 0, onOpenFile)
    }
}

/** A panel of facts about a transfer: what each is, and its value. */
@Composable
fun Facts(facts: List<Pair<String, String>>) {
    Panel {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
            // With large text a long label leaves no room beside it: the value goes below.
            val roomy = LocalDensity.current.fontScale <= 1.3f
            for ((k, v) in facts) {
                if (roomy) {
                    Row(Modifier.fillMaxWidth().padding(vertical = 7.dp).testTag("fact"), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        T(k, color = Colors.Body)
                        T(v, Modifier.weight(1f), align = TextAlign.End)
                    }
                } else {
                    Column(Modifier.fillMaxWidth().padding(vertical = 7.dp).testTag("fact")) {
                        T(k, color = Colors.Body)
                        T(v)
                    }
                }
            }
        }
    }
}

/**
 * The picture of the Done screen. Once, in about a second: the closed parcel
 * shakes, the box opens and the check comes out from behind it, a little too
 * high, and settles. Not again after a rotation or when the app comes back.
 * With animations off it is the last frame at once. [onOpened] is called when
 * the open box is shown.
 */
@Composable
private fun DonePicture(modifier: Modifier, onOpened: () -> Unit) {
    val still = reducedMotion()
    var played by rememberSaveable { mutableStateOf(false) }
    val clock = remember { Animatable(if (played || still) Motion.DONE_MILLIS else 0f) }
    val opened by remember { derivedStateOf { clock.value >= Motion.OPEN_MILLIS } }
    val tell by rememberUpdatedState(onOpened)
    LaunchedEffect(Unit) {
        if (!played && !still) {
            // Set before it runs: a rotation in the middle shows the last frame, not a second round.
            played = true
            clock.animateTo(Motion.DONE_MILLIS, tween(Motion.DONE_MILLIS.toInt(), easing = LinearEasing))
        }
        played = true
    }
    LaunchedEffect(opened) { if (opened) tell() }
    Box(modifier.size(140.dp, 126.dp).testTag(if (opened) "done-open" else "done-closed")) {
        if (opened) {
            // Read where the layout is placed, not where it is composed. The check is drawn first: it is behind the box.
            Sprite(
                R.drawable.sprite_check,
                63.dp,
                49.dp,
                Modifier.align(Alignment.TopStart).padding(start = 42.dp).offset { IntOffset(0, Motion.checkDrop(clock.value).dp.roundToPx()) },
            )
            Sprite(R.drawable.sprite_box_open, 140.dp, 84.dp, Modifier.align(Alignment.BottomStart))
        } else {
            Sprite(
                R.drawable.sprite_parcel,
                98.dp,
                70.dp,
                Modifier.align(Alignment.BottomCenter).offset { IntOffset(Motion.shake(clock.value).dp.roundToPx(), 0) },
            )
        }
    }
}

// ---- Problems ----------------------------------------------------------

/** What a problem screen says and offers. */
class ProblemView(
    val icon: List<String>,
    val title: String,
    val text: String,
    val main: String,
    val other: String,
)

@Composable
fun ProblemScreen(barTitle: String, view: ProblemView, detail: String?, onClose: () -> Unit, onMain: () -> Unit, onOther: () -> Unit) {
    Frame(
        header = { SubHeader(barTitle, onClose) },
        footer = {
            PrimaryButton(view.main, onMain, Modifier.padding(bottom = 10.dp).testTag("problem-main"))
            OutlineButton(view.other, onOther, Modifier.fillMaxWidth().testTag("problem-other"))
        },
        center = true,
    ) {
        PixelIcon(view.icon, Colors.Orange, 96.dp)
        H1(view.title, Modifier.padding(top = 28.dp, bottom = 10.dp).testTag("problem-title"))
        T(view.text, color = Colors.Body)
        if (!detail.isNullOrEmpty()) {
            T(stringResource(R.string.detail), Modifier.padding(top = 18.dp), size = 12.sp, color = Colors.Gray, weight = FontWeight.Bold)
            T(Format.safe(detail), size = 12.sp, color = Colors.Gray, modifier = Modifier.testTag("problem-detail"))
        }
    }
}

// ---- Cancel ------------------------------------------------------------

/** [title] and [text] are for a send to several receivers. */
@Composable
fun CancelDialog(percent: Int, onKeep: () -> Unit, onStop: () -> Unit, title: String? = null, text: String? = null, yes: String? = null) {
    Dialog(onDismissRequest = onKeep, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(title ?: stringResource(R.string.cancel_question), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(text ?: stringResource(R.string.cancel_text, percent), Modifier.padding(top = 8.dp, bottom = 22.dp), color = Colors.Body)
            PrimaryButton(stringResource(R.string.keep_going), onKeep, Modifier.padding(bottom = 10.dp).testTag("keep-going"))
            OutlineButton(yes ?: stringResource(R.string.yes_cancel), onStop, Modifier.fillMaxWidth().testTag("confirm-cancel"), color = Colors.Orange)
        }
    }
}

/**
 * Asked before a running transfer is given up for another device: one tap
 * must not end it. Staying is the main button.
 */
@Composable
fun FreeDialog(onKeep: () -> Unit, onFree: () -> Unit) {
    Dialog(onDismissRequest = onKeep, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(stringResource(R.string.free_question), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(stringResource(R.string.free_text), Modifier.padding(top = 8.dp, bottom = 22.dp).testTag("free-text"), color = Colors.Body)
            PrimaryButton(stringResource(R.string.free_cancel), onKeep, Modifier.padding(bottom = 10.dp).testTag("free-keep"))
            OutlineButton(stringResource(R.string.free_for_other), onFree, Modifier.fillMaxWidth().testTag("free-confirm"), color = Colors.Orange)
        }
    }
}

/** Which files cannot be read, before anything is offered. [canGo] is false when nothing could be read. */
@Composable
fun UnreadableDialog(names: List<String>, canGo: Boolean, onGo: () -> Unit, onDrop: () -> Unit) {
    Dialog(onDismissRequest = onDrop, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier.padding(20.dp).fillMaxWidth().background(Colors.Panel).border(1.dp, Colors.Gray).padding(start = 18.dp, end = 18.dp, top = 22.dp, bottom = 20.dp),
        ) {
            T(stringResource(if (canGo) R.string.unreadable_title else R.string.unreadable_none_title), size = 22.sp, weight = FontWeight.ExtraBold, lineHeight = 1.25f)
            T(
                stringResource(if (canGo) R.string.unreadable_text else R.string.unreadable_none_text),
                Modifier.padding(top = 8.dp, bottom = 10.dp),
                color = Colors.Body,
            )
            names.take(5).forEach { T(Format.safe(it), Modifier.padding(bottom = 2.dp), color = Colors.Orange) }
            if (names.size > 5) T(stringResource(R.string.unreadable_more, names.size - 5), color = Colors.Body)
            Spacer(Modifier.height(20.dp))
            if (canGo) PrimaryButton(stringResource(R.string.unreadable_go), onGo, Modifier.padding(bottom = 10.dp).testTag("unreadable-go"))
            OutlineButton(
                stringResource(if (canGo) R.string.cancel else R.string.close),
                onDrop,
                Modifier.fillMaxWidth().testTag("unreadable-drop"),
                color = if (canGo) Colors.Orange else Colors.Text,
            )
        }
    }
}
