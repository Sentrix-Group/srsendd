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
import kotlinx.coroutines.launch
import androidx.compose.ui.platform.LocalView
import androidx.compose.runtime.rememberCoroutineScope
import android.view.HapticFeedbackConstants
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.produceState

class MainActivity : ComponentActivity() {
    /** A link that opened the app, to show in the receive field. */
    private var incoming by mutableStateOf("")

    /** How many links arrived: the same link opened a second time is a new arrival. */
    private var arrivals by mutableIntStateOf(0)

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(localized(newBase))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The app is always dark: the icons of both bars stay light, also when the phone is in light mode.
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        if (savedInstanceState == null) handle(intent)
        updateTest(intent)
        setContent { AppRoot(incoming, arrivals) }
    }

    /** For the update test only: a debuggable build can be told to turn the check on and update at once, or only look. */
    private fun updateTest(intent: Intent?) {
        if (applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        if (intent?.getBooleanExtra("srsendd.update_test", false) != true) return
        android.util.Log.i("srsendd-update", "update test: turning the check on and queueing one")
        Dist.updates?.let {
            it.choose(this, true)
            if (intent.getBooleanExtra("srsendd.update_open", false)) openUpdate(this, it) else it.checkNow(this)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent?) {
        intent ?: return
        // Opened again from the list of recent apps: Android gives the old share once more, and it was sent already.
        val again = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (again && (intent.action == Intent.ACTION_SEND || intent.action == Intent.ACTION_SEND_MULTIPLE)) return
        when (intent.action) {
            Intent.ACTION_VIEW -> {
                incoming = intent.data?.toString().orEmpty()
                arrivals++
            }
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

private enum class Page { Home, Text, Check, Apps, Receive, Scan, Paste, Camera, Settings, Trusted, About, History, Details, Licenses, WhatsNew, AllVersions }

private sealed interface View {
    data object Waiting : View

    data object Offer : View

    data object Moving : View

    data object Contacting : View

    data object Lost : View

    data object Done : View

    data object Closed : View

    class Problem(val kind: id.sentrixgroup.srsendd.Problem) : View
}

private fun viewOf(s: Session): View = when (s.phase) {
    Phase.Starting -> if (s.sending) View.Waiting else View.Contacting
    Phase.Connected -> if (s.sending) View.Moving else View.Contacting
    Phase.Waiting -> View.Waiting
    // After the yes the engine may take a while to begin: the question is not shown a second time.
    Phase.Offered -> if (s.autoAccepted || (s.answered && !s.declinedHere)) View.Contacting else View.Offer
    Phase.Running -> if (s.reconnecting > 0) View.Lost else View.Moving
    Phase.Done -> View.Done
    Phase.Failed ->
        if (s.declinedHere) {
            if (s.neededBytes > 0) View.Problem(Problem.Full) else View.Closed
        } else {
            problemKind(s)?.let { View.Problem(it) } ?: View.Closed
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

/** "Accepted automatically from ...", with the stored name, for a transfer nobody tapped Receive for. */
@Composable
private fun autoFrom(s: Session): String? =
    s.autoFrom?.let { name -> stringResource(R.string.auto_from, Format.safe(name).ifEmpty { stringResource(R.string.trusted_no_name) }) }

/**
 * Set while the phone is turned: Android makes the screen anew, and Nearby goes on
 * as it is, with the code two people may be comparing.
 */
private var turning = false

/** Nearby runs only while its page is in front: [start] when it is, and a stop when it is not or is left. */
@Composable
private fun InFront(start: () -> Unit) {
    val owner = LocalLifecycleOwner.current
    val activity = androidx.activity.compose.LocalActivity.current
    DisposableEffect(owner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> if (turning) turning = false else start()
                Lifecycle.Event.ON_PAUSE -> if (activity?.isChangingConfigurations == true) turning = true else Nearby.stop()
                else -> {}
            }
        }
        owner.lifecycle.addObserver(observer)
        onDispose {
            owner.lifecycle.removeObserver(observer)
            if (!turning) Nearby.stop()
        }
    }
}

/** A device was tapped and its code, or its new name, is on the screen, or its ticket is on the way. */
private fun comparing() = Nearby.code != null || Nearby.renamed != null || Nearby.confirmed

/** The devices nearby, and the code of the one that was tapped. Without [onQr] it is one more receiver. */
@Composable
private fun NearbyPages(offer: Summary?, onQr: (() -> Unit)?, noWifi: Boolean, onNoWifi: () -> Unit, onBack: () -> Unit) {
    val context = LocalContext.current
    InFront(
        start = {
            Nearby.find(context)
            Transfers.prepare()
        },
    )
    DisposableEffect(Unit) { onDispose { if (!turning) Transfers.dropSpare() } }
    // Android says nothing when a hotspot is switched on, so this looks.
    LaunchedEffect(Unit) {
        while (true) {
            delay(2000)
            Transfers.renew(withContext(Dispatchers.IO) { Link.addresses() })
        }
    }
    if (comparing()) {
        val code = Nearby.code
        CodeScreen(
            code = code,
            name = Nearby.asked?.name.orEmpty(),
            waiting = Nearby.confirmed,
            onSame = { Nearby.same() },
            onDiffer = { Nearby.differ() },
            onBack = onBack,
            renamed = Nearby.renamed?.let { it.name.ifEmpty { stringResource(R.string.trusted_no_name) } },
            sameName = code != null && Trusted.named(Nearby.asked?.name.orEmpty()) != null,
        )
    } else if (noWifi) {
        NoWifiPage(onBack)
    } else {
        val next = Transfers.unseen
        val busy = Transfers.sessions.filter { it.nearby && Transfers.active(it) }
        ChooseScreen(
            what = if (offer != null) whatText(offer.files, offer.text) else "",
            size = if (offer != null) Format.bytes(offer.bytes) else "",
            devices = Nearby.devices,
            asked = Nearby.asked,
            failed = Nearby.failed,
            onPick = { Nearby.ask(it) },
            onQr = onQr,
            onBack = onBack,
            // Without a send there is nothing to wait for: the tap starts another one.
            ready = next == null || next.ticket != null,
            busyIds = if (onQr == null) busy.mapNotNull { it.nearId }.toSet() else emptySet(),
            busyNames = if (onQr == null) busy.mapNotNull { it.nearName?.ifEmpty { null } }.toSet() else emptySet(),
            onNoWifi = onNoWifi,
        )
    }
}

@Composable
private fun NoWifiPage(onBack: () -> Unit, visibleAs: String? = null) {
    val context = LocalContext.current
    NoWifiScreen(
        onHotspot = {
            Transfers.hotspotChosen()
            openSettings(context, HOTSPOT_SETTINGS)
        },
        onWifi = { openSettings(context, WIFI_SETTINGS) },
        onBack = onBack,
        visibleAs = visibleAs,
    )
}

/** A receiver of a send to several, in words. */
@Composable
private fun receiverOf(s: Session): Receiver {
    val moving = s.phase == Phase.Running
    val (state, color) = when (s.phase) {
        Phase.Running -> if (s.away) R.string.receiver_lost to Colors.Orange else R.string.sending to Colors.Body
        Phase.Done -> R.string.done_bar to Colors.Green
        Phase.Failed -> when (s.failure) {
            Native.DECLINED -> R.string.receiver_declined to Colors.Orange
            Native.CANCELLED -> R.string.receiver_stopped to Colors.Orange
            else -> R.string.receiver_failed to Colors.Orange
        }
        else -> R.string.receiver_waiting to Colors.Body
    }
    // The name that was tapped, as in the list.
    val name = Format.safe(s.nearName.orEmpty()).ifEmpty { stringResource(R.string.trusted_no_name) }
    return Receiver(s, name, if (moving) s.percent else null, stringResource(state), color, Transfers.active(s), s.phase == Phase.Done)
}

/** The page of a send to several receivers, until the person leaves it. */
@Composable
private fun GroupPage(asking: Boolean, onAsk: (Boolean) -> Unit, onClose: () -> Unit) {
    val sessions = Transfers.sessions
    val receivers = sessions.map { receiverOf(it) }
    val running = receivers.any { it.active }
    // The one whose stop is asked about.
    var stopping by remember { mutableStateOf<Session?>(null) }
    val back = { if (running) onAsk(true) else onClose() }
    BackHandler { back() }
    KeepScreenOn(Awake.on)
    val trusting = sessions.firstOrNull { it.trust != null }
    GroupScreen(
        receivers = receivers,
        onBack = back,
        onAdd = if (Transfers.full) null else ({ Transfers.add() }),
        // Nothing has moved yet: nothing to ask about.
        onStop = { if (it.percent == null) Transfers.stop(it.session) else stopping = it.session },
        onStopAll = { onAsk(true) },
        onFinish = onClose,
        hint = when (Link.hint(sessions.any { Transfers.active(it) && it.farApart })) {
            Hint.Vpn -> stringResource(R.string.vpn_hint)
            Hint.Nearby -> stringResource(R.string.nearby_hint)
            Hint.None -> null
        },
        trust = trusting?.trust,
        onTrustClose = { trusting?.trust = null },
    )
    val one = receivers.firstOrNull { it.session === stopping && it.active }
    if (asking && running) {
        CancelDialog(
            percent = 0,
            onKeep = { onAsk(false) },
            // The page stays and says who has it.
            onStop = {
                onAsk(false)
                Transfers.stop()
            },
            title = stringResource(R.string.stop_all_question),
            text = stringResource(R.string.stop_all_text, receivers.count { it.done }, receivers.size),
            yes = stringResource(R.string.stop_yes),
        )
    } else if (asking) {
        // The last one ended while the question was open.
        LaunchedEffect(Unit) { onAsk(false) }
    } else if (one != null) {
        CancelDialog(
            percent = one.percent ?: 0,
            onKeep = { stopping = null },
            onStop = {
                stopping = null
                Transfers.stop(one.session)
            },
            title = stringResource(R.string.stop_receiver_question, one.name),
            yes = stringResource(R.string.stop_yes),
        )
    }
}

@Composable
private fun AppRoot(incoming: String, arrivals: Int = 0) {
    val context = LocalContext.current
    // "What's new" opens by itself only at a normal start: never over a link, a share or a transfer.
    var page by rememberSaveable {
        val calm = incoming.isEmpty() && Transfers.current == null && Transfers.picks.isEmpty() && !Transfers.reading
        mutableStateOf(if (calm && WhatsNew.opensNow(context)) Page.WhatsNew else Page.Home)
    }
    var whatsNewFrom by rememberSaveable { mutableStateOf(Page.Home) }
    var asking by rememberSaveable { mutableStateOf(false) }
    // "Let another device receive" while a transfer runs: asked first.
    var freeing by rememberSaveable { mutableStateOf(false) }
    var copied by rememberSaveable { mutableStateOf(false) }
    // The link of this transfer was copied or handed to another app: the person is about to leave.
    var linkOut by rememberSaveable { mutableStateOf(false) }
    // The sender left the list of devices nearby for the QR code and the link.
    var showQr by rememberSaveable { mutableStateOf(false) }
    // The camera question is on the screen. Saved: a turned screen must not ask a second time.
    var askingCamera by rememberSaveable { mutableStateOf(false) }
    var cameraAllowed by rememberSaveable { mutableStateOf(Scanning.allowed(context)) }
    var prefill by rememberSaveable { mutableStateOf("") }
    var historyFrom by rememberSaveable { mutableStateOf(Page.Home) }
    // Where the "camera not allowed" screen goes back to: Receive after a scan, or where a shot was asked for.
    var cameraFrom by rememberSaveable { mutableStateOf(Page.Receive) }
    var languageDialog by rememberSaveable { mutableStateOf(false) }
    var nameDialog by rememberSaveable { mutableStateOf(false) }
    // "Send feedback": the two choices, and the address when the phone has no mail app.
    var feedbackDialog by rememberSaveable { mutableStateOf(false) }
    var noMailDialog by rememberSaveable { mutableStateOf(false) }
    // The licence text that is open, and what was typed in the search of the list.
    var licenceOpen by remember { mutableStateOf<LicencePackage?>(null) }
    var licenceQuery by rememberSaveable { mutableStateOf("") }
    var historyOffDialog by rememberSaveable { mutableStateOf(false) }
    var clearAllDialog by rememberSaveable { mutableStateOf(false) }
    // The entry of the history that is open, and the one the X asks about.
    var detailsOf by rememberSaveable { mutableStateOf<Long?>(null) }
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }
    // The trusted device that "Remove" asks about.
    var untrusting by rememberSaveable { mutableStateOf<String?>(null) }
    val session = Transfers.current
    // "No shared Wi-Fi?" is open over the list or over Receive. It closes when either is left and when a code comes.
    var noWifi by rememberSaveable(session != null, Transfers.adding, page, comparing()) { mutableStateOf(false) }

    // A share or a ticket that arrived while a transfer runs does not replace it; say so once.
    if (Transfers.busy) {
        LaunchedEffect(Unit) {
            Toast.makeText(context, R.string.busy_toast, Toast.LENGTH_LONG).show()
            Transfers.busy = false
        }
    }
    if (Transfers.textTooLong) {
        LaunchedEffect(Unit) {
            Toast.makeText(context, R.string.text_too_long, Toast.LENGTH_LONG).show()
            Transfers.textTooLong = false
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

    // Keyed by the arrival too: the same text again must fill the field again.
    LaunchedEffect(incoming, arrivals) {
        if (incoming.isNotEmpty()) {
            prefill = incoming
            Transfers.badLink = false
            page = Page.Paste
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
            if (event == Lifecycle.Event.ON_RESUME) cameraAllowed = Scanning.allowed(context)
        }
        owner.lifecycle.addObserver(observer)
        onDispose { owner.lifecycle.removeObserver(observer) }
    }
    fun cameraAnswered(granted: Boolean) {
        askingCamera = false
        cameraAllowed = granted
        if (!granted && page == Page.Scan) {
            cameraFrom = Page.Receive
            page = Page.Camera
        }
    }
    val askCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { cameraAnswered(it) }
    // Asked each time the scan page is opened without the permission.
    LaunchedEffect(page) {
        if (page == Page.Scan && !cameraAllowed && !askingCamera) {
            val answer = Scanning.answer
            if (answer != null) {
                cameraAnswered(answer)
            } else {
                askingCamera = true
                askCamera.launch(Manifest.permission.CAMERA)
            }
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
    // The photo picker gave back as many as the system lets a person pick at once: the check screen says so.
    var pickedMost by rememberSaveable { mutableStateOf(0) }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) {
        Transfers.addUris(context, it)
        if (it.isNotEmpty()) page = Page.Check
    }
    val pickMedia = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) {
        pickedMost = if (it.size == pickLimit()) it.size else 0
        Transfers.addUris(context, it)
        if (it.isNotEmpty()) page = Page.Check
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) {
            Transfers.addTree(context, it)
            page = Page.Check
        }
    }
    // ---- A photo or a video from the phone's camera app ------------------
    var shotDialog by rememberSaveable { mutableStateOf(false) }
    // The address of the pick whose preview is open on the check screen.
    var previewOf by rememberSaveable { mutableStateOf<String?>(null) }
    // What the camera app was asked to write. Saved, so that a shot survives the app being closed under the camera.
    var shotPath by rememberSaveable { mutableStateOf<String?>(null) }
    var shotVideo by rememberSaveable { mutableStateOf(false) }
    // Once per start of the screen. The camera's answer may come before or after this: a shot that was taken is held by its pick by then.
    LaunchedEffect(Unit) { Transfers.shotsAtStart(shotPath?.let { File(it).parentFile }) }

    fun shotBack(taken: Boolean) {
        val file = shotPath?.let { File(it) }
        shotPath = null
        val uri = if (taken && file != null && file.length() > 0) {
            try {
                Shots.uriOf(context, file)
            } catch (_: IllegalArgumentException) {
                null
            }
        } else {
            null
        }
        if (Transfers.shotDone(file, taken, shotVideo, uri)) page = Page.Check
    }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { shotBack(it) }
    val takeVideo = rememberLauncherForActivityResult(ActivityResultContracts.CaptureVideo()) { shotBack(it) }

    fun shoot(video: Boolean) {
        val file = Shots.newFile(context, video)
        shotPath = file.path
        shotVideo = video
        Transfers.shotStarted(file)
        try {
            val uri = Shots.uriOf(context, file)
            val fake = Shots.camera
            if (fake != null) {
                shotBack(fake(context, uri, video))
            } else if (video) {
                takeVideo.launch(uri)
            } else {
                takePhoto.launch(uri)
            }
        } catch (_: ActivityNotFoundException) {
            shotBack(false)
            Toast.makeText(context, R.string.no_camera_app, Toast.LENGTH_LONG).show()
        } catch (_: SecurityException) {
            shotBack(false)
            Toast.makeText(context, R.string.no_camera_app, Toast.LENGTH_LONG).show()
        }
    }
    // The manifest names CAMERA, so the camera app may only be asked once it is granted.
    val askCameraForShot = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        cameraAllowed = granted
        if (granted) {
            shoot(shotVideo)
        } else {
            cameraFrom = page
            page = Page.Camera
        }
    }

    fun shotChosen(video: Boolean) {
        shotDialog = false
        shotVideo = video
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            shoot(video)
        } else {
            askCameraForShot.launch(Manifest.permission.CAMERA)
        }
    }
    if (shotDialog) {
        CameraDialog(onPhoto = { shotChosen(false) }, onVideo = { shotChosen(true) }, onDismiss = { shotDialog = false })
    }
    if (feedbackDialog) {
        FeedbackDialog(
            onEmail = {
                feedbackDialog = false
                if (!Feedback.mail(context, appVersion(context))) noMailDialog = true
            },
            onGithub = {
                feedbackDialog = false
                openLink(context, Feedback.GITHUB)
            },
            onDismiss = { feedbackDialog = false },
        )
    }
    if (noMailDialog) {
        NoMailDialog(
            address = Feedback.ADDRESS,
            onCopy = {
                context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("srsendd", Feedback.ADDRESS))
                noMailDialog = false
            },
            onDismiss = { noMailDialog = false },
        )
    }

    // A new visit to the Paste page: no link and no message from before.
    fun openPaste() {
        prefill = ""
        Transfers.badLink = false
        page = Page.Paste
    }
    val scanNotes = remember { ScanNotes() }
    LaunchedEffect(page) { if (page == Page.Scan) scanNotes.clear() }
    val view = LocalView.current
    // A srsendd code was read, by the camera or from a picture: one short tick, if the phone has ticks on.
    fun codeRead(text: String) {
        view.performHapticFeedback(if (android.os.Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY)
        Transfers.receive(context, text)
    }
    val scope = rememberCoroutineScope()
    // The system's photo picker, pictures only: it needs no permission.
    val pickCode = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            scope.launch {
                val text = withContext(Dispatchers.Default) { PictureCode.read { context.contentResolver.openInputStream(uri) } }
                if (text != null && Transfers.ticketIn(text) != null) codeRead(text) else scanNotes.noCodeInPicture()
            }
        }
    }

    val files = { pickFiles.launch(arrayOf("*/*")) }
    val media = { pickMedia.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
    val folder = { pickFolder.launch(null) }

    fun goTab(tab: Tab) {
        page = when (tab) {
            Tab.Send -> Page.Home
            Tab.Receive -> Page.Receive
            Tab.Settings -> Page.Settings
        }
    }

    // From Home the app list has nothing to go back to on the check page.
    fun appsBack() = if (Transfers.picks.isEmpty() && !Transfers.reading) Page.Home else Page.Check

    fun openHistory() {
        historyFrom = if (page == Page.Receive) Page.Receive else Page.Home
        page = Page.History
    }

    fun closeSession(toPage: Page) {
        Transfers.clear()
        asking = false
        linkOut = false
        showQr = false
        page = toPage
    }

    // The phone fell to mobile data during a transfer: it is stopped, and this asks. A sender
    // that ended meanwhile has nothing left to ask about.
    Transfers.mobileQuestion?.let { left ->
        if (Transfers.sessions.any { it.waitingWifi && it.phase != Phase.Done && !(it.sending && it.phase == Phase.Failed) }) {
            MobileDataDialog(Format.bytes(left), onContinue = { Transfers.continueOnMobile() }, onStop = { Transfers.stopOnMobile() })
        }
    }
    if (session != null && Transfers.adding) {
        // One more receiver: the list again, while the transfers go on.
        fun addingBack() {
            when {
                comparing() -> Nearby.differ()
                noWifi -> noWifi = false
                else -> Transfers.stopAdding()
            }
        }
        BackHandler { addingBack() }
        KeepScreenOn(Awake.on)
        NearbyPages(session.offer, onQr = null, noWifi, onNoWifi = { noWifi = true }, onBack = ::addingBack)
        return
    }
    if (Transfers.sessions.size > 1) {
        GroupPage(asking, onAsk = { asking = it }, onClose = { closeSession(Page.Home) })
        return
    }
    if (session != null) {
        val view = viewOf(session)
        val home = if (session.sending) Page.Home else Page.Receive
        val trust = session.trust
        // Only for a transfer that was handed over nearby: the QR code and the link are for one receiver.
        val add = if (session.sending && session.nearby) ({
            asking = false
            Transfers.add()
        }) else null
        // From the code back to the list, from the QR code back to the list, from the list out.
        fun waitingBack() {
            when {
                showQr -> showQr = false
                comparing() -> Nearby.differ()
                noWifi -> noWifi = false
                else -> closeSession(if (Transfers.picks.isEmpty()) Page.Home else Page.Check)
            }
        }
        BackHandler {
            when (view) {
                View.Waiting -> waitingBack()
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
                // Whoever sees the code or the link may use it: no device nearby gets this ticket any more.
                if (showQr) LaunchedEffect(session) { Transfers.shown(session) }
                val offer = session.offer
                if (!showQr) {
                    NearbyPages(offer, onQr = { showQr = true }, noWifi, onNoWifi = { noWifi = true }, onBack = ::waitingBack)
                } else WaitingScreen(
                    what = if (offer != null) whatText(offer.files, offer.text) else "",
                    size = if (offer != null) Format.bytes(offer.bytes) else "",
                    link = link,
                    copied = copied,
                    linkOut = linkOut,
                    otherTried = session.otherTried,
                    onFree = if (session.otherTried > 0 && !session.nearby) ({ Transfers.release() }) else null,
                    onBack = ::waitingBack,
                    onCopy = {
                        if (link != null) {
                            copy(context, link, "srsendd")
                            copied = true
                            linkOut = true
                        }
                    },
                    onShare = {
                        if (link != null) {
                            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link)
                            context.startActivity(Intent.createChooser(send, chooserTitle))
                            linkOut = true
                        }
                    },
                )
            }
            View.Offer -> {
                val friend = Trusted.get(session.trusted)
                val compared = Nearby.agreed?.takeIf { it.first === session }?.second
                OfferScreen(
                    offer = session.offer ?: Summary(0, 0, false, emptyList()),
                    folder = Storage.SHOWN_FOLDER,
                    onDecline = { Transfers.answer(context, false) },
                    onAccept = { Transfers.answer(context, true) },
                    from = friend?.name?.ifEmpty { null } ?: session.peer,
                    code = compared,
                    trusted = friend != null,
                    sameName = compared != null && Trusted.named(session.peer.orEmpty()) != null,
                )
            }
            View.Moving -> {
                KeepScreenOn(Awake.on)
                // Looked at once a second: no event comes while nothing moves.
                val stalled by produceState(false, session) {
                    while (true) {
                        value = session.stalled()
                        delay(1000)
                    }
                }
                // The engine notices a lost network only after half a minute: the screen says it at once.
                val alone by produceState(false, session) {
                    while (true) {
                        value = withContext(Dispatchers.IO) { Link.alone() }
                        delay(1000)
                    }
                }
                MovingScreen(
                    title = stringResource(if (session.sending) R.string.sending else R.string.receiving),
                    percent = session.percent,
                    speed = when {
                        alone -> null
                        stalled -> stringResource(R.string.waiting_other)
                        session.speed > 0 -> stringResource(R.string.speed, Format.bytes(session.speed.toLong()))
                        else -> null
                    },
                    left = if (stalled || alone) null else timeLeft(session),
                    lines = logLines(session),
                    onBack = { asking = true },
                    onCancel = { asking = true },
                    waiting = when {
                        alone -> stringResource(R.string.no_network_now)
                        session.away -> stringResource(R.string.waiting_back)
                        !session.awaitingAccept -> null
                        session.peer != null -> stringResource(R.string.waiting_accept_named, Format.safe(session.peer.orEmpty()))
                        else -> stringResource(R.string.waiting_accept)
                    },
                    hint = when (Link.hint(session.farApart)) {
                        Hint.Vpn -> stringResource(R.string.vpn_hint)
                        Hint.Nearby -> stringResource(R.string.nearby_hint)
                        Hint.None -> null
                    },
                    auto = autoFrom(session),
                    onFree = if (session.sending && !session.nearby) ({ freeing = true }) else null,
                    onAdd = add,
                    trust = trust,
                    onTrustClose = { session.trust = null },
                )
            }
            // Nothing has moved yet, so there is nothing to ask about: both close at
            // once, as the system's back does.
            View.Contacting -> ContactingScreen(
                onBack = { closeSession(home) },
                onCancel = { closeSession(home) },
            )
            View.Lost -> {
                var taps by remember { mutableIntStateOf(0) }
                val kind = Link.lost(attempt = session.reconnecting)
                LostScreen(
                    percent = session.percent,
                    attempt = session.reconnecting,
                    kind = kind,
                    taps = taps,
                    onBack = { asking = true },
                    onAction = {
                        taps++
                        if (kind == Lost.NoNetwork) {
                            // Nothing the engine can do: the phone's own settings can.
                            openSettings(context, WIFI_SETTINGS)
                        } else {
                            Native.networkChanged()
                        }
                    },
                )
            }
            View.Done -> {
                val received = !session.sending
                val location = if (received) Storage.shownFolder(session.publishedNames) else null
                val facts = buildList {
                    add(stringResource(R.string.fact_contents) to whatText(session.files, session.receivedText != null || session.offer?.text == true))
                    add(stringResource(R.string.fact_size) to Format.bytes(session.bytes))
                    session.route?.let { add(stringResource(R.string.fact_via) to routeName(it)) }
                    val took = session.tookMillis()
                    if (took > 0) {
                        add(stringResource(R.string.fact_time) to tookText(took))
                        val average = Format.average(session.bytes, took)
                        if (average > 0) add(stringResource(R.string.fact_average) to stringResource(R.string.speed, Format.bytes(average)))
                    }
                    if (location != null) add(stringResource(R.string.fact_location) to location)
                    // Nobody tapped Receive: who it was, by the stored name, and that it came in by itself.
                    session.autoFrom?.let { name ->
                        add(stringResource(R.string.fact_device) to Format.safe(name).ifEmpty { stringResource(R.string.trusted_no_name) })
                        add(stringResource(R.string.fact_accepted) to stringResource(R.string.fact_accepted_auto))
                    }
                }
                DoneScreen(
                    received = received,
                    count = session.files.toInt(),
                    facts = facts,
                    text = session.receivedText,
                    canOpen = session.published.isNotEmpty(),
                    appFile = session.files == 1L && isAppFile(session.publishedNames.singleOrNull()),
                    onOpen = { if (session.files > 1) openFolder(context, Storage.folderOf(session.publishedNames)) else openPublished(context, session.published, session.publishedNames) },
                    onCopyText = { session.receivedText?.let { copy(context, it, "srsendd") } },
                    onFinish = { closeSession(home) },
                    onOpened = { Alerts.opened(session) },
                    files = session.publishedList,
                    onOpenFile = { openReceived(context, it.name) },
                    unplaced = session.unplaced,
                    placing = session.publishing,
                    onPlaceAgain = { Transfers.placeAgain() },
                    trust = trust,
                    onTrustClose = { session.trust = null },
                    onAdd = add,
                )
            }
            is View.Problem -> {
                val kind = view.kind
                val bar = stringResource(if (session.sending) R.string.tab_send else R.string.receive_title)
                val retry = {
                    if (session.sending) {
                        showQr = false
                        Transfers.sendAgain()
                    } else if (!Transfers.retryReceive(context)) {
                        closeSession(Page.Receive)
                    }
                }
                when (kind) {
                    Problem.BadLink -> LaunchedEffect(Unit) {
                        Transfers.badLink = true
                        closeSession(Page.Paste)
                    }
                    else -> ProblemScreen(
                        barTitle = bar,
                        view = problemViewFor(kind, session),
                        detail = if (kind == Problem.Failed || kind == Problem.Damaged) session.message else null,
                        onClose = { closeSession(home) },
                        onMain = {
                            when (kind) {
                                // "Scan again".
                                Problem.Expired -> closeSession(Page.Scan)
                                Problem.Full -> closeSession(Page.Receive)
                                Problem.Declined -> {
                                    showQr = false
                                    Transfers.sendAgain()
                                }
                                else -> retry()
                            }
                        },
                        onOther = { closeSession(if (kind == Problem.Full) Page.Home else home) },
                    )
                }
            }
        }
        if (freeing && view == View.Moving && session.sending) {
            FreeDialog(
                onKeep = { freeing = false },
                onFree = {
                    freeing = false
                    Transfers.release()
                },
            )
        } else if (freeing) {
            // The transfer ended or changed while the question was open.
            freeing = false
        }
        if (asking && (view == View.Moving || view == View.Lost)) {
            CancelDialog(
                percent = session.percent,
                onKeep = { asking = false },
                onStop = {
                    if (!session.sending && session.accepted) {
                        // The sender keeps waiting: stop, and offer to continue.
                        asking = false
                        Transfers.stop()
                    } else {
                        closeSession(home)
                    }
                },
            )
        }
        return
    }

    BackHandler(enabled = page != Page.Home) {
        if (page == Page.Receive && (Nearby.code != null || Nearby.waitingFor != null)) {
            Nearby.show(context)
            return@BackHandler
        }
        if (page == Page.Receive && noWifi) {
            noWifi = false
            return@BackHandler
        }
        // Back closes a preview and stays on the check screen.
        if (page == Page.Check && previewOf != null) {
            previewOf = null
            return@BackHandler
        }
        if (page == Page.Check) Transfers.stopPreparing()
        page = when (page) {
            Page.Camera -> cameraFrom
            Page.Scan, Page.Paste -> Page.Receive
            Page.WhatsNew -> whatsNewFrom
            Page.AllVersions -> Page.WhatsNew
            Page.Apps -> appsBack()
            Page.Receive, Page.Text, Page.Check, Page.Settings -> Page.Home
            Page.History -> historyFrom
            Page.About, Page.Trusted -> Page.Settings
            Page.Details -> Page.History
            Page.Licenses -> if (licenceOpen != null) Page.Licenses else Page.About
            Page.Home -> Page.Home
        }
        // Back from a licence text goes to the list, back from the list to About, and from About to Settings.
        if (licenceOpen != null) licenceOpen = null else licenceQuery = ""
        if (page == Page.Home && Transfers.picks.isNotEmpty()) Transfers.clearPicks()
    }
    if (nameDialog) {
        DeviceNameDialog(
            current = Prefs.deviceName,
            default = DeviceName.default(),
            onSave = { typed ->
                nameDialog = false
                Prefs.chooseDeviceName(typed)
                // For the transfers that start from now on.
                Native.deviceName(Prefs.shownDeviceName())
            },
            onDismiss = { nameDialog = false },
        )
    }
    if (languageDialog) {
        LanguageDialog(
            current = Prefs.language,
            onPick = { tag ->
                languageDialog = false
                if (tag != Prefs.language) {
                    Prefs.chooseLanguage(tag)
                    // The activity is rebuilt so every string, and the notification, is in the new language.
                    findActivity(context)?.recreate()
                }
            },
            onDismiss = { languageDialog = false },
        )
    }
    // The GitHub build asks once whether it may look for updates.
    Dist.updates?.let { u ->
        if (!u.asked) UpdateQuestionDialog { u.choose(context, it) }
    }
    if (historyOffDialog) {
        HistoryOffDialog(
            onClear = {
                History.clear()
                historyOffDialog = false
            },
            onKeep = { historyOffDialog = false },
        )
    }
    History.entries.firstOrNull { it.id == deleting }?.let { entry ->
        DeleteEntryDialog(
            entry,
            onYes = {
                History.delete(entry.id)
                deleting = null
            },
            onNo = { deleting = null },
        )
    }
    Trusted.get(untrusting)?.let { device ->
        RemoveTrustedDialog(
            device,
            onYes = {
                Trusted.remove(device.id)
                untrusting = null
            },
            onNo = { untrusting = null },
        )
    }
    if (clearAllDialog) {
        ClearHistoryDialog(
            onClear = {
                History.clear()
                clearAllDialog = false
            },
            onKeep = { clearAllDialog = false },
        )
    }
    when (page) {
        Page.Home -> HomeScreen(onFiles = files, onPhotos = media, onFolder = folder, onText = { page = Page.Text }, onTab = ::goTab, onCamera = { shotDialog = true }, onHistory = ::openHistory, onApps = Dist.apps?.let { { page = Page.Apps } },
            update = Dist.updates?.takeIf { it.state == UpdateState.Available }?.version,
            onUpdate = { page = Page.Settings },
        )
        Page.Text -> TextScreen(
            onBack = { page = Page.Home },
            onGo = { Transfers.sendText(it) },
        )
        Page.Check -> {
            if (Transfers.picks.isEmpty() && !Transfers.reading) {
                LaunchedEffect(Unit) { page = Page.Home }
            }
            CheckOrPreview(
                picks = Transfers.picks,
                reading = Transfers.reading,
                previewOf = previewOf,
                onPreview = { previewOf = it },
                onBack = {
                    Transfers.clearPicks()
                    page = Page.Home
                },
                onRemove = { Transfers.remove(it) },
                onAdd = files,
                onGo = { Transfers.sendPicks() },
                onOpen = { openPick(context, it) },
                onCamera = { shotDialog = true },
                onApp = Dist.apps?.let { { page = Page.Apps } },
                preparing = Transfers.preparing,
                pickedMost = if (Transfers.picks.isEmpty()) 0 else pickedMost,
            )
        }
        Page.Apps -> {
            // Read off the main thread: a phone can have hundreds of apps. The list of
            // last time stands meanwhile, and what was installed or removed since shows after.
            LaunchedEffect(Unit) {
                Apps.known = withContext(Dispatchers.IO) { Dist.apps?.list(context).orEmpty() }
            }
            AppsScreen(
                apps = Apps.known,
                onBack = { page = appsBack() },
                icon = Dist.apps?.let { lister -> { app, px -> lister.icon(context, app, px) } },
                onPick = {
                    Transfers.addApp(Apps.picked(context, Dist.apps, it))
                    page = Page.Check
                },
            )
        }
        Page.Receive -> {
            InFront(start = { Nearby.show(context) })
            val code = Nearby.code
            val visibleAs = if (Nearby.visible) Format.safe(Prefs.shownDeviceName()) else null
            val waitingFor = Nearby.waitingFor
            if (waitingFor != null) {
                // A trusted device shows no code. Back lets it go; the device stays visible for the next one.
                WaitingForScreen(Format.safe(waitingFor).ifEmpty { stringResource(R.string.trusted_no_name) }, onBack = { Nearby.show(context) })
            } else if (code != null) {
                // Back refuses this sender; the device stays visible for the next one.
                CodeScreen(code = code, name = null, waiting = false, onSame = {}, onDiffer = {}, onBack = { Nearby.show(context) })
            } else if (noWifi) {
                NoWifiPage(onBack = { noWifi = false }, visibleAs)
            } else {
                ReceiveScreen(
                    onScan = { page = Page.Scan },
                    onPaste = ::openPaste,
                    onTab = ::goTab,
                    onHistory = ::openHistory,
                    visibleAs = visibleAs,
                    onNoWifi = { noWifi = true },
                    quiet = Nearby.quiet,
                )
            }
        }
        Page.Scan -> ScanScreen(
            cameraAllowed = cameraAllowed,
            onBack = { page = Page.Receive },
            notes = scanNotes,
            onGallery = { pickCode.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            onPaste = ::openPaste,
            camera = { modifier -> CameraScanner(modifier, onWrong = scanNotes::wrongCode, onText = ::codeRead) },
        )
        // A link that arrives starts the screen anew: the field holds that link, also when it is the one from before.
        Page.Paste -> key(arrivals) {
            PasteScreen(
                initial = prefill,
                badLink = Transfers.badLink,
                onBack = { page = Page.Receive },
                onPasted = { Transfers.badLink = false },
                onOpen = {
                    // Still in the field when the sender's side says the link is bad.
                    prefill = it
                    Transfers.receive(context, it)
                },
            )
        }
        Page.Settings -> {
            val keep = Prefs.keepHistory
            SettingsScreen(
                languageName = stringResource(
                    when (Prefs.language) {
                        "id" -> R.string.lang_id
                        "en" -> R.string.lang_en
                        else -> R.string.lang_system
                    },
                ),
                location = Storage.SHOWN_FOLDER,
                keepHistory = keep,
                deviceName = Format.safe(Prefs.shownDeviceName()),
                onDeviceName = { nameDialog = true },
                onLanguage = { languageDialog = true },
                onNotifications = { openNotificationSettings(context) },
                onLocation = { openFolder(context, "") },
                onKeepHistory = { on ->
                    Prefs.chooseHistory(on)
                    if (!on && History.entries.isNotEmpty()) historyOffDialog = true
                },
                onFeedback = { feedbackDialog = true },
                onAbout = { page = Page.About },
                onTrusted = { page = Page.Trusted },
                onWhatsNew = {
                    whatsNewFrom = Page.Settings
                    page = Page.WhatsNew
                },
                onTab = ::goTab,
                sounds = Prefs.sounds,
                onSounds = { Prefs.chooseSounds(it) },
                updates = Dist.updates?.let { u ->
                    UpdatesRow(
                        enabled = u.enabled,
                        status = updateStatus(context, u),
                        onToggle = { u.choose(context, it) },
                        onCheck = { u.checkNow(context) },
                        out = u.state == UpdateState.Available,
                        onUpdate = { openUpdate(context, u) },
                        onNotes = { u.notesUrl?.let { openLink(context, it) } },
                    )
                },
            )
        }
        Page.Trusted -> TrustedScreen(
            devices = Trusted.devices,
            onBack = { page = Page.Settings },
            onAutoAccept = { device, on -> Trusted.autoAccept(device.id, on) },
            onRemove = { untrusting = it.id },
        )
        Page.WhatsNew -> WhatsNewScreen(onAll = { page = Page.AllVersions }, onClose = { page = whatsNewFrom })
        Page.AllVersions -> AllVersionsScreen(apps = Dist.apps != null, onBack = { page = Page.WhatsNew })
        Page.About -> AboutScreen(
            version = versionText(context),
            onBack = { page = Page.Settings },
            onWebsite = { openLink(context, "https://srsendd.com/" + if (isIndonesian(context)) "id/" else "") },
            onSource = { openLink(context, "https://github.com/Sentrix-Group/srsendd") },
            onPrivacy = { openLink(context, privacyUrl(context)) },
            onLicenses = { page = Page.Licenses },
            onMadeBy = { openLink(context, "https://sentrixgroup.id") },
        )
        Page.Licenses -> {
            // The index is small. A text is read when it is opened, one at a time:
            // all of them together do not fit the heap of a small device.
            val packages by produceState<List<LicencePackage>?>(null) {
                value = withContext(Dispatchers.IO) {
                    try {
                        readLicenceIndex(context.assets.open("licenses/index.json").bufferedReader().use { it.readText() })
                    } catch (_: Exception) {
                        emptyList()
                    }
                }
            }
            val list = rememberLazyListState()
            val open = licenceOpen
            if (open == null) {
                LicensesScreen(
                    packages,
                    licenceQuery,
                    onQuery = { licenceQuery = it },
                    onOpen = { licenceOpen = it },
                    onBack = {
                        licenceQuery = ""
                        page = Page.About
                    },
                    state = list,
                )
            } else {
                val lines by produceState<List<String>?>(null, open) {
                    value = if (open.text.isEmpty()) {
                        emptyList()
                    } else {
                        withContext(Dispatchers.IO) {
                            try {
                                context.assets.open("licenses/texts/" + open.text).bufferedReader().use { it.readLines() }
                            } catch (_: Exception) {
                                emptyList()
                            }
                        }
                    }
                }
                LicenceTextScreen(open, lines, onBack = { licenceOpen = null })
            }
        }
        Page.History -> HistoryScreen(
            entries = History.entries,
            onBack = { page = historyFrom },
            onOpen = {
                detailsOf = it.id
                page = Page.Details
            },
            onDelete = { deleting = it.id },
            onClearAll = { clearAllDialog = true },
        )
        Page.Details -> {
            val entry = History.entries.firstOrNull { it.id == detailsOf }
            if (entry == null) {
                // Deleted while it was open.
                LaunchedEffect(Unit) { page = Page.History }
            } else {
                val received = !entry.sent
                val facts = buildList {
                    add(stringResource(R.string.fact_contents) to whatText(entry.files.toLong(), entry.text))
                    add(stringResource(R.string.fact_when) to remember(entry.at) { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(entry.at)) })
                    entry.peer?.let { add(stringResource(R.string.fact_device) to Format.safe(it)) }
                    if (entry.auto) add(stringResource(R.string.fact_accepted) to stringResource(R.string.fact_accepted_auto))
                    add(stringResource(R.string.fact_size) to Format.bytes(entry.bytes))
                    entry.route?.let { add(stringResource(R.string.fact_via) to routeName(it)) }
                    if (entry.millis > 0) add(stringResource(R.string.fact_time) to tookText(entry.millis))
                    if (received && !entry.text) add(stringResource(R.string.fact_location) to Storage.shownFolder(entry.paths))
                }
                HistoryDetailsScreen(
                    entry = entry,
                    facts = facts,
                    onBack = { page = Page.History },
                    onOpenFile = if (received && entry.outcome == Outcome.Done) ({ openReceived(context, it.name) }) else null,
                    onOpenFolder = if (received && !entry.text) ({ openFolder(context, Storage.folderOf(entry.paths)) }) else null,
                )
            }
        }
        Page.Camera -> ProblemScreen(
            barTitle = stringResource(if (cameraFrom == Page.Receive) R.string.receive_title else R.string.camera),
            view = ProblemView(
                Icons.camera,
                stringResource(R.string.camera_title),
                stringResource(if (cameraFrom == Page.Receive) R.string.camera_text else R.string.camera_text_shot),
                stringResource(R.string.open_settings),
                stringResource(if (cameraFrom == Page.Receive) R.string.paste_link else R.string.back),
            ),
            detail = null,
            onClose = { page = cameraFrom },
            onMain = {
                context.startActivity(
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            },
            onOther = {
                if (cameraFrom == Page.Receive) {
                    prefill = ""
                    Transfers.badLink = false
                    page = Page.Paste
                } else {
                    page = cameraFrom
                }
            },
        )
    }
}

/** How many photos and videos the system's picker gives at once, or null where it cannot be asked. */
internal fun pickLimit(): Int? =
    if (android.os.Build.VERSION.SDK_INT >= 33) android.provider.MediaStore.getPickImagesMaxLimit() else null

/** How long a transfer took, in the largest two units. */
@Composable
private fun tookText(millis: Long): String {
    val (h, m, s) = Format.parts(millis)
    return when {
        h > 0 -> stringResource(R.string.time_taken_hours, h, m)
        m > 0 -> stringResource(R.string.time_taken_minutes, m, s)
        else -> stringResource(R.string.time_taken_seconds, s)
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

/** The app's words for a warning of the library, by its number (see `warned` in the Rust library). */
internal fun warningText(what: Int): Int? = when (what) {
    1 -> R.string.warn_no_internet
    2 -> R.string.warn_skipped
    3 -> R.string.warn_not_marked
    4 -> R.string.warn_receiver_stopped
    5 -> R.string.warn_receiver_lost
    else -> null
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
        // A warning the app has no words for is left out: the library's own are English, for a command line.
        if (entry is Entry.Warning && warningText(entry.what) == null) continue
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
            // No internet is how a hotspot works, not a fault: a line like the others.
            is Entry.Warning -> Line(stringResource(warningText(entry.what) ?: R.string.log_connecting), "", if (entry.what == 1) Colors.Text else Colors.Orange)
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
    val again = stringResource(if (s.continuable()) R.string.continue_label else R.string.try_again)
    return when (kind) {
        Problem.Stopped -> ProblemView(Icons.wifi, stringResource(R.string.stopped_title), stringResource(R.string.stopped_text), again, close)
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
        Problem.Busy -> ProblemView(Icons.hand, stringResource(R.string.busy_title), stringResource(R.string.busy_text), stringResource(R.string.scan_again), close)
        Problem.Released -> ProblemView(Icons.hand, stringResource(R.string.released_title), stringResource(R.string.released_text), stringResource(R.string.scan_again), close)
        Problem.Cancelled -> ProblemView(Icons.hand, stringResource(R.string.cancelled_title), stringResource(R.string.cancelled_text), again, close)
        Problem.Damaged -> ProblemView(Icons.disk, stringResource(R.string.damaged_title), stringResource(R.string.damaged_text), again, close)
        else -> ProblemView(Icons.wifi, stringResource(R.string.failed_title), stringResource(R.string.failed_text), again, close)
    }
}

/** An app as a file: the system installs it, and not when this app asks. */
internal fun isAppFile(name: String?): Boolean =
    name != null && (name.endsWith(".apk", ignoreCase = true) || name.endsWith(".apks", ignoreCase = true))

/** "Update": the APK of the version found opens in the browser. */
private fun openUpdate(context: Context, u: SelfUpdate) {
    val url = u.apkUrl ?: return
    android.util.Log.i("srsendd-update", "opening $url")
    openLink(context, url)
}

/** One file opens in the app that handles it; several open the folder they are in. */
private fun openPublished(context: Context, uris: List<Uri>, names: List<String>) {
    if (uris.size != 1) {
        openFolder(context, Storage.folderOf(names))
        return
    }
    // The system does not open an app file from this app: the person installs it from the folder.
    if (isAppFile(names.singleOrNull())) {
        openFolder(context, Storage.folderOf(names))
        Toast.makeText(context, R.string.app_file_hint, Toast.LENGTH_LONG).show()
        return
    }
    val mime = context.contentResolver.getType(uris[0])
    val media = Storage.mediaUri(uris[0], mime)
    // Not every system lists the file there: then the address in Download is used.
    val uri = if (media != uris[0] && context.contentResolver.getType(media) == mime) media else uris[0]
    val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, mime ?: "*/*")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    try {
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, R.string.no_app_for_file, Toast.LENGTH_LONG).show()
    }
}

/**
 * A file on the check screen opens in the app that handles it, with the read
 * permission this app was given for it passed on. When no app takes it, or
 * the permission may not be passed on, a line says so.
 */
internal fun openPick(context: Context, pick: Pick) {
    val item = if (pick.folder) null else pick.items.singleOrNull()
    val uri = item?.uri ?: return
    if (isAppFile(item.path)) {
        Toast.makeText(context, R.string.app_file_no_open, Toast.LENGTH_LONG).show()
        return
    }
    val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, item.mime ?: "*/*")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
        context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, R.string.no_app_for_file, Toast.LENGTH_LONG).show()
    } catch (_: SecurityException) {
        Toast.makeText(context, R.string.no_app_for_file, Toast.LENGTH_LONG).show()
    }
}

private fun findActivity(context: Context): android.app.Activity? {
    var c = context
    while (c is android.content.ContextWrapper) {
        if (c is android.app.Activity) return c
        c = c.baseContext
    }
    return null
}

private fun updateStatus(context: Context, u: SelfUpdate): String = when (u.state) {
    UpdateState.Idle -> context.getString(R.string.updates_idle)
    UpdateState.Checking -> context.getString(R.string.updates_checking)
    UpdateState.UpToDate -> context.getString(R.string.updates_up_to_date)
    UpdateState.Available -> context.getString(R.string.updates_out, u.version ?: "")
    UpdateState.Failed -> context.getString(updateFailureText(u.failure))
}

/** The version of the app alone, for the feedback mail. */
private fun appVersion(context: Context): String = try {
    context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "?"
} catch (_: Exception) {
    "?"
}

private fun versionText(context: Context): String {
    val name = try {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "?"
    } catch (_: Exception) {
        "?"
    }
    // One version: the app and the engine inside it are built from the same one.
    return name
}

private fun isIndonesian(context: Context): Boolean =
    context.resources.configuration.locales[0].language.let { it == "in" || it == "id" }

private fun privacyUrl(context: Context): String =
    "https://srsendd.com/" + (if (isIndonesian(context)) "id/" else "") + "privacy/"

private fun openLink(context: Context, url: String) {
    try {
        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, R.string.open_failed, Toast.LENGTH_LONG).show()
    }
}

private fun openNotificationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
        context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, R.string.open_failed, Toast.LENGTH_LONG).show()
    }
}

/**
 * What shows Download/srsendd (or a folder below it) in the files app. It
 * grants nothing: the folder is not this app's to grant, and with a grant
 * flag Android refuses the start.
 */
internal fun folderIntent(below: String): Intent {
    val path = "Download/srsendd" + if (below.isEmpty()) "" else "/$below"
    val document = android.provider.DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:$path")
    return Intent(Intent.ACTION_VIEW).setDataAndType(document, "vnd.android.document/directory").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
}

/** Opens Download/srsendd (or a folder below it) in the files app, or the downloads list. */
private fun openFolder(context: Context, below: String) {
    try {
        context.startActivity(folderIntent(below))
    } catch (_: Exception) {
        try {
            context.startActivity(Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: Exception) {
            Toast.makeText(context, R.string.open_failed, Toast.LENGTH_LONG).show()
        }
    }
}

/** One received file, named below Download/srsendd, opens in its app; says so if it is gone. */
private fun openReceived(context: Context, name: String) {
    val uri = Storage.uriOf(context, name)
    when {
        uri != null -> openPublished(context, listOf(uri), listOf(name))
        // There, but the system does not know it as a file to open: its folder shows it.
        File(Storage.downloads(), name).exists() -> openFolder(context, name.substringBeforeLast('/', ""))
        else -> Toast.makeText(context, R.string.history_gone, Toast.LENGTH_LONG).show()
    }
}

/** The hotspot page first. Not every maker has it, and the first two have no public name in the SDK. */
internal val HOTSPOT_SETTINGS = listOf(
    "com.android.settings.WIFI_TETHER_SETTINGS",
    "android.settings.TETHER_SETTINGS",
    android.provider.Settings.ACTION_WIRELESS_SETTINGS,
    android.provider.Settings.ACTION_SETTINGS,
)

internal val WIFI_SETTINGS = listOf(android.provider.Settings.ACTION_WIFI_SETTINGS, android.provider.Settings.ACTION_SETTINGS)

/** Opens the first of these pages that this phone has and lets the app open. */
internal fun openSettings(context: Context, pages: List<String>) {
    for (page in pages) {
        try {
            context.startActivity(Intent(page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return
        } catch (_: Exception) {
            // Not there, or closed to other apps: the next one.
        }
    }
}
