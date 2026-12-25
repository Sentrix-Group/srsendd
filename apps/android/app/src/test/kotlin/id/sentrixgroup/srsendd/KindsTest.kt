package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Test

class KindsTest {
    @Test
    fun theTypeNamesTheKind() {
        assertEquals(Kind.Photo, kindOf("image/jpeg", "IMG_2041"))
        assertEquals(Kind.Photo, kindOf("image/heic", "x.bin"))
        assertEquals(Kind.Video, kindOf("video/mp4", "clip"))
        assertEquals(Kind.Audio, kindOf("audio/mpeg", "song"))
        assertEquals(Kind.Audio, kindOf("application/ogg", "song"))
        assertEquals(Kind.Pdf, kindOf("application/pdf", "report"))
        assertEquals(Kind.Document, kindOf("text/plain", "notes"))
        assertEquals(Kind.Document, kindOf("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "letter"))
        assertEquals(Kind.Document, kindOf("application/vnd.oasis.opendocument.spreadsheet", "table"))
        assertEquals(Kind.Document, kindOf("application/msword", "old"))
        assertEquals(Kind.Document, kindOf("application/epub+zip", "book"))
        assertEquals(Kind.Archive, kindOf("application/zip", "photos"))
        assertEquals(Kind.Archive, kindOf("application/x-7z-compressed", "photos"))
        assertEquals(Kind.Other, kindOf("application/x-something-else", "thing"))
    }

    @Test
    fun theTypeWinsOverTheName() {
        assertEquals(Kind.Pdf, kindOf("application/pdf", "holiday.jpg"))
        assertEquals(Kind.Photo, kindOf("image/png", "scan.pdf"))
    }

    @Test
    fun capitalsAndParametersInTheTypeDoNotMatter() {
        assertEquals(Kind.Photo, kindOf("IMAGE/JPEG", "a"))
        assertEquals(Kind.Document, kindOf("text/plain; charset=utf-8", "a"))
        assertEquals(Kind.Pdf, kindOf(" application/pdf ", "a"))
    }

    @Test
    fun aTypeThatSaysNothingLeavesItToTheName() {
        for (type in listOf(null, "", "application/octet-stream", "*/*")) {
            assertEquals(type, Kind.Photo, kindOf(type, "IMG_2041.JPG"))
            assertEquals(type, Kind.Video, kindOf(type, "clip.mkv"))
            assertEquals(type, Kind.Audio, kindOf(type, "song.flac"))
            assertEquals(type, Kind.Pdf, kindOf(type, "report.final.pdf"))
            assertEquals(type, Kind.Document, kindOf(type, "table.xlsx"))
            assertEquals(type, Kind.Archive, kindOf(type, "backup.tar"))
            assertEquals(type, Kind.Other, kindOf(type, "data.bin"))
        }
    }

    @Test
    fun onlyTheLastPartOfAPathIsRead() {
        assertEquals(Kind.Other, kindOf(null, "photos.jpg/readme"))
        assertEquals(Kind.Photo, kindOf(null, "holiday/2026/beach.jpeg"))
        assertEquals(Kind.Other, kindOf(null, "no-extension"))
        assertEquals(Kind.Other, kindOf(null, "ends-with-a-dot."))
        assertEquals(Kind.Other, kindOf(null, ""))
    }
}
