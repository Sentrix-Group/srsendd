package id.sentrixgroup.srsendd

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

/**
 * What a finished receive puts into Download: its own files, not what an
 * earlier transfer that was stopped left in the staging folder.
 */
class PublishOursTest {
    private lateinit var root: File

    @Before
    fun setUp() {
        root = Files.createTempDirectory("srsendd-staging").toFile()
    }

    @After
    fun tearDown() {
        root.deleteRecursively()
    }

    private fun file(path: String) = File(root, path).apply {
        parentFile!!.mkdirs()
        writeText("x")
    }

    private fun names(files: List<File>) = files.map { it.relativeTo(root).path }.sorted()

    private val offer = listOf(TopEntry("new.mp4", false, 1, 1), TopEntry("Photos", true, 2, 2), TopEntry("Box", true, 0, 0))

    @Test
    fun onlyTheFilesOfThisOfferArePublished() {
        // Left by a transfer that was stopped: three finished files and a partial one.
        file("old.jpg")
        file("Trip/a.jpg")
        file("Trip/b.jpg.0a1b2c" + Storage.PART_SUFFIX)
        // This transfer.
        file("new.mp4")
        file("Photos/1.jpg")
        file("Photos/deep/2.jpg")
        // A name that was taken got a number from the engine, which said so when the file was done.
        file("new (1).mp4")
        assertEquals(
            listOf("Photos/1.jpg", "Photos/deep/2.jpg", "new (1).mp4", "new.mp4"),
            names(Storage.ours(root, offer, received = listOf("new (1).mp4"))),
        )
    }

    @Test
    fun aPartialFileIsNeverPublished() {
        file("Photos/3.jpg.0a1b2c" + Storage.PART_SUFFIX)
        assertEquals(emptyList<String>(), names(Storage.ours(root, offer, emptyList())))
    }

    @Test
    fun withoutAnOfferEverythingFinishedIsTaken() {
        file("old.jpg")
        assertEquals(listOf("old.jpg"), names(Storage.ours(root, null, emptyList())))
    }

    @Test
    fun theEmptyFoldersOfTheOfferAreKnown() {
        file("Photos/1.jpg")
        File(root, "Photos/empty").mkdirs()
        File(root, "Photos/sub/deep").mkdirs()
        File(root, "Box").mkdirs()
        // Of another transfer.
        File(root, "Trip/none").mkdirs()
        assertEquals(listOf("Box", "Photos/empty", "Photos/sub", "Photos/sub/deep"), Storage.emptyFolders(root, offer))
    }
}
