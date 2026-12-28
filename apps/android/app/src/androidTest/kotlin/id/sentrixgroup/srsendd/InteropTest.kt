package id.sentrixgroup.srsendd

import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import java.io.File
import java.security.MessageDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/**
 * The app against the Linux command line. apps/android/scripts/interop.sh starts the
 * other side and hands over tickets in files, never in arguments or logs.
 */
class InteropTest {
    @get:Rule val compose = createEmptyComposeRule()

    /** The camera dialog would cover the screen; the scanner itself is not what these tests are about. */
    @get:Rule val camera: GrantPermissionRule = GrantPermissionRule.grant(
        *(
            listOf(android.Manifest.permission.CAMERA) +
                // The notification question would sit on top of the app at the first transfer.
                (if (android.os.Build.VERSION.SDK_INT >= 33) listOf(android.Manifest.permission.POST_NOTIFICATIONS) else emptyList())
            ).toTypedArray(),
    )

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val shared = File("/data/local/tmp")
    /** The app's own files dir: the script reads it with run-as, which works on every Android version. */
    private val mine: File = File(context.filesDir, "out").apply { mkdirs() }

    @Before fun fresh() = Transfers.clear()

    /** The screen as the test sees it, with anything that looks like a ticket blanked out. */
    private fun screenTree(): String =
        runCatching { compose.onRoot().printToString(maxDepth = 8) }
            .getOrElse { "no tree: $it" }
            .replace(Regex("srs\\d*endpoint[A-Za-z0-9]+"), "<ticket>")

    private fun wait(tag: String, seconds: Long = 120) {
        try {
            compose.waitUntil(seconds * 1000) {
                // The emulator's Wi-Fi goes away now and then, and the app then asks about mobile data.
                if (Transfers.mobileQuestion != null) {
                    println("NOTE: the emulator fell to mobile data, the test said yes")
                    compose.runOnUiThread { Transfers.continueOnMobile() }
                }
                // Coming back from the background the app has no screen for a moment, and asking then throws.
                runCatching { compose.onAllNodes(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }.getOrDefault(false)
            }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            // Say what the app was doing, so that a timeout is not a mystery. No ticket is printed.
            val s = Transfers.current
            val state = if (s == null) "no transfer (badLink=${Transfers.badLink}, tab=${compose.onAllNodes(androidx.compose.ui.test.hasTestTag("receive")).fetchSemanticsNodes().isNotEmpty()})" else
                "phase=${s.phase} connected=${s.connected} reconnecting=${s.reconnecting} offer=${s.offer != null} done=${s.done} total=${s.total} failure=${s.failure} " +
                    "log=${s.log.joinToString(",") { (it as? Entry.Warning)?.let { w -> "Warning(${w.text})" } ?: it::class.simpleName.toString() }}"
            throw AssertionError("no \"$tag\" after $seconds s; the app: $state\n${screenTree()}", e)
        }
    }

    /** The link is not text on the screen (a QR is), so read it from the transfer. */
    private fun waitForTicket(seconds: Long = 120): String {
        try {
            compose.waitUntil(seconds * 1000) { Transfers.current?.ticket != null }
        } catch (e: androidx.compose.ui.test.ComposeTimeoutException) {
            // What the screen showed, so that a silent timeout is not a mystery.
            val s = Transfers.current
            throw AssertionError("no ticket after $seconds s; transfer=${if (s == null) "none" else "phase=${s.phase} failure=${s.failure}"}\n${screenTree()}", e)
        }
        return Transfers.link(Transfers.current!!.ticket!!)
    }

    private fun published(): List<android.net.Uri> {
        val uris = ArrayList<Uri>()
        context.contentResolver.query(
            MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            arrayOf(MediaStore.MediaColumns._ID),
            "relative_path LIKE ?",
            arrayOf("Download/srsendd/%"),
            null,
        )?.use { c ->
            while (c.moveToNext()) {
                uris += android.content.ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, c.getLong(0))
            }
        }
        return uris
    }

    private fun cleanPublished() {
        for (u in published()) context.contentResolver.delete(u, null, null)
        Storage.downloads().deleteRecursively()
        Storage.staging(context).deleteRecursively()
    }

    /** SHA-256 of everything published into Download/srsendd, by hash to name. */
    private fun publishedHashes(): Map<String, String> {
        compose.waitUntil(120_000) { Transfers.current?.let { !it.publishing && it.publishedNames.isNotEmpty() } == true }
        val direct = Storage.downloads().walkTopDown().filter { it.isFile }.associate { f -> sha256(f) to f.name }
        return direct + published().associate { u ->
            val digest = MessageDigest.getInstance("SHA-256")
            context.contentResolver.openInputStream(u)!!.use { input ->
                val buffer = ByteArray(1 shl 16)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    digest.update(buffer, 0, n)
                }
            }
            val name = context.contentResolver.query(u, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)
                ?.use { c -> c.moveToFirst(); c.getString(0) }.orEmpty()
            digest.digest().joinToString("") { "%02x".format(it) } to name
        }
    }

    private fun sha256(f: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        f.inputStream().use { input ->
            val buffer = ByteArray(1 shl 16)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    /** The CLI offers; this app accepts and the bytes arrive intact. */
    @Test
    fun receivesFromTheCommandLine() {
        val ticket = File(shared, "srsendd-ticket")
        assumeTrue("no ticket handed over", ticket.exists())
        val expected = File(shared, "srsendd-expect").readLines().filter { it.isNotBlank() }
            .associate { it.substringBefore("  ") to it.substringAfter("  ") }
        cleanPublished()
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            accept()
            wait("done", 300)
            val got = publishedHashes()
            assertEquals(expected.keys, got.keys)
            for ((hash, name) in expected) assertEquals(name, got[hash])
        }
    }

    /** This app offers files through a share; the CLI receives them intact. */
    @Test
    fun sendsToTheCommandLine() {
        assumeTrue("not run by the interop script", File(shared, "srsendd-send").exists())
        // Files in the system's download collection, shared by their media
        // URIs: what a gallery or a file manager hands over.
        val names = listOf("small.txt", "bigger.bin", "ünï cödé.txt")
        val uris = ArrayList<Uri>()
        val sums = ArrayList<String>()
        for (name in names) {
            val digest = MessageDigest.getInstance("SHA-256")
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, name)
                put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream")
                put(MediaStore.Downloads.RELATIVE_PATH, "Download/srsendd-test")
            }
            val uri = requireNotNull(context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
            context.contentResolver.openOutputStream(uri)!!.use { out ->
                fun put(bytes: ByteArray) {
                    digest.update(bytes)
                    out.write(bytes)
                }
                when (name) {
                    "small.txt" -> put("hello from the phone\n".toByteArray())
                    "bigger.bin" -> {
                        val chunk = ByteArray(1 shl 20) { (it * 31 + 7).toByte() }
                        repeat(64) { put(chunk) }
                    }
                    else -> put("non-ascii name".toByteArray())
                }
            }
            uris += uri
            sums += digest.digest().joinToString("") { "%02x".format(it) } + "  " + name
        }
        File(mine, "sent.sha256").writeText(sums.joinToString("\n") + "\n")
        val intent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_SEND_MULTIPLE
            type = "*/*"
            putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
        }
        ActivityScenario.launch<MainActivity>(intent).use {
            val link = waitForTicket()
            assertTrue("a link", link.isNotEmpty())
            File(mine, "ticket").writeText(link)
            wait("done", 300)
            compose.onNodeWithTag("done").assertExists()
            assertEquals(Phase.Done, Transfers.current?.phase)
            assertEquals(3L, Transfers.current?.files)
        }
        for (uri in uris) context.contentResolver.delete(uri, null, null)
    }

    /** A text goes out as a text. */
    @Test
    fun sendsATextToTheCommandLine() {
        assumeTrue("not run by the interop script", File(shared, "srsendd-send-text").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithTag("choice-text").performClick()
            compose.onNodeWithTag("text-input").performTextInput("a text from the phone")
            // The keyboard slides in and moves the page, as in startReceiving().
            stopsMoving("make-link")
            compose.onNodeWithTag("make-link").performClick()
            File(mine, "ticket").writeText(waitForTicket())
            wait("done", 120)
        }
    }

    @Test
    fun onlyOtherAppsContentUrisAreAccepted() {
        val own = Uri.parse("content://${context.packageName}.files/x")
        assertEquals(false, Transfers.allowed(context, own))
        assertEquals(false, Transfers.allowed(context, Uri.parse("file:///etc/hosts")))
        assertEquals(false, Transfers.allowed(context, Uri.parse("content://${context.packageName}.debug.files/x")))
        assertEquals(true, Transfers.allowed(context, Uri.parse("content://media/external/downloads/1")))
    }

    // ---- Scenarios the script sets up with a flag file --------------------------------

    private fun flag(name: String) = File(shared, "srsendd-$name")

    /** Opens the receive tab, pastes the ticket the script left, and presses the button. */
    private fun startReceiving() {
        val ticket = File(shared, "srsendd-ticket").readText().trim()
        compose.onNodeWithTag("tab-receive").performClick()
        compose.onNodeWithTag("receive-paste").performClick()
        compose.onNodeWithTag("ticket-input").performTextInput(ticket)
        // Typing opens the keyboard, which moves the page while it slides in. A tap
        // is made at the place the button was when the test looked, so it waits
        // until the button has stopped moving, as a person would.
        stopsMoving("receive")
        compose.onNodeWithTag("receive").performClick()
    }

    /**
     * Waits for the offer and accepts it. The keyboard that was open for the link
     * slides away while the offer comes up, and the buttons move with the page: a
     * tap made at once can land where the button no longer is (issue #141).
     */
    private fun accept(seconds: Long = 120) {
        wait("accept", seconds)
        stopsMoving("accept")
        compose.onNodeWithTag("accept").performClick()
    }

    /**
     * Waits until the node has been in the same place on the screen for three
     * looks, 100 ms apart. The place in the window is not enough: the keyboard
     * moves the whole window, and the node stays where it was inside it.
     */
    private fun stopsMoving(tag: String) {
        var last: androidx.compose.ui.geometry.Rect? = null
        var same = 0
        compose.waitUntil(10_000) {
            val node = compose.onNodeWithTag(tag).fetchSemanticsNode()
            val now = androidx.compose.ui.geometry.Rect(
                node.positionOnScreen,
                androidx.compose.ui.geometry.Size(node.size.width.toFloat(), node.size.height.toFloat()),
            )
            same = if (now == last) same + 1 else 0
            last = now
            Thread.sleep(100)
            same >= 3
        }
    }

    private fun staged(): List<File> = Storage.pending(context)

    @Test
    fun declinesAnOfferAndWritesNothing() {
        assumeTrue("not run by the interop script", flag("decline").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            wait("decline")
            stopsMoving("decline")
            compose.onNodeWithTag("decline").performClick()
            compose.waitUntil(30_000) { Transfers.current == null }
            assertEquals(emptyList<File>(), staged())
        }
    }

    @Test
    fun cancelsWhileReceivingAndKeepsNothingPublished() {
        assumeTrue("not run by the interop script", flag("cancel").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            accept()
            compose.waitUntil(120_000) { Transfers.current?.let { s -> s.phase == Phase.Running && s.percent >= 3 } == true }
            compose.onNodeWithTag("stop").performClick()
            wait("confirm-cancel")
            compose.onNodeWithTag("confirm-cancel").performClick()
            // The sender may still be waiting: the app offers to continue instead of going home.
            wait("problem-title")
            val session = Transfers.current!!
            assertEquals(Native.STOPPED, session.failure)
            assertTrue("it can be continued", session.continuable())
            assertEquals("no finished file", emptyList<File>(), staged())
            compose.onNodeWithTag("problem-other").performClick()
            compose.waitUntil(30_000) { Transfers.current == null }
        }
    }

    @Test
    fun anOfferThatDoesNotFitIsToldBeforeAnythingIsWritten() {
        assumeTrue("not run by the interop script", flag("full").exists())
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            accept()
            wait("problem-title")
            val session = Transfers.current!!
            assertTrue("declined here", session.declinedHere)
            assertTrue("needs more than is free", session.neededBytes > session.freeBytes)
            assertEquals(emptyList<File>(), staged())
        }
    }

    /** Two phases: the script kills the app after the first, then runs the second. */
    @Test
    fun aTransferResumesAfterTheAppIsKilled() {
        assumeTrue("not run by the interop script", flag("resume").exists())
        val phase = File(shared, "srsendd-phase").readText().trim()
        if (phase == "first") cleanPublished()
        val expected = File(shared, "srsendd-expect").readLines().filter { it.isNotBlank() }
            .associate { it.substringBefore("  ") to it.substringAfter("  ") }
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            accept(240)
            if (phase == "first") {
                // Report progress until the script kills this process.
                compose.waitUntil(600_000) {
                    File(mine, "progress").writeText((Transfers.current?.percent ?: 0).toString())
                    false
                }
            }
            wait("done", 600)
            val resumed = Transfers.current!!.log.filterIsInstance<Entry.Resumed>().firstOrNull()
            assertNotNull("it resumed", resumed)
            assertTrue("from a byte count above zero", resumed!!.bytes > 0)
            File(mine, "resumed-from").writeText(resumed.bytes.toString())
            assertEquals("every byte arrived intact", expected.keys, publishedHashes().keys)
        }
    }

    /** The app goes to the background mid transfer and comes back: it kept running. */
    @Test
    fun aTransferRunsOnInTheBackground() {
        assumeTrue("not run by the interop script", flag("background").exists())
        cleanPublished()
        val device = androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        ActivityScenario.launch(MainActivity::class.java).use {
            startReceiving()
            accept()
            compose.waitUntil(120_000) { Transfers.current?.phase == Phase.Running }
            val before = Transfers.current!!.done
            device.pressHome()
            Thread.sleep(4000)
            val during = Transfers.current!!.done
            assertTrue("it moved on while in the background", during > before || Transfers.current!!.phase == Phase.Done)
            context.startActivity(
                context.packageManager.getLaunchIntentForPackage(context.packageName)!!.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            wait("done", 300)
            val expected = File(shared, "srsendd-expect").readLines().filter { it.isNotBlank() }
                .associate { it.substringBefore("  ") to it.substringAfter("  ") }
            assertEquals(expected.keys, publishedHashes().keys)
        }
    }

    // ---- Without another side ---------------------------------------------------------

    private fun shareText(text: String) = Intent(context, MainActivity::class.java).apply {
        action = Intent.ACTION_SEND
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, text)
    }

    @Test
    fun sharedTextGoesStraightToTheLink() {
        ActivityScenario.launch<MainActivity>(shareText("a shared text")).use {
            waitForTicket(60)
            compose.waitUntil(30_000) { Transfers.current?.offer != null }
            assertEquals(true, Transfers.current?.offer?.text)
            // First the list of devices nearby, then the link.
            compose.onNodeWithTag("show-qr").performClick()
            compose.onNodeWithTag("copy-link").assertIsDisplayed()
        }
    }

    @Test
    fun rotationKeepsTheTransferAndItsLink() {
        ActivityScenario.launch<MainActivity>(shareText("rotation")).use { scenario ->
            val link = waitForTicket(60)
            compose.onNodeWithTag("show-qr").performClick()
            scenario.recreate()
            compose.onNodeWithTag("copy-link").assertIsDisplayed()
            assertEquals(link, Transfers.link(Transfers.current!!.ticket!!))
        }
    }
}
