package id.sentrixgroup.srsendd

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** No name goes out twice: the receiver would refuse the whole offer. */
@RunWith(AndroidJUnit4::class)
class PickNamesTest {
    private fun file(name: String, from: String?, size: Long = 1) =
        Pick(name, false, listOf(Item(name, size, 0, uri = from?.let { Uri.parse("content://test/$it") }) { -1 }))

    private fun folder(name: String, from: String) =
        Pick(name, true, listOf("a.txt", "sub/b.txt").map { Item("$name/$it", 1, 0, uri = Uri.parse("content://test/$from/$it")) { -1 } })

    private fun paths(picks: List<Pick>) = picks.flatMap { p -> p.items.map { it.path } }

    @Test
    fun theSameFileIsThereOnceAndReadAnew() {
        val picks = Pick.join(listOf(file("a.jpg", "1"), file("b.jpg", "2")), listOf(file("a.jpg", "1", size = 5)))
        assertEquals(listOf("a.jpg", "b.jpg"), paths(picks))
        assertEquals(5L, picks[0].bytes)
    }

    @Test
    fun anotherFileWithATakenNameGetsANewOne() {
        val picks = Pick.join(listOf(file("a.jpg", "1")), listOf(file("a.jpg", "2"), file("a.jpg", "3"), file("a.jpg", null)))
        assertEquals(listOf("a.jpg", "a (1).jpg", "a (2).jpg", "a (3).jpg"), paths(picks))
        assertEquals(paths(picks), picks.map { it.label })
        // Picked once more it keeps the name it got.
        assertEquals(paths(picks), paths(Pick.join(picks, listOf(file("a.jpg", "2")))))
    }

    @Test
    fun aFolderKeepsWhatIsInItUnderItsNewName() {
        val picks = Pick.join(listOf(folder("v1.2", "x")), listOf(folder("v1.2", "x"), folder("v1.2", "y")))
        assertEquals(listOf("v1.2/a.txt", "v1.2/sub/b.txt", "v1.2 (1)/a.txt", "v1.2 (1)/sub/b.txt"), paths(picks))
    }

    @Test
    fun twoFormsOfOneLetterAreOneName() {
        val picks = Pick.join(emptyList(), listOf(file("\u00e9.txt", "1"), file("e\u0301.txt", "2")))
        assertEquals(2, picks.map { java.text.Normalizer.normalize(it.label, java.text.Normalizer.Form.NFC) }.toSet().size)
    }
}
