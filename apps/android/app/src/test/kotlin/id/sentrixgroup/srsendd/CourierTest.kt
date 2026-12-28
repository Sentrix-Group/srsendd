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

    @Test
    fun theParcelOnReceiveGoesFromTheEdgeIntoThePhone() {
        for (width in listOf(272f, 320f, 360f, 552f)) {
            val phone = (width - 63f) / 2f
            assertEquals("starts at the left edge at $width dp", 0f, arriveLeft(width, 0f), 0.001f)
            // The picture is cut 6 dp inside the phone: there the parcel is gone.
            assertEquals("ends behind the phone at $width dp", phone + 6f, arriveLeft(width, 1f), 0.001f)
            assertTrue("it travels at $width dp", arriveLeft(width, 0.5f) > 0f && arriveLeft(width, 0.5f) < phone)
        }
    }

    @Test
    fun theScanBoxTakesWhatThePageHasLeftAndNeverLessThanItsSmallest() {
        assertEquals(1700, scanBoxHeight(1800, 100, 770))
        assertEquals(770, scanBoxHeight(600, 100, 770))
    }

    @Test
    fun aPinchZoomsWithinWhatTheCameraCanDo() {
        assertEquals(2f, zoomAfter(1f, 2f, 1f, 8f), 0.001f)
        assertEquals(8f, zoomAfter(6f, 2f, 1f, 8f), 0.001f)
        assertEquals(1f, zoomAfter(1.2f, 0.5f, 1f, 8f), 0.001f)
    }
}
