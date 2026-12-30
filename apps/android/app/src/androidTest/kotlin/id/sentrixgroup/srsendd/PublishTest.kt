package id.sentrixgroup.srsendd

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

/**
 * Publishing finished files: a move (same file, no copy) where Android allows
 * it, a copy otherwise, and never a replaced file. Records which one ran.
 */
class PublishTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Before
    @After
    fun clean() {
        Storage.scanning = Storage::scanRuns
        Storage.downloads().deleteRecursively()
        Storage.staging(context).deleteRecursively()
    }

    private fun staged(name: String, text: String): File =
        File(Storage.staging(context), "sub").apply { mkdirs() }.let { File(it, name).apply { writeText(text) } }

    @Test
    fun publishedFilesAreMovedWhenPossibleAndNeverReplaced() {
        val move = Storage.canMove(context)
        val first = staged("probe.txt", "first")
        val one = Storage.publish(context, under = "").single()
        assertEquals("sub/probe.txt", one.name)
        if (move) {
            val now = File(Storage.downloads(), "sub/probe.txt")
            assertTrue("it is in Download/srsendd", now.exists())
            // moveInto renames atomically or fails: it never copies, so reaching here means no second copy.
            assertTrue("moved into place with its content", now.readText() == "first")
            assertTrue("it is known to MediaStore", one.uri != null)
        }
        assertTrue("nothing left in staging", Storage.pending(context).isEmpty())

        // The same name again: the first file must stay as it was.
        staged("probe.txt", "second")
        val two = Storage.publish(context, under = "").single()
        assertTrue("a different name", two.name != "sub/probe.txt")
        val texts = Storage.downloads().walkTopDown().filter { it.isFile }.map { it.readText() }.toList()
        if (move) assertEquals(setOf("first", "second"), texts.toSet())
        val line = "PUBLISH move=$move api=${android.os.Build.VERSION.SDK_INT} second=${two.name} moveError=${Storage.lastMoveError}"
        println(line)
        File(File(context.filesDir, "out").apply { mkdirs() }, "publish.txt").writeText(line + "\n")
    }

    /** In the folder of the day the file is known to the system, and its folder is the one to open. */
    @Test
    fun aFileGoesIntoTheFolderOfTheDay() {
        staged("probe.txt", "today")
        val one = Storage.publish(context, under = "2026-12-30/").single()
        assertEquals("2026-12-30/sub/probe.txt", one.name)
        assertTrue("it is known to MediaStore", Storage.uriOf(context, one.name) != null)
        if (Storage.canMove(context)) assertEquals("2026-12-30", Storage.folderOf(listOf(one.name)))
    }

    /** The address a gallery gets for a received picture is that picture. */
    @Test
    fun aPictureIsFoundAmongThePictures() {
        val picture = android.graphics.Bitmap.createBitmap(3, 2, android.graphics.Bitmap.Config.ARGB_8888)
        val file = staged("probe.png", "")
        file.outputStream().use { picture.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        val one = Storage.publish(context, under = "").single()
        val uri = requireNotNull(Storage.uriOf(context, one.name))
        val media = Storage.mediaUri(uri, context.contentResolver.getType(uri))
        assertTrue("among the pictures: $media", "/images/" in media.toString())
        assertEquals("image/png", context.contentResolver.getType(media))
        val shown = context.contentResolver.openInputStream(media).use { android.graphics.BitmapFactory.decodeStream(it) }
        assertEquals(3 to 2, shown.width to shown.height)
    }

    /** Android forgets who made a file that is moved while it looks through the storage. */
    @Test
    fun aFilePublishedDuringAScanCanStillBeOpened() {
        assumeTrue(Storage.canMove(context))
        // Many files, so that the scan takes a while.
        val many = File(Storage.downloads(), "many").apply { mkdirs() }
        repeat(1500) { File(many, "$it.txt").writeText("x") }
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        repeat(8) { round ->
            staged("scan$round.txt", "round $round")
            val scan = kotlin.concurrent.thread {
                automation.executeShellCommand("content call --uri content://media --method scan_volume --arg external_primary")
                    .use { android.os.ParcelFileDescriptor.AutoCloseInputStream(it).readBytes() }
            }
            val end = System.currentTimeMillis() + 10_000
            while (!Storage.scanRuns(context) && scan.isAlive && System.currentTimeMillis() < end) Thread.sleep(5)
            val one = Storage.publish(context, under = "").single()
            scan.join()
            val uri = requireNotNull(Storage.uriOf(context, one.name)) { "round $round: not known as ours any more" }
            assertEquals("round $round", context.contentResolver.openInputStream(uri)!!.use { it.readBytes().decodeToString() })
        }
    }

    /** During a scan a file is added as new, which the scan leaves alone. */
    @Test
    fun duringAScanAFileIsCopiedAndNothingStaysBehind() {
        Storage.scanning = { true }
        // A name of its own: on API 29 the cleaning does not reach a copied file.
        staged("copied.txt", "copied")
        val one = Storage.publish(context, under = "").single()
        assertEquals("sub/copied.txt", one.name)
        assertEquals("copied", context.contentResolver.openInputStream(one.uri!!)!!.use { it.readBytes().decodeToString() })
        assertTrue("nothing left in staging", Storage.pending(context).isEmpty())
    }

    @Test
    fun theRoomNeededDependsOnTheWay() {
        val bytes = 1000L
        val expected = if (Storage.canMove(context)) bytes else bytes * 2
        assertEquals(expected, Storage.neededFor(bytes, Storage.canMove(context)))
    }
}
