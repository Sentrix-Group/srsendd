package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CourierTest {
    /** The parcel is 70 dp wide and each phone 42 dp. */
    @Test
    fun theParcelOnTheHomeScreenStaysBetweenThePhones() {
        for (width in listOf(272f, 320f, 360f, 552f)) {
            assertEquals("centred at the half way point at $width dp", (width - 70f) / 2f, driftLeft(width, 0.5f), 0.001f)
            for (step in 0..100) {
                val left = driftLeft(width, step / 100f)
                assertTrue("clear of the left phone at $width dp: $left", left >= 42f)
                assertTrue("clear of the right phone at $width dp: $left", left + 70f <= width - 42f)
            }
            assertTrue("it travels at $width dp", driftLeft(width, 1f) > driftLeft(width, 0f))
        }
    }
}
