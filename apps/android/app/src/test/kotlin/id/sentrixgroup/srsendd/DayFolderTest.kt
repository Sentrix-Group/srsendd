package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Test

/** What the person reads of a file that 0.2.1 put in the folder of its day. */
class DayFolderTest {
    @Test
    fun theDayIsInTheLocationAndNotInTheName() {
        assertEquals("a.jpg", Storage.withoutDay("2026-12-30/a.jpg"))
        assertEquals("photos/a.jpg", Storage.withoutDay("2026-12-30/photos/a.jpg"))
        assertEquals("photos/a.jpg", Storage.withoutDay("photos/a.jpg"))
        assertEquals("2026-12-30", Storage.withoutDay("2026-12-30"))
        assertEquals("Download/srsendd/2026-12-30", Storage.shownFolder(listOf("2026-12-30/a.jpg", "2026-12-30/photos/b.jpg")))
        // What History keeps is the top level only.
        assertEquals("Download/srsendd/2026-12-30", Storage.shownFolder(listOf("2026-12-30")))
        assertEquals("Download/srsendd", Storage.shownFolder(listOf("a.jpg", "b.jpg")))
        assertEquals("Download/srsendd", Storage.shownFolder(emptyList()))
    }
}
