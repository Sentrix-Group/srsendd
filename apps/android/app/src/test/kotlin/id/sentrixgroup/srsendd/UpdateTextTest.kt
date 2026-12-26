package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Test

/** The line Settings shows when an update did not work. */
class UpdateTextTest {
    @Test
    fun everyReasonHasALineOfItsOwn() {
        val lines = UpdateFailure.entries.map { updateFailureText(it) }
        assertEquals(UpdateFailure.entries.size, lines.toSet().size)
    }

    @Test
    fun theReasonsThePersonIsToldAbout() {
        assertEquals(R.string.updates_failed_connection, updateFailureText(UpdateFailure.NoConnection))
        assertEquals(R.string.updates_failed_server, updateFailureText(UpdateFailure.NoAnswer))
        assertEquals(R.string.updates_failed_limit, updateFailureText(UpdateFailure.TooMany))
        assertEquals(R.string.updates_failed_mismatch, updateFailureText(UpdateFailure.NoMatch))
        assertEquals(R.string.updates_failed_install, updateFailureText(UpdateFailure.NotInstalled))
        assertEquals(R.string.updates_failed_space, updateFailureText(UpdateFailure.NoSpace))
        assertEquals(R.string.updates_failed, updateFailureText(UpdateFailure.Other))
        assertEquals(R.string.updates_failed, updateFailureText(null))
    }
}
