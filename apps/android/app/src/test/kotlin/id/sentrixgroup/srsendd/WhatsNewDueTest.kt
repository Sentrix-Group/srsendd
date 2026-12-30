package id.sentrixgroup.srsendd

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WhatsNewDueTest {
    @Test
    fun itIsDueOnceAfterAnUpdateAndNeverOnAFreshInstallOrInANightly() {
        // From 0.1.1, which kept no note of this: the two times differ.
        assertTrue(WhatsNew.due("0.2.0", null, 100, 200, release = true))
        assertFalse("a fresh install", WhatsNew.due("0.2.0", null, 100, 100, release = true))
        assertFalse("shown already", WhatsNew.due("0.2.0", "0.2.0", 100, 200, release = true))
        assertTrue("the next release", WhatsNew.due("0.3.0", "0.2.0", 100, 300, release = true))
        assertFalse("nightly", WhatsNew.due("0.2.0", null, 100, 200, release = false))
    }
}
