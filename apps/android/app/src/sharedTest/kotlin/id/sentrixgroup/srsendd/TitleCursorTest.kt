package id.sentrixgroup.srsendd

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The blinking block stands right after the last word of a title, on one line and on two. */
@RunWith(androidx.test.ext.junit.runners.AndroidJUnit4::class)
class TitleCursorTest {
    @get:Rule val compose = createComposeRule()

    private val width = mutableStateOf(320.dp)
    private val scale = mutableStateOf(1f)
    private val text = mutableStateOf("")
    private var layout: TextLayoutResult? = null

    /** [lines] is checked when it is given. */
    private fun check(title: String, box: Dp, fontScale: Float, lines: IntRange? = null) {
        text.value = title
        width.value = box
        scale.value = fontScale
        compose.waitForIdle()
        val where = "\"$title\" in $box at text size $fontScale"
        val l = layout!!
        if (lines != null) assertTrue("$where takes ${l.lineCount} lines", l.lineCount in lines)
        val last = l.lineCount - 1
        val titleBox = compose.onNodeWithTag("title").fetchSemanticsNode().boundsInRoot
        val cursor = compose.onNodeWithTag("title-cursor").fetchSemanticsNode().boundsInRoot
        val gap = cursor.left - (titleBox.left + l.getLineRight(last))
        // Never more than half a letter height away from the word.
        val em = 27f * fontScale * compose.density.density
        assertTrue("the cursor is $gap px after the last word of $where", gap > 0f && gap < em / 2f)
        val middle = (cursor.top + cursor.bottom) / 2f - titleBox.top
        assertTrue("the cursor is not on the last line of $where", middle > l.getLineTop(last) && middle < l.getLineBottom(last))
        assertTrue("the cursor sticks out of $where", cursor.right <= titleBox.right + 0.5f)
    }

    @Test
    fun theCursorFollowsTheLastWord() {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale.value)) {
                Box(Modifier.width(width.value)) {
                    TitleWithCursor(text.value, Modifier.testTag("title"), onTextLayout = { layout = it })
                }
            }
        }
        val context = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext
        val indonesian = context.createConfigurationContext(
            android.content.res.Configuration(context.resources.configuration).apply { setLocale(java.util.Locale("id")) },
        )
        for (strings in listOf(context, indonesian)) {
            // One line, and more than one.
            check(strings.getString(R.string.receive_files), 300.dp, 1f, 1..1)
            check(strings.getString(R.string.waiting), 140.dp, 1f, 2..9)
            for (id in listOf(R.string.home_title, R.string.receive_files, R.string.waiting)) {
                // Narrow, wide, and with large text.
                for ((box, fontScale) in listOf(150.dp to 1f, 300.dp to 1f, 200.dp to 1.5f, 300.dp to 2f)) {
                    check(strings.getString(id), box, fontScale)
                }
            }
        }
    }
}
