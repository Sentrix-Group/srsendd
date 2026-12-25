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
