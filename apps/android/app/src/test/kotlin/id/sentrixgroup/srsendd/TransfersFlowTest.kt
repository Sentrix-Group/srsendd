package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Remembers what the app asked the library to do. */
private class FakeEngine : Engine {
    val sent = ArrayList<List<String>>()
    val texts = ArrayList<String?>()
    val received = ArrayList<String>()
    val stopped = ArrayList<Long>()
    private var next = 1L

    override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
        sent += paths.toList()
        texts += text
        return next++
    }

    override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String): Long {
        received += ticket
        return next++
    }

    override fun answer(handle: Long, accept: Boolean) {}

    override fun stop(handle: Long) {
        stopped += handle
    }

    val released = ArrayList<Long>()

    override fun release(handle: Long) {
        released += handle
    }
}

class TransfersFlowTest {
    private lateinit var engine: FakeEngine
    private lateinit var root: File

    private fun pick(name: String, temp: File? = null) = Pick(name, false, listOf(Item(name, 10, 0, temp) { -1 }))

    @Before
    fun setUp() {
        engine = FakeEngine()
        Transfers.engine = engine
        Transfers.onMain = { it() }
        Transfers.onWorker = { it() }
        Transfers.free = { Long.MAX_VALUE }
        root = Files.createTempDirectory("srsendd-test").toFile()
        Transfers.sendRoot = File(root, "send").apply { mkdirs() }
        Transfers.shotRoot = File(root, "shots").apply { mkdirs() }
        Transfers.pendingShot = null
        Transfers.clear()
        Transfers.clearPicks()
        Transfers.busy = false
    }

    @After
    fun tearDown() {
        Transfers.clear()
        Transfers.clearPicks()
        root.deleteRecursively()
    }

    // 1. A share sends only what was shared.
    @Test
    fun aShareDoesNotSendWhatWasLeftOnTheCheckScreen() {
        Transfers.collected(listOf(pick("old.jpg")), emptyList(), thenSend = false)
        assertEquals(1, Transfers.picks.size)
        Transfers.collected(listOf(pick("shared.jpg")), emptyList(), thenSend = true)
        assertEquals(listOf(listOf("shared.jpg")), engine.sent)
        assertEquals("the old pick is still there, unsent", listOf("old.jpg"), Transfers.picks.map { it.label })
    }

    // A text has a limit in the engine: it is not offered when it is over it.
    @Test
    fun aTextThatIsTooLongIsNotOffered() {
        assertNotNull("as long as the engine takes", Transfers.sendText("a".repeat(32 * 1024)))
        Transfers.clear()
        engine.texts.clear()
        assertNull(Transfers.sendText("a".repeat(32 * 1024 + 1)))
        // Counted in bytes, as the engine does.
        assertNull(Transfers.sendText("\u00e9".repeat(16 * 1024 + 1)))
        assertEquals("nothing was started", emptyList<String?>(), engine.texts)
    }

    // A receive is done when its files are in Download, and says which could not go there.
    @Test
    fun aReceiveIsDoneWhenItsFilesAreInPlace() {
        val place = Transfers.place
        val work = ArrayList<() -> Unit>()
        try {
            Transfers.onWorker = { work += it }
            var left = 1
            Transfers.place = { Transfers.Placed(listOf(Storage.Published(if (left == 1) "a.txt" else "b.txt", null, 1)), left) }
            Transfers.beginReceive("srs1abc", "/o", "/d")
            val s = requireNotNull(Transfers.current)
            s.apply(Native.PROGRESS, null, null, 2, 2)
            s.apply(Native.DONE, null, null, 2, 2)
            assertEquals("not done while files are put in place", Phase.Running, s.phase)
            assertTrue(s.publishing)
            assertFalse("and it does not look like a lost sender", s.stalled(Long.MAX_VALUE))
            work.removeAt(0)()
            assertEquals(Phase.Done, s.phase)
            assertEquals(1, s.unplaced)
            assertEquals(listOf("a.txt"), s.publishedNames)
            left = 0
            Transfers.placeAgain()
            work.removeAt(0)()
            assertEquals(0, s.unplaced)
            assertEquals(listOf("a.txt", "b.txt"), s.publishedNames)
            assertFalse(s.publishing)
            // Nothing is left: a second tap does nothing.
            Transfers.placeAgain()
            assertTrue(work.isEmpty())
        } finally {
            Transfers.place = place
            Transfers.onWorker = { it() }
        }
    }

    /** A receive that was accepted and then stopped, with the sessions whose files were put into Download since. */
    private fun stoppedReceive(placed: MutableList<Session>): Session {
        Transfers.place = { session ->
            placed += session
            Transfers.Placed(emptyList(), 0)
        }
        Transfers.beginReceive("srs1abc", "/o", "/d")
        val s = requireNotNull(Transfers.current)
        s.apply(Native.ACCEPTED, null, null, 0, 0)
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        return s
    }

    // A receive that was stopped may have finished some files. When it is left they go
    // into Download: nothing would show them later.
    @Test
    fun theFinishedFilesOfAStoppedReceiveArePlacedWhenItIsLeft() {
        val place = Transfers.place
        try {
            val placed = ArrayList<Session>()
            val s = stoppedReceive(placed)
            assertTrue("not while it can still be continued", placed.isEmpty())
            Transfers.clear()
            assertEquals(listOf(s), placed)
        } finally {
            Transfers.place = place
        }
    }

    @Test
    fun theyArePlacedWhenAnotherTransferTakesItsPlace() {
        val place = Transfers.place
        try {
            val placed = ArrayList<Session>()
            val s = stoppedReceive(placed)
            assertNotNull(Transfers.sendText("hello"))
            assertEquals(listOf(s), placed)
        } finally {
            Transfers.place = place
        }
    }

    // The engine goes on from the files in the staging folder: they stay there.
    @Test
    fun aReceiveThatIsContinuedKeepsItsFilesWhereTheyAre() {
        val place = Transfers.place
        try {
            val placed = ArrayList<Session>()
            stoppedReceive(placed)
            assertTrue(Transfers.retry("/o", "/d"))
            assertTrue(placed.isEmpty())
        } finally {
            Transfers.place = place
        }
    }

    // Nothing was written for an offer that was never accepted, and a send has nothing to place.
    @Test
    fun nothingIsPlacedForAReceiveThatNeverBeganOrForASend() {
        val place = Transfers.place
        try {
            val placed = ArrayList<Session>()
            Transfers.place = { session ->
                placed += session
                Transfers.Placed(emptyList(), 0)
            }
            Transfers.beginReceive("srs1abc", "/o", "/d")
            requireNotNull(Transfers.current).apply(Native.FAILED, "declined", null, Native.DECLINED, 0)
            Transfers.clear()
            val sent = requireNotNull(Transfers.sendText("hello"))
            sent.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
            Transfers.clear()
            assertTrue(placed.isEmpty())
        } finally {
            Transfers.place = place
        }
    }

    // 2. A running transfer is not replaced.
    @Test
    fun aNewShareDoesNotReplaceARunningTransfer() {
        Transfers.sendText("first")
        val first = Transfers.current
        assertNotNull(first)
        assertNull(Transfers.sendText("second"))
        assertEquals(1, engine.texts.size)
        assertTrue(Transfers.current === first)
        assertTrue("the person is told", Transfers.busy)
        assertTrue("nothing was stopped", engine.stopped.isEmpty())
    }

    @Test
    fun aTicketDoesNotReplaceARunningTransfer() {
        Transfers.sendText("first")
        val first = Transfers.current
        Transfers.beginReceive("srs1abc", "/o", "/d")
        assertTrue(Transfers.current === first)
        assertTrue(engine.received.isEmpty())
        assertTrue(Transfers.busy)
    }

    @Test
    fun aFinishedSessionThatIsReplacedIsStopped() {
        Transfers.sendText("first")
        val first = requireNotNull(Transfers.current)
        first.apply(Native.DONE, null, null, 0, 0)
        Transfers.sendText("second")
        assertEquals(2, engine.texts.size)
        assertEquals(listOf(first.handle), engine.stopped)
        assertFalse(Transfers.busy)
    }

    // 3. Files that cannot be read are shown, not dropped.
    @Test
    fun unreadableFilesHoldTheOfferUntilThePersonDecides() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg", "c/d.jpg"), thenSend = true)
        assertTrue("nothing was offered", engine.sent.isEmpty())
        val u = requireNotNull(Transfers.unreadable)
        assertEquals(listOf("b.jpg", "c/d.jpg"), u.names)
        Transfers.continueUnreadable()
        assertEquals(listOf(listOf("a.jpg")), engine.sent)
        assertNull(Transfers.unreadable)
    }

    @Test
    fun droppingTheBatchSendsNothing() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg"), thenSend = true)
        Transfers.dismissUnreadable()
        assertTrue(engine.sent.isEmpty())
        assertTrue(Transfers.picks.isEmpty())
        assertNull(Transfers.unreadable)
    }

    @Test
    fun whenNothingCanBeReadTheScreenSaysSo() {
        Transfers.collected(emptyList(), listOf("b.jpg"), thenSend = true)
        val u = requireNotNull(Transfers.unreadable)
        assertTrue(u.readable.isEmpty())
        assertTrue(engine.sent.isEmpty())
    }

    @Test
    fun readableFilesFromAPickerWaitForTheDecisionToo() {
        Transfers.collected(listOf(pick("a.jpg")), listOf("b.jpg"), thenSend = false)
        assertTrue("not added before the decision", Transfers.picks.isEmpty())
        Transfers.continueUnreadable()
        assertEquals(listOf("a.jpg"), Transfers.picks.map { it.label })
    }

    // 4. Room and moving.
    @Test
    fun aMoveNeedsTheSizeOnceACopyTwice() {
        assertEquals(100, Storage.neededFor(100, move = true))
        assertEquals(200, Storage.neededFor(100, move = false))
    }

    @Test
    fun aTakenNameGetsANumber() {
        val taken = setOf("a.txt", "a (1).txt")
        assertEquals("b.txt", Storage.uniqueName("b.txt") { it in taken })
        assertEquals("a (2).txt", Storage.uniqueName("a.txt") { it in taken })
        assertEquals("noext (1)", Storage.uniqueName("noext") { it == "noext" })
    }

    @Test
    fun movingKeepsTheBytesAndNeverReplaces() {
        val from = File(root, "stage").apply { mkdirs() }
        val to = File(root, "out").apply { mkdirs() }
        File(to, "a.txt").writeText("old")
        val moved = Storage.moveInto(File(from, "a.txt").apply { writeText("new") }, to)
        assertEquals("old", File(to, "a.txt").readText())
        assertEquals("new", moved.readText())
        assertEquals("a (1).txt", moved.name)
        assertFalse(File(from, "a.txt").exists())
    }

    // 5. Copies in the cache.
    private fun copyDir(name: String) = File(Transfers.sendRoot, name).apply {
        mkdirs()
        File(this, "f").writeText("x")
    }

    @Test
    fun copiesNothingHoldsAreSwept() {
        val held = copyDir("held")
        val loose = copyDir("loose")
        Transfers.collected(listOf(pick("h", held)), emptyList(), thenSend = false)
        Transfers.sweep()
        assertTrue(held.exists())
        assertFalse(loose.exists())
    }

    @Test
    fun removingAPickDeletesItsCopy() {
        val dir = copyDir("one")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = false)
        Transfers.remove(0)
        assertFalse(dir.exists())
    }

    @Test
    fun aSentCopyStaysForSendAgainAndGoesOnClose() {
        val dir = copyDir("sent")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = true)
        assertTrue("held while it runs", dir.exists())
        Transfers.current!!.apply(Native.DONE, null, null, 0, 0)
        Transfers.sweep()
        assertTrue("still there for Kirim lagi", dir.exists())
        Transfers.clear()
        assertFalse("gone once the screen is closed", dir.exists())
    }

    @Test
    fun sendAgainKeepsTheCopyAndASecondSendDropsTheFirst() {
        val dir = copyDir("again")
        Transfers.collected(listOf(pick("h", dir)), emptyList(), thenSend = true)
        Transfers.current!!.apply(Native.FAILED, "x", null, Native.DECLINED, 0)
        Transfers.sendAgain()
        assertEquals(2, engine.sent.size)
        assertTrue(dir.exists())
    }

    // 4. A receive that was stopped or lost can be continued without the link.
    private fun acceptedReceive(): Session {
        Transfers.beginReceive("srs1abc", "/o", "/d")
        val s = Transfers.current!!
        s.apply(Native.ACCEPTED, null, null, 1000, 0)
        return s
    }

    @Test
    fun aStoppedReceiveCanBeContinuedWithTheSameTicket() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        assertTrue(s.continuable())
        assertEquals(Problem.Stopped, problemKind(s))
        assertTrue(Transfers.retry("/o", "/d"))
        assertEquals(listOf("srs1abc", "srs1abc"), engine.received)
    }

    @Test
    fun aLostReceiveCanBeContinuedToo() {
        val s = acceptedReceive()
        s.apply(Native.CONNECTED, null, null, 0, 0)
        s.apply(Native.FAILED, "connection lost", null, Native.LOST, 0)
        assertTrue(s.continuable())
    }

    @Test
    fun aReceiveIsNotContinuedAfterTheSenderStoppedWaiting() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        val later = s.endedAt + Session.CONTINUE_WINDOW_MS + 1
        assertTrue(!s.continuable(later))
    }

    @Test
    fun aReceiveThatWasNeverAcceptedOrWasDeclinedIsNotContinued() {
        Transfers.beginReceive("srs1abc", "/o", "/d")
        val never = Transfers.current!!
        never.apply(Native.FAILED, "lost", null, Native.LOST, 0)
        assertTrue(!never.continuable())
        Transfers.clear()
        val s = acceptedReceive()
        s.apply(Native.FAILED, "declined", null, Native.CANCELLED, 0)
        assertTrue("the sender cancelled", !s.continuable())
    }

    // Shots from the camera app.

    /** The file a camera would write, in a folder of its own. A size below zero leaves it unwritten. */
    private fun shot(name: String = "IMG_20261226_101502.jpg", bytes: Int = 10): File {
        val dir = File(Transfers.shotRoot, java.util.UUID.randomUUID().toString()).apply { mkdirs() }
        return File(dir, name).apply { if (bytes >= 0) writeBytes(ByteArray(bytes)) }
    }

    private fun shotFolders() = Transfers.shotRoot!!.listFiles()!!.toList()

    @Test
    fun aShotJoinsThePicksAndIsDeletedWithItsPick() {
        val file = shot()
        Transfers.shotStarted(file)
        assertTrue(Transfers.shotDone(file, taken = true, video = false, uri = null))
        val item = Transfers.picks.single().items.single()
        assertEquals("IMG_20261226_101502.jpg", item.path)
        assertEquals(10L, item.size)
        assertEquals("image/jpeg", item.mime)
        assertEquals("its folder is the copy to delete", file.parentFile, item.temp)
        Transfers.sweep()
        assertTrue("held by the pick", file.exists())
        Transfers.remove(0)
        assertFalse("gone with the pick", file.parentFile!!.exists())
    }

    @Test
    fun aShotThatWasSentIsDeletedWhenTheTransferIsClosed() {
        val file = shot("VID_20261226_101502.mp4")
        assertTrue(Transfers.shotDone(file, taken = true, video = true, uri = null))
        assertEquals("video/mp4", Transfers.picks.single().items.single().mime)
        Transfers.sendPicks()
        assertTrue("kept while it is offered", file.exists())
        Transfers.clear()
        assertFalse(file.parentFile!!.exists())
    }

    private fun parts(): InstalledApp {
        val base = File(root, "app/base.apk").apply {
            parentFile!!.mkdirs()
            writeBytes(ByteArray(70_000) { it.toByte() })
        }
        val split = File(root, "app/split_config.en.apk").apply { writeBytes(ByteArray(300) { 7 }) }
        return InstalledApp("Maps", "25.1", base.path, base.length() + split.length(), listOf(split.path))
    }

    @Test
    fun anAppOfSeveralPartsBecomesOneFileThatGoesWithItsPick() {
        val app = parts()
        Transfers.addApp(app)
        assertFalse(Transfers.reading)
        assertFalse(Transfers.preparing)
        val pick = Transfers.picks.single()
        assertEquals("Maps 25.1.apks", pick.label)
        val item = pick.items.single()
        val dir = item.temp!!
        assertEquals(Transfers.sendRoot, dir.parentFile)
        java.util.zip.ZipFile(File(dir, "f")).use { zip ->
            val entries = zip.entries().toList()
            assertEquals(listOf("base.apk", "split_config.en.apk"), entries.map { it.name })
            assertTrue("not compressed", entries.all { it.method == java.util.zip.ZipEntry.STORED })
            assertTrue(File(app.path).readBytes().contentEquals(zip.getInputStream(entries[0]).readBytes()))
            assertEquals(300, zip.getInputStream(entries[1]).readBytes().size)
        }
        assertEquals(File(dir, "f").length(), item.size)
        Transfers.remove(0)
        assertFalse("the file goes with its pick", dir.exists())
    }

    @Test
    fun backStopsAnAppThatIsBeingPreparedAndNothingIsLeft() {
        val work = ArrayList<() -> Unit>()
        Transfers.onWorker = { work += it }
        Transfers.addApp(parts())
        assertTrue(Transfers.preparing)
        assertTrue(Transfers.reading)
        Transfers.clearPicks()
        work.forEach { it() }
        assertFalse(Transfers.preparing)
        assertFalse(Transfers.reading)
        assertTrue(Transfers.picks.isEmpty())
        assertEquals(emptyList<String>(), Transfers.sendRoot!!.list().orEmpty().toList())
        assertNull(Transfers.unreadable)
    }

    @Test
    fun anAppThatCannotBePreparedIsNamedAndLeavesNoFile() {
        val app = parts()
        // No room for the file.
        Transfers.free = { (64L shl 20) + app.size - 1 }
        Transfers.addApp(app)
        assertEquals(listOf("Maps 25.1.apks"), Transfers.unreadable!!.names)
        Transfers.dismissUnreadable()
        Transfers.free = { Long.MAX_VALUE }
        // A part that cannot be read.
        File(app.splits.single()).delete()
        Transfers.addApp(app)
        assertTrue(Transfers.picks.isEmpty())
        assertEquals(listOf("Maps 25.1.apks"), Transfers.unreadable!!.names)
        assertEquals(emptyList<String>(), Transfers.sendRoot!!.list().orEmpty().toList())
        Transfers.dismissUnreadable()
    }

    @Test
    fun anInstalledAppIsSentFromItsOwnPathUnderItsNameAndVersion() {
        val apk = File(root, "base.apk").apply { writeBytes(ByteArray(1234)) }
        val app = InstalledApp("My/App", "2.0", apk.path, apk.length())
        assertEquals("My_App 2.0.apk", Apps.fileName(app.label, app.version))
        assertEquals("app.apk", Apps.fileName("", ""))
        Transfers.addApp(app)
        Transfers.addApp(app)
        assertEquals(listOf("My_App 2.0.apk", "My_App 2.0-2.apk"), Transfers.picks.map { it.label })
        val item = Transfers.picks.first().items.single()
        assertEquals(1234L, item.size)
        assertNull("no copy is made", item.temp)
        assertEquals(listOf("Notes"), Apps.matching(listOf(app, InstalledApp("Notes", "1", "", 0)), " note ").map { it.label })
    }

    @Test
    fun leavingTheCameraWithoutAShotAddsNothingAndDeletesTheFolder() {
        for ((taken, bytes) in listOf(false to -1, false to 0, true to -1, true to 0, false to 10)) {
            val file = shot(bytes = bytes)
            Transfers.shotStarted(file)
            assertFalse("taken=$taken bytes=$bytes", Transfers.shotDone(file, taken, video = false, uri = null))
            assertTrue(Transfers.picks.isEmpty())
            assertTrue("taken=$taken bytes=$bytes", shotFolders().isEmpty())
            assertNull(Transfers.pendingShot)
        }
        assertFalse(Transfers.shotDone(null, taken = true, video = false, uri = null))
    }

    @Test
    fun theShotBeingTakenIsKeptAndWhatAKilledRunLeftIsRemoved() {
        val left = shot("IMG_20260101_000000.jpg")
        val taking = shot(bytes = -1)
        Transfers.shotStarted(taking)
        Transfers.sweep()
        assertFalse("nothing holds it", left.parentFile!!.exists())
        assertTrue("the camera is writing here", taking.parentFile!!.exists())
        // The screen comes back after the app was closed under the camera: the folder is named again.
        Transfers.pendingShot = null
        Transfers.shotsAtStart(taking.parentFile)
        assertTrue(taking.parentFile!!.exists())
        // A start with no shot under way removes it.
        Transfers.shotsAtStart(null)
        assertTrue(shotFolders().isEmpty())
    }

    @Test
    fun twoShotsInOneSecondGetTwoNames() {
        for (i in 1..3) assertTrue(Transfers.shotDone(shot(), taken = true, video = false, uri = null))
        assertEquals(
            listOf("IMG_20261226_101502.jpg", "IMG_20261226_101502-2.jpg", "IMG_20261226_101502-3.jpg"),
            Transfers.picks.map { it.label },
        )
        assertEquals(Transfers.picks.map { it.label }, Transfers.picks.map { it.items.single().path })
    }

    @Test
    fun aFileOutsideTheShotFolderIsNeitherTakenNorDeleted() {
        val dir = File(Transfers.sendRoot, "copy").apply { mkdirs() }
        val file = File(dir, "f").apply { writeBytes(ByteArray(10)) }
        assertFalse(Transfers.shotDone(file, taken = true, video = false, uri = null))
        assertFalse(Transfers.shotDone(file, taken = false, video = false, uri = null))
        assertTrue(Transfers.picks.isEmpty())
        assertTrue(file.exists())
    }

    @Test
    fun theTicketIsForgottenWhenTheScreenIsClosed() {
        val s = acceptedReceive()
        s.apply(Native.FAILED, "stopped", null, Native.STOPPED, 0)
        Transfers.clear()
        assertTrue(!Transfers.retry("/o", "/d"))
        assertEquals(1, engine.received.size)
    }
}
