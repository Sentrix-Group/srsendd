package id.sentrixgroup.srsendd

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    /** A link that opened the app, to show in the receive field. */
    private var incoming by mutableStateOf("")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) handle(intent)
        setContent { AppRoot(incoming) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent?) {
        intent ?: return
        when (intent.action) {
            Intent.ACTION_VIEW -> incoming = intent.data?.toString().orEmpty()
            Intent.ACTION_SEND -> {
                val uri = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                if (uri != null) {
                    Transfers.addUris(this, listOf(uri), thenSend = true)
                } else {
                    intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.let { Transfers.sendText(it.toString()) }
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                if (uris != null) Transfers.addUris(this, uris, thenSend = true)
            }
        }
        // The intent itself is left alone: the test runner finds its activity by it.
    }
}

private enum class Page { Home, Text, Check, Scan, Camera }

private sealed interface View {
    data object Waiting : View

    data object Offer : View

    data object Moving : View

    data object Lost : View

    data object Done : View

    data object Closed : View

    class Problem(val kind: id.sentrixgroup.srsendd.Problem) : View
}

private fun viewOf(s: Session): View = when (s.phase) {
    Phase.Starting -> if (s.sending) View.Waiting else View.Moving
    Phase.Waiting -> View.Waiting
    Phase.Connected -> View.Moving
    Phase.Offered -> View.Offer
    Phase.Running -> if (s.reconnecting > 0) View.Lost else View.Moving
    Phase.Done -> View.Done
    Phase.Failed ->
        if (s.declinedHere) {
            if (s.neededBytes > 0) View.Problem(Problem.Full) else View.Closed
        } else {
            problemFor(s.failure, s.connected, s.message)?.let { View.Problem(it) } ?: View.Closed
        }
}

private fun copy(context: Context, text: String, label: String) {
    val clip = ClipData.newPlainText(label, text)
    // A link carries the ticket: keep it out of clipboard previews and history.
    clip.description.extras = android.os.PersistableBundle().apply {
        putBoolean("android.content.extra.IS_SENSITIVE", true)
    }
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
}

@Composable
private fun AppRoot(incoming: String) {
    val context = LocalContext.current
    var page by rememberSaveable { mutableStateOf(Page.Home) }
    var asking by rememberSaveable { mutableStateOf(false) }
    var copied by rememberSaveable { mutableStateOf(false) }
    var asked by rememberSaveable { mutableStateOf(false) }
    var cameraAllowed by rememberSaveable {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var prefill by rememberSaveable { mutableStateOf("") }
    val session = Transfers.current

    // A share or a ticket that arrived while a transfer runs does not replace it; say so once.
    if (Transfers.busy) {
        LaunchedEffect(Unit) {
            Toast.makeText(context, R.string.busy_toast, Toast.LENGTH_LONG).show()
            Transfers.busy = false
        }
    }
    Transfers.unreadable?.let {
        UnreadableDialog(
            names = it.names,
            canGo = it.readable.isNotEmpty(),
            onGo = { Transfers.continueUnreadable() },
            onDrop = { Transfers.dismissUnreadable() },
        )
    }

    LaunchedEffect(incoming) {
        if (incoming.isNotEmpty()) {
            prefill = incoming
            page = Page.Scan
        }
    }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1500)
            copied = false
        }
    }

    // Coming back from the system settings: the camera may be allowed now.
    val owner = LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                cameraAllowed = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
            }
        }
        owner.lifecycle.addObserver(observer)
        onDispose { owner.lifecycle.removeObserver(observer) }
    }
    val askCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        cameraAllowed = granted
        if (!granted) page = Page.Camera
    }
    LaunchedEffect(page) {
        if (page == Page.Scan && !cameraAllowed && !asked) {
            asked = true
            askCamera.launch(Manifest.permission.CAMERA)
        }
    }
    // Asked once, at the first transfer. If refused, everything still works.
    val askNotifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    var askedNotifications by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(session != null) {
        if (session != null && !askedNotifications && android.os.Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            askedNotifications = true
            askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) {
        Transfers.addUris(context, it)
        if (it.isNotEmpty()) page = Page.Check
    }
    val pickMedia = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) {
        Transfers.addUris(context, it)
        if (it.isNotEmpty()) page = Page.Check
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) {
            Transfers.addTree(context, it)
            page = Page.Check
        }
    }
    val files = { pickFiles.launch(arrayOf("*/*")) }
    val media = { pickMedia.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
    val folder = { pickFolder.launch(null) }

    fun goTab(tab: Tab) {
        page = if (tab == Tab.Send) Page.Home else Page.Scan
    }

    fun closeSession(toPage: Page) {
        Transfers.clear()
        asking = false
        page = toPage
    }

    if (session != null) {
        val view = viewOf(session)
        val home = if (session.sending) Page.Home else Page.Scan
        BackHandler {
            when (view) {
                View.Offer -> Transfers.answer(context, false)
                View.Moving, View.Lost -> asking = true
                else -> closeSession(home)
            }
        }
        when (view) {
            View.Closed -> LaunchedEffect(Unit) { closeSession(home) }
            View.Waiting -> {
                val link = session.ticket?.let { Transfers.link(it) }
                val chooserTitle = stringResource(R.string.share_chooser)
                val offer = session.offer
                WaitingScreen(
                    what = if (offer != null) whatText(offer.files, offer.text) else "",
                    size = if (offer != null) Format.bytes(offer.bytes) else "",
                    link = link,
                    copied = copied,
                    onBack = { closeSession(if (Transfers.picks.isEmpty()) Page.Home else Page.Check) },
                    onCopy = {
                        if (link != null) {
                            copy(context, link, "srsendd")
                            copied = true
                        }
                    },
                    onShare = {
                        if (link != null) {
                            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link)
                            context.startActivity(Intent.createChooser(send, chooserTitle))
                        }
                    },
                )
            }
            View.Offer -> OfferScreen(
                offer = session.offer ?: Summary(0, 0, false, emptyList()),
                folder = Storage.SHOWN_FOLDER,
                onDecline = { Transfers.answer(context, false) },
                onAccept = { Transfers.answer(context, true) },
            )
            View.Moving -> MovingScreen(
                title = stringResource(if (session.sending) R.string.sending else R.string.receiving),
                percent = session.percent,
                speed = if (session.speed > 0) stringResource(R.string.speed, Format.bytes(session.speed.toLong())) else null,
                left = timeLeft(session),
                lines = logLines(session),
                onBack = { asking = true },
                onCancel = { asking = true },
            )
            View.Lost -> LostScreen(
                percent = session.percent,
                attempt = session.reconnecting,
                onBack = { asking = true },
                onNow = { Native.networkChanged() },
            )
            View.Done -> {
                val received = !session.sending
                val location = if (received) Storage.SHOWN_FOLDER else null
                val facts = buildList {
                    add(stringResource(R.string.fact_contents) to whatText(session.files, session.receivedText != null || session.offer?.text == true))
                    add(stringResource(R.string.fact_size) to Format.bytes(session.bytes))
                    if (location != null) add(stringResource(R.string.fact_location) to location)
                    else session.route?.let { add(stringResource(R.string.fact_via) to routeName(it)) }
                }
                DoneScreen(
                    received = received,
                    count = session.files.toInt(),
                    facts = facts,
                    text = session.receivedText,
                    canOpen = session.published.isNotEmpty(),
                    onOpen = { openPublished(context, session.published) },
                    onCopyText = { session.receivedText?.let { copy(context, it, "srsendd") } },
                    onFinish = { closeSession(home) },
                )
            }
            is View.Problem -> {
                val kind = view.kind
                val bar = stringResource(if (session.sending) R.string.tab_send else R.string.receive_title)
                val retry = {
                    if (session.sending) {
                        Transfers.sendAgain()
                    } else if (!Transfers.retryReceive(context)) {
                        closeSession(Page.Scan)
                    }
                }
                when (kind) {
                    Problem.BadLink -> LaunchedEffect(Unit) {
                        Transfers.badLink = true
                        closeSession(Page.Scan)
                    }
                    else -> ProblemScreen(
                        barTitle = bar,
                        view = problemViewFor(kind, session),
                        detail = if (kind == Problem.Failed || kind == Problem.Damaged) session.message else null,
                        onClose = { closeSession(home) },
                        onMain = {
                            when (kind) {
                                Problem.Expired -> closeSession(Page.Scan)
                                Problem.Full -> closeSession(Page.Scan)
                                Problem.Declined -> Transfers.sendAgain()
                                else -> retry()
                            }
                        },
                        onOther = { closeSession(if (kind == Problem.Full) Page.Home else home) },
                    )
                }
            }
        }
        if (asking && (view == View.Moving || view == View.Lost)) {
            CancelDialog(
                percent = session.percent,
                onKeep = { asking = false },
                onStop = { closeSession(home) },
            )
        }
        return
    }

    BackHandler(enabled = page != Page.Home) {
        page = when (page) {
            Page.Camera -> Page.Scan
            Page.Scan, Page.Text, Page.Check -> Page.Home
            Page.Home -> Page.Home
        }
        if (page == Page.Home && Transfers.picks.isNotEmpty()) Transfers.clearPicks()
    }
    when (page) {
        Page.Home -> HomeScreen(onFiles = files, onPhotos = media, onFolder = folder, onText = { page = Page.Text }, onTab = ::goTab)
        Page.Text -> TextScreen(
            onBack = { page = Page.Home },
            onGo = { Transfers.sendText(it) },
        )
        Page.Check -> {
            if (Transfers.picks.isEmpty() && !Transfers.reading) {
                LaunchedEffect(Unit) { page = Page.Home }
            }
            CheckScreen(
                picks = Transfers.picks,
                reading = Transfers.reading,
                onBack = {
                    Transfers.clearPicks()
                    page = Page.Home
                },
                onRemove = { Transfers.remove(it) },
                onAdd = files,
                onGo = { Transfers.sendPicks() },
            )
        }
        Page.Scan -> ScanScreen(
            initial = prefill,
            badLink = Transfers.badLink,
            cameraAllowed = cameraAllowed,
            onOpen = { Transfers.receive(context, it) },
            onTab = ::goTab,
            camera = { modifier -> CameraScanner(modifier) { Transfers.receive(context, it) } },
        )
        Page.Camera -> ProblemScreen(
            barTitle = stringResource(R.string.receive_title),
            view = ProblemView(
                Icons.camera,
                stringResource(R.string.camera_title),
                stringResource(R.string.camera_text),
                stringResource(R.string.open_settings),
                stringResource(R.string.paste_link),
            ),
            detail = null,
            onClose = { page = Page.Scan },
            onMain = {
                context.startActivity(
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            },
            onOther = { page = Page.Scan },
        )
    }
}

@Composable
private fun routeName(route: Session.Route): String = stringResource(
    when (route) {
        Session.Route.WiFi -> R.string.route_wifi
        Session.Route.Internet -> R.string.route_internet
        Session.Route.Relay -> R.string.route_relay
    },
)

@Composable
private fun timeLeft(s: Session): String? {
    val seconds = Format.secondsLeft(s.total - s.done, s.speed)
    return when {
        seconds < 0 -> null
        seconds < 90 -> stringResource(R.string.time_left_seconds, seconds.toInt().coerceAtLeast(1))
        seconds < 5400 -> stringResource(R.string.time_left_minutes, ((seconds + 30) / 60).toInt())
        else -> stringResource(R.string.time_left_hours, (seconds / 3600).toInt(), ((seconds % 3600) / 60).toInt())
    }
}

@Composable
private fun logLines(s: Session): List<Line> {
    val ok = stringResource(R.string.log_ok)
    val connecting = stringResource(R.string.log_connecting)
    val via = stringResource(R.string.log_via)
    val wifi = stringResource(R.string.route_wifi)
    val internet = stringResource(R.string.route_internet)
    val relay = stringResource(R.string.route_relay)
    val lines = ArrayList<Line>()
    for (entry in s.log) {
        lines += when (entry) {
            Entry.Connecting -> Line(connecting, ok, Colors.Green)
            is Entry.Route -> Line(
                via,
                when (entry.route) {
                    Session.Route.WiFi -> wifi
                    Session.Route.Internet -> internet
                    Session.Route.Relay -> relay
                },
                Colors.Text,
            )
            is Entry.Resumed -> Line(stringResource(R.string.log_resumed, Format.bytes(entry.bytes)), ok, Colors.Green)
            is Entry.File -> Line(Format.safe(entry.name), ok, Colors.Green)
            is Entry.Reconnecting -> Line(stringResource(R.string.reconnecting, entry.attempt), "", Colors.Text)
            is Entry.Warning -> Line(Format.safe(entry.text), "", Colors.Orange)
        }
    }
    if (s.phase == Phase.Running) {
        val what = s.offer?.let { whatText(it.files, it.text) } ?: ""
        lines += Line(what, "${s.percent}%", Colors.Gold)
    }
    return lines.takeLast(6)
}

@Composable
internal fun problemViewFor(kind: Problem, s: Session): ProblemView {
    val close = stringResource(R.string.close)
    val again = stringResource(R.string.try_again)
    return when (kind) {
        Problem.Expired -> ProblemView(Icons.clock, stringResource(R.string.expired_title), stringResource(R.string.expired_text), stringResource(R.string.scan_again), close)
        Problem.Full -> ProblemView(
            Icons.disk,
            stringResource(R.string.full_title),
            stringResource(R.string.full_text, Format.bytes(s.neededBytes), Format.bytes(s.freeBytes)),
            again,
            stringResource(R.string.cancel),
        )
        Problem.Declined -> ProblemView(Icons.hand, stringResource(R.string.declined_title), stringResource(R.string.declined_text), stringResource(R.string.send_again), close)
        Problem.NotFound -> ProblemView(Icons.wifi, stringResource(R.string.notfound_title), stringResource(R.string.notfound_text), again, close)
        Problem.Cancelled -> ProblemView(Icons.hand, stringResource(R.string.cancelled_title), stringResource(R.string.cancelled_text), again, close)
        Problem.Damaged -> ProblemView(Icons.disk, stringResource(R.string.damaged_title), stringResource(R.string.damaged_text), again, close)
        else -> ProblemView(Icons.wifi, stringResource(R.string.failed_title), stringResource(R.string.failed_text), again, close)
    }
}

/** One file opens in the app that handles it; several open the Download list. */
private fun openPublished(context: Context, uris: List<Uri>) {
    val intent = if (uris.size == 1) {
        Intent(Intent.ACTION_VIEW)
            .setDataAndType(uris[0], context.contentResolver.getType(uris[0]) ?: "*/*")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    } else {
        Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)
    }
    try {
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, R.string.no_app_for_file, Toast.LENGTH_LONG).show()
    }
}
