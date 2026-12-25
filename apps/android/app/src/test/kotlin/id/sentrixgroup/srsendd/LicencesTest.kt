package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Test

class LicencesTest {
    private val all = listOf(
        LicencePackage("JetBrains Mono (font)", "", "OFL-1.1", "", "002.txt"),
        LicencePackage("iroh", "1.7.0", "MIT OR Apache-2.0", "", "076.txt"),
        LicencePackage("iroh-base", "1.7.0", "MIT OR Apache-2.0", "", "076.txt"),
        LicencePackage("ring", "0.17.14", "Apache-2.0 AND ISC", "", ""),
    )

    private fun names(query: String) = matchingPackages(all, query).map { it.name }

    @Test
    fun anEmptySearchShowsEveryPackage() {
        assertEquals(all, matchingPackages(all, ""))
        assertEquals(all, matchingPackages(all, "   "))
    }

    @Test
    fun aSearchLooksAtTheNameInAnyCase() {
        assertEquals(listOf("iroh", "iroh-base"), names("iroh"))
        assertEquals(listOf("iroh", "iroh-base"), names(" IROH "))
        assertEquals(listOf("JetBrains Mono (font)"), names("jetbrains"))
    }

    @Test
    fun aSearchLooksAtTheLicenceToo() {
        assertEquals(listOf("ring"), names("isc"))
        assertEquals(listOf("JetBrains Mono (font)"), names("ofl"))
    }

    @Test
    fun aSearchThatMatchesNothingShowsNothing() {
        assertEquals(emptyList<String>(), names("no such package"))
    }
}

/** The licence texts as the app ships them, joined for a narrow screen. */
class JoinParagraphsTest {
    private val assets = java.io.File("src/main/assets/licenses")

    private fun text(having: String, not: String = "\u0000"): List<String> =
        assets.resolve("texts").listFiles()!!.sorted().map { it.readText() }.first { it.contains(having) && !it.contains(not) }.split("\n")

    private fun words(lines: List<String>) = lines.joinToString(" ").split(Regex("\\s+")).filter { it.isNotEmpty() }

    private fun sameWords(lines: List<String>): List<String> {
        val joined = joinParagraphs(lines)
        assertEquals("a word was lost or moved", words(lines), words(joined))
        assertEquals("a blank line was lost", lines.count { it.isBlank() }, joined.count { it.isBlank() })
        org.junit.Assert.assertTrue("nothing was joined", joined.size < lines.size)
        return joined
    }

    @Test
    fun theOflKeepsItsWordsAndItsHeadings() {
        val joined = sameWords(assets.resolve("JetBrainsMono-OFL.txt").readText().split("\n"))
        for (heading in listOf("PREAMBLE", "DEFINITIONS", "PERMISSION & CONDITIONS", "TERMINATION", "DISCLAIMER")) {
            org.junit.Assert.assertTrue(heading, joined.contains(heading))
        }
        // A paragraph is one line now, and each numbered condition starts its own.
        org.junit.Assert.assertTrue(joined.any { it.startsWith("The goals of the Open Font License") && it.endsWith("with others.") })
        assertEquals(5, joined.count { Regex("""^[1-5]\) """).containsMatchIn(it) })
        // The ruled lines and the address stand alone.
        org.junit.Assert.assertTrue(joined.contains("https://scripts.sil.org/OFL"))
        org.junit.Assert.assertTrue(joined.contains("SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007"))
    }

    @Test
    fun apacheKeepsItsWordsItsCentredLinesAndItsSections() {
        val lines = text("TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION")
        val joined = sameWords(lines)
        for (kept in lines.filter { it.trim() in setOf("Apache License", "Version 2.0, January 2004", "http://www.apache.org/licenses/", "1. Definitions.", "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION") }) {
            org.junit.Assert.assertTrue(kept, joined.contains(kept))
        }
        org.junit.Assert.assertTrue(joined.any { it.trim().startsWith("\"License\" shall mean") && it.endsWith("of this document.") })
        org.junit.Assert.assertTrue(joined.any { it.trim().startsWith("(a) You must give") && it.endsWith("and") })
    }

    @Test
    fun mitKeepsItsWordsAndItsCopyrightLine() {
        val lines = text("Permission is hereby granted, free of charge", not = "SIL OPEN FONT LICENSE")
        val joined = sameWords(lines)
        for (kept in lines.filter { it.startsWith("Copyright") }) org.junit.Assert.assertTrue(kept, joined.any { it.startsWith(kept.trimEnd()) })
        org.junit.Assert.assertTrue(joined.any { it.startsWith("Permission is hereby granted") && it.contains("subject to the following") })
    }

    @Test
    fun everyTextOfTheAppKeepsItsWords() {
        for (file in assets.resolve("texts").listFiles()!!) {
            val lines = file.readText().split("\n")
            assertEquals(file.name, words(lines), words(joinParagraphs(lines)))
        }
    }

    @Test
    fun whatIsNotAWrappedParagraphStaysAsItIs() {
        val short = listOf("MIT License", "", "Copyright (c) 2020 Somebody", "Copyright (c) 2021 Somebody else", "", "- one", "- two")
        assertEquals(short, joinParagraphs(short))
        // A long line, then one indented differently: not the same paragraph.
        val centred = listOf("x".repeat(60), "      a centred line")
        assertEquals(centred, joinParagraphs(centred))
    }
}
