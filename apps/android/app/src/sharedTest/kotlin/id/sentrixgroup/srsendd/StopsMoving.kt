package id.sentrixgroup.srsendd

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.junit4.ComposeTestRule

/**
 * Waits until the node stands still. Typing opens the keyboard, which moves the
 * page while it slides in, and a tap lands where the node was when the test looked.
 */
fun ComposeTestRule.stopsMoving(node: () -> SemanticsNodeInteraction) {
    var last: Rect? = null
    var same = 0
    waitUntil(10_000) {
        val it = node().fetchSemanticsNode()
        val now = Rect(it.positionOnScreen, Size(it.size.width.toFloat(), it.size.height.toFloat()))
        same = if (now == last) same + 1 else 0
        last = now
        Thread.sleep(100)
        same >= 3
    }
}
