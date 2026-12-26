package id.sentrixgroup.srsendd

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MotionTest {
    @Test
    fun theWaitingParcelStandsStillThenHopsTwice() {
        for (lap in listOf(0f, 0.3f, 0.6f, 0.8f, 0.92f, 0.97f, 1f)) {
            assertEquals("on the ground at $lap", 0f, Motion.hopLift(lap), 0.001f)
        }
        assertEquals(14f, Motion.hopLift(0.70f), 0.001f)
        assertEquals(5f, Motion.hopLift(0.86f), 0.001f)
        assertEquals("half way up", 7f, Motion.hopLift(0.65f), 0.001f)
        for (step in 0..1000) {
            val lift = Motion.hopLift(step / 1000f)
            assertTrue("never under the ground or above 14 dp: $lift", lift in 0f..14f)
        }
        // Outside one round it is the nearest end, not a jump.
        assertEquals(0f, Motion.hopLift(-1f), 0.001f)
        assertEquals(0f, Motion.hopLift(2f), 0.001f)
    }

    @Test
    fun theClosedParcelShakesFourDpEachWayAndEndsInItsPlace() {
        var left = 0f
        var right = 0f
        for (ms in 0..500) {
            val x = Motion.shake(ms.toFloat())
            left = minOf(left, x)
            right = maxOf(right, x)
        }
        assertEquals(-4f, left, 0.05f)
        assertEquals(4f, right, 0.05f)
        assertEquals(0f, Motion.shake(0f), 0.001f)
        assertEquals(0f, Motion.shake(Motion.OPEN_MILLIS), 0.001f)
        assertEquals(0f, Motion.shake(Motion.DONE_MILLIS), 0.001f)
    }

    @Test
    fun theCheckRisesGoesTooHighAndSettles() {
        assertEquals("it starts 63 dp down, behind the box", 63f, Motion.checkDrop(Motion.OPEN_MILLIS), 0.001f)
        var highest = 63f
        var before = 63f
        var turned = false
        for (ms in 500..1100) {
            val drop = Motion.checkDrop(ms.toFloat())
            highest = minOf(highest, drop)
            // Up all the way, then down once: no second bounce.
            if (drop > before + 0.0001f) turned = true
            if (turned) assertTrue("after its highest point it only comes down: $drop at $ms", drop >= before - 0.0001f)
            before = drop
        }
        assertEquals("8 dp too high", -8f, highest, 0.2f)
        assertEquals("the last frame is the picture as it was", 0f, Motion.checkDrop(Motion.DONE_MILLIS), 0.001f)
        assertEquals(0f, Motion.checkDrop(5000f), 0.001f)
    }
}
