package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DirectCodeTest {
    private val ticket = "srs1endpoint" + "a2".repeat(60)

    @Test
    fun theCodeComesBackAsItWas() {
        val group = DirectGroup.new().at(2437)
        val read = DirectCode.parse(DirectCode(group, ticket).text())!!
        assertEquals(listOf(group.name, group.pass, 2437, ticket), listOf(read.group.name, read.group.pass, read.group.freq, read.ticket))
    }

    @Test
    fun everyGroupIsAnotherOne() {
        val (a, b) = DirectGroup.new() to DirectGroup.new()
        assertNotEquals(a.name, b.name)
        assertNotEquals(a.pass, b.pass)
        assertFalse("no secret in a log", a.pass in a.toString() || a.name in a.toString())
    }

    /** An app that does not know this code says that it is another one, and does not dial. */
    @Test
    fun anOlderAppTakesItForNoTicket() = assertNull(Transfers.ticketIn(DirectCode(DirectGroup.new(), ticket).text()))

    @Test
    fun aCodeThatIsNotOursIsNotRead() {
        val good = DirectCode(DirectGroup.new(), ticket).text().split("|")
        fun with(at: Int, text: String) = good.toMutableList().also { it[at] = text }.joinToString("|")
        val bad = listOf(
            "", ticket, "https://srsendd.com/r/#$ticket", "WIFI:S:x;T:WPA;P:y;;",
            good.dropLast(1).joinToString("|"), good.joinToString("|") + "|x",
            with(0, "DIRECT2"), with(1, "Home"), with(1, "DIRECT-ab-"), with(2, "short"), with(2, "a".repeat(23) + "\n"),
            with(3, "-1"), with(3, "99999999999"), with(3, "80"), with(4, "other"), with(4, "srs" + "a".repeat(5000)), with(4, "srs1endpoint aaaaaaaaaa"),
        )
        for (text in bad) assertNull(text.take(40), DirectCode.parse(text))
    }
}
