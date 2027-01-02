package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The names files are sent under. The engine refuses some that Android allows, such as
 * "Report: Q3?.pdf", and one refused name fails the whole send. The pairs come from a list
 * that the bridge's own test checks against the engine (crates/srsendd-android/src/engine.rs).
 */
class SendNamesTest {
    private class Sent : Engine {
        val paths = ArrayList<List<String>>()

        override fun startSend(listener: Native.Listener, opener: Native.Opener, paths: Array<String>, sizes: LongArray, mtimes: LongArray, text: String?): Long {
            this.paths += paths.toList()
            return 1
        }

        override fun startReceive(listener: Native.Listener, ticket: String, out: String, data: String) = 1L

        override fun answer(handle: Long, accept: Boolean) {}

        override fun stop(handle: Long) {}

        override fun release(handle: Long) {}
    }

    private lateinit var engine: Sent
    private lateinit var root: File

    @Before
    fun setUp() {
        engine = Sent()
        Transfers.engine = engine
        Transfers.onMain = { it() }
        Transfers.onWorker = { it() }
        root = Files.createTempDirectory("srsendd-names").toFile()
        Transfers.sendRoot = File(root, "send").apply { mkdirs() }
        Transfers.shotRoot = File(root, "shots").apply { mkdirs() }
        Transfers.clear()
        Transfers.clearPicks()
    }

    @After
    fun tearDown() {
        Transfers.clear()
        Transfers.clearPicks()
        root.deleteRecursively()
    }

    private fun unescaped(text: String) = Regex("""\\(\\|u[0-9A-Fa-f]{4})""").replace(text) {
        if (it.value == "\\\\") "\\" else it.value.substring(2).toInt(16).toChar().toString()
    }

    private fun pairs(): List<Pair<String, String>> =
        listOf("../../crates", "../../../crates").map { File(it, "srsendd-android/tests/fixtures/send-names.tsv") }.first { it.exists() }
            .readLines().filter { it.isNotEmpty() && !it.startsWith("#") }
            .map { line -> line.split('\t').let { unescaped(it[0]) to unescaped(it[1]) } }

    private fun file(name: String) = Pick(name, false, listOf(Item(name, 10, 0) { -1 }))

    private fun folder(vararg paths: String) = Pick(paths.first().substringBefore('/'), true, paths.map { Item(it, 10, 0) { -1 } })

    /** What the engine is asked to send for these picks, shared at once. */
    private fun sent(vararg picks: Pick): List<String> {
        Transfers.clear()
        Transfers.collected(picks.toList(), emptyList(), thenSend = true)
        return engine.paths.last()
    }

    @Test
    fun aNameTheEngineRefusesIsSentUnderOneItTakes() {
        val all = pairs()
        assertTrue(all.size > 10)
        for ((raw, want) in all) assertEquals(raw, listOf(want), sent(file(raw)))
    }

    @Test
    fun theCheckScreenShowsTheNameThatIsSent() {
        Transfers.collected(listOf(file("Report: Q3?.pdf")), emptyList(), thenSend = false)
        assertEquals(listOf("Report_ Q3_.pdf"), Transfers.picks.map { it.label })
    }

    @Test
    fun aNameWithASlashIsOneFileNotAFolder() {
        assertEquals(listOf("2026_01_02 notes.txt"), sent(file("2026/01/02 notes.txt")))
    }

    @Test
    fun twoFilesThatBecomeTheSameNameDoNotClash() {
        assertEquals(listOf("a_.txt", "a_ (1).txt"), sent(file("a?.txt"), file("a*.txt")))
    }

    @Test
    fun inAFolderEveryPartOfThePathIsMadeToFitAndNothingClashes() {
        assertEquals(
            listOf("top_/d_/x.txt", "top_/d_ (1)/x.txt", "top_/d_ (1)/y_z", "top_/d_ (1)/y_z (1)", "top_/d_ (1)/same.txt"),
            sent(folder("top:/d?/x.txt", "top:/d*/x.txt", "top:/d*/y:z", "top:/d*/y?z", "top:/d*/same.txt")),
        )
    }

    @Test
    fun aNameThatIsTooLongKeepsItsEnd() {
        val name = sent(file("ä".repeat(200) + ".jpeg")).single()
        assertTrue(name, name.toByteArray().size <= 255 && name.endsWith(".jpeg") && name.startsWith("ää"))
    }

    @Test
    fun anAppWithSuchANameCanBeSent() {
        assertEquals("What_ 1.0.apk", Apps.fileName("What?", "1.0"))
        assertEquals("Mail. 2.apks", Apps.fileName("Mail.", "2", parts = true))
    }
}
