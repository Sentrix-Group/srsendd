package id.sentrixgroup.srsendd

import android.provider.Settings
import androidx.compose.ui.platform.testTag
import androidx.compose.foundation.layout.offset
import kotlin.math.roundToInt
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.platform.LocalDensity
import androidx.core.content.ContextCompat
import android.graphics.Bitmap
import android.content.Context
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.keyframes

/** Colours of the design. Square corners, hard shadows, no gradients. */
object Colors {
    val Bg = Color(0xFF0B0B0B)
    val Panel = Color(0xFF101010)
    val Text = Color(0xFFF5F5F5)
    val Body = Color(0xFFC9C9CE)
    val Gray = Color(0xFF8B949E)
    val Line = Color(0xFF2A2A2C)
    val Dash = Color(0xFF55575C)
    val BlockOff = Color(0xFF3A3A3D)
    val Camera = Color(0xFF1B1C1F)
    val Gold = Color(0xFFD4B483)
    val GoldLight = Color(0xFFE8D6B8)
    val GoldShadow = Color(0xFF806136)
    val Green = Color(0xFF3FB950)
    val Orange = Color(0xFFF0883E)
}

val Mono = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
    Font(R.font.jetbrains_mono_extrabold, FontWeight.ExtraBold),
)

/** True when the person turned animations off in the system settings. */
@Composable
fun reducedMotion(): Boolean {
    val context = LocalContext.current
    return remember {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
}

@Composable
fun T(
    text: String,
    modifier: Modifier = Modifier,
    size: TextUnit = 15.sp,
    weight: FontWeight = FontWeight.Normal,
    color: Color = Colors.Text,
    lineHeight: Float = 1.5f,
    align: TextAlign? = null,
    maxLines: Int = Int.MAX_VALUE,
    letterSpacing: TextUnit = TextUnit.Unspecified,
    onTextLayout: ((androidx.compose.ui.text.TextLayoutResult) -> Unit)? = null,
) {
    BasicText(
        text,
        modifier,
        onTextLayout = onTextLayout,
        style = TextStyle(
            fontFamily = Mono,
            fontSize = size,
            fontWeight = weight,
            color = color,
            lineHeight = size * lineHeight,
            textAlign = align ?: TextAlign.Unspecified,
            letterSpacing = letterSpacing,
        ),
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

/** A heading: 27 sp, extra bold, as in the design. */
@Composable
fun H1(
    text: String,
    modifier: Modifier = Modifier,
    size: TextUnit = 27.sp,
    align: TextAlign? = null,
    onTextLayout: ((androidx.compose.ui.text.TextLayoutResult) -> Unit)? = null,
) {
    T(
        text,
        modifier.semantics { heading() },
        size = size,
        weight = FontWeight.ExtraBold,
        lineHeight = 1.2f,
        align = align,
        letterSpacing = (-0.02).em,
        onTextLayout = onTextLayout,
    )
}

/** Where the cursor stands, from the top left of the title: after the end of the last line, in the middle of its height. */
fun cursorPlace(lineRight: Float, lineTop: Float, lineBottom: Float, gap: Float, height: Float): Offset =
    Offset(lineRight + gap, lineTop + (lineBottom - lineTop - height) / 2f)

/**
 * A heading with the blinking block right after its last word, on whatever line
 * that word ends. The block grows with the text, and the title leaves room for it.
 */
@Composable
fun TitleWithCursor(
    text: String,
    modifier: Modifier = Modifier,
    size: TextUnit = 27.sp,
    onTextLayout: (androidx.compose.ui.text.TextLayoutResult) -> Unit = {},
) {
    val density = LocalDensity.current
    val width = with(density) { (size * 0.52f).toDp() }
    val height = with(density) { (size * 0.93f).toDp() }
    val gap = with(density) { (size * 0.3f).toDp() }
    var place by remember { mutableStateOf(Offset.Zero) }
    Box(modifier) {
        H1(
            text,
            Modifier.padding(end = gap + width),
            size = size,
            onTextLayout = { layout ->
                onTextLayout(layout)
                val last = layout.lineCount - 1
                place = with(density) {
                    cursorPlace(layout.getLineRight(last), layout.getLineTop(last), layout.getLineBottom(last), gap.toPx(), height.toPx())
                }
            },
        )
        Cursor(
            width,
            height,
            Modifier.offset { androidx.compose.ui.unit.IntOffset(place.x.roundToInt(), place.y.roundToInt()) }
                .testTag("title-cursor"),
        )
    }
}

/**
 * A sprite drawn crisp: its vector is rasterised at a whole number of device
 * pixels per sprite pixel and drawn without filtering, so no seams show between
 * blocks at any screen density. [stretch] fills the box with the nearest whole
 * scale (for the dither strip, which spans the width).
 */
@Composable
fun Sprite(
    @DrawableRes id: Int,
    width: Dp,
    height: Dp,
    modifier: Modifier = Modifier,
    description: String? = null,
    stretch: Boolean = false,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    BoxWithConstraints(modifier.size(width, height), contentAlignment = Alignment.Center) {
        val wPx = constraints.maxWidth
        val hPx = constraints.maxHeight
        val bitmap = remember(id, wPx, hPx, stretch) { crisp(context, id, wPx, hPx, stretch) }
        if (bitmap != null) {
            val mod = if (stretch) {
                Modifier.fillMaxSize()
            } else {
                Modifier.size(with(density) { bitmap.width.toDp() }, with(density) { bitmap.height.toDp() })
            }
            Image(
                bitmap.asImageBitmap(),
                contentDescription = description,
                modifier = mod,
                contentScale = ContentScale.FillBounds,
                filterQuality = FilterQuality.None,
            )
        }
    }
}

/** The sprite at k device pixels per sprite pixel; the drawables are one dp per sprite pixel. */
internal fun crisp(context: Context, @DrawableRes id: Int, wPx: Int, hPx: Int, stretch: Boolean): Bitmap? {
    val drawable = ContextCompat.getDrawable(context, id)?.mutate() ?: return null
    val unit = context.resources.displayMetrics.density
    val w = (drawable.intrinsicWidth / unit).roundToInt().coerceAtLeast(1)
    val h = (drawable.intrinsicHeight / unit).roundToInt().coerceAtLeast(1)
    val k = if (stretch) (wPx.toFloat() / w).roundToInt() else minOf(wPx / w, hPx / h)
    val scale = k.coerceAtLeast(1)
    val bitmap = Bitmap.createBitmap(w * scale, h * scale, Bitmap.Config.ARGB_8888)
    drawable.setBounds(0, 0, bitmap.width, bitmap.height)
    drawable.draw(android.graphics.Canvas(bitmap))
    return bitmap
}

/** Pixel icons: rows of "X" and ".", the grids of the design. */
object Icons {
    val photo = listOf("............", "XXXXXXXXXXXX", "X..........X", "X.......XX.X", "X.......XX.X", "X..X.......X", "X.XXX...X..X", "XXXXXX.XXX.X", "XXXXXXXXXXXX", "XXXXXXXXXXXX")
    val folder = listOf("............", ".XXXX.......", "XXXXXX......", "XXXXXXXXXXXX", "X..........X", "X..........X", "X..........X", "X..........X", "X..........X", "XXXXXXXXXXXX")
    val apps = listOf("............", ".XXXX..XXXX.", ".XXXX..XXXX.", ".XXXX..XXXX.", ".XXXX..XXXX.", "............", "............", ".XXXX..XXXX.", ".XXXX..XXXX.", ".XXXX..XXXX.", ".XXXX..XXXX.", "............")
    val text = listOf("............", "XXXXXXXXXXXX", "............", "............", "XXXXXXXXX...", "............", "............", "XXXXXXXXXXXX", "............", "............", "XXXXXX......")
    val up = listOf(".....XX.....", "....XXXX....", "...XXXXXX...", "..XXXXXXXX..", ".XXX.XX.XXX.", ".XX..XX..XX.", ".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....")
    val down = listOf(".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....", ".....XX.....", ".XX..XX..XX.", ".XXX.XX.XXX.", "..XXXXXXXX..", "...XXXXXX...", "....XXXX....", ".....XX.....")
    val clock = listOf("...XXXXXX...", "..X......X..", ".X...XX...X.", "X....XX....X", "X....XX....X", "X....XX....X", "X....XXXX..X", "X....XXXX..X", "X..........X", ".X........X.", "..X......X..", "...XXXXXX...")
    val disk = listOf("...XXXXXXXX.", "..XX......X.", ".XX.X.X.X.X.", ".X..X.X.X.X.", ".X..X.X.X.X.", ".X........X.", ".X.XXXXXX.X.", ".X.XXXXXX.X.", ".X.XXXXXX.X.", ".X.XXXXXX.X.", ".X........X.", ".XXXXXXXXXX.")
    val hand = listOf("...XXXXXX...", "..XX....XX..", ".XXXX....XX.", "XX.XXX....XX", "X...XXX....X", "X....XXX...X", "X.....XXX..X", "X......XXX.X", "XX......XXXX", ".XX......XX.", "..XX....XX..", "...XXXXXX...")
    val wifi = listOf("............", "..XXXXXXXX..", ".XX......XX.", "XX........XX", "...XXXXXX...", "..XX....XX..", "............", "....XXXX....", "...XX..XX...", "............", ".....XX.....", ".....XX.....")
    val gear = listOf("....XXXX....", "..X.XXXX.X..", ".XXXXXXXXXX.", "..XXX..XXX..", "XXXX....XXXX", "XXX......XXX", "XXX......XXX", "XXXX....XXXX", "..XXX..XXX..", ".XXXXXXXXXX.", "..X.XXXX.X..", "....XXXX....")
    val camera = listOf("............", "...XXXXXX...", "..XX....XX..", "XXXXXXXXXXXX", "X..........X", "X...XXXX...X", "X..X....X..X", "X..X....X..X", "X...XXXX...X", "X..........X", "XXXXXXXXXXXX")
    val play = listOf("............", "...X........", "...XXX......", "...XXXXX....", "...XXXXXXX..", "...XXXXXXX..", "...XXXXX....", "...XXX......", "...X........")
    val video = listOf("XXXXXXXXXXXX", "X..........X", "X...X......X", "X...XXX....X", "X...XXXXX..X", "X...XXX....X", "X...X......X", "X..........X", "XXXXXXXXXXXX")
    val audio = listOf(".....XXXXXX.", ".....XXXXXX.", ".....X....X.", ".....X....X.", ".....X....X.", ".....X....X.", "..XXXX..XXX.", ".XXXXX.XXXX.", ".XXXXX.XXXX.", "..XXX...XX..")
    val file = listOf("..XXXXXX....", "..X....XX...", "..X....X.X..", "..X....XXXX.", "..X.......X.", "..X.......X.", "..X.......X.", "..X.......X.", "..X.......X.", "..X.......X.", "..XXXXXXXXX.")
    val document = listOf("..XXXXXX....", "..X....XX...", "..X....X.X..", "..X....XXXX.", "..X.......X.", "..X.XXXXX.X.", "..X.......X.", "..X.XXXXX.X.", "..X.......X.", "..X.XXXXX.X.", "..XXXXXXXXX.")
    val pdf = listOf("..XXXXXX....", "..X....XX...", "..X....X.X..", "..X....XXXX.", "..X.......X.", "..XXXXXXXXX.", "..XXXXXXXXX.", "..XXXXXXXXX.", "..X.......X.", "..X.......X.", "..XXXXXXXXX.")
    val archive = listOf("XXXXXXXXXXXX", "X....XX....X", "XXXXXXXXXXXX", ".X...XX...X.", ".X........X.", ".X...XX...X.", ".X........X.", ".X...XX...X.", ".X........X.", ".XXXXXXXXXX.")
}

/**
 * Draws the grid with a whole number of device pixels per block, centred, so
 * blocks touch exactly and no seam shows at any density.
 */
@Composable
fun PixelIcon(rows: List<String>, color: Color, size: Dp = 24.dp, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        val grid = maxOf(12, rows.maxOfOrNull { it.length } ?: 0, rows.size)
        val cell = maxOf(1, (this.size.width / grid).toInt())
        val left = ((this.size.width - cell * grid) / 2f).toInt().toFloat()
        val top = ((this.size.height - cell * grid) / 2f).toInt().toFloat()
        for ((y, row) in rows.withIndex()) {
            var x = 0
            while (x < row.length) {
                if (row[x] == 'X') {
                    var end = x
                    while (end < row.length && row[end] == 'X') end++
                    drawRect(color, Offset(left + x * cell, top + y * cell), Size(((end - x) * cell).toFloat(), cell.toFloat()))
                    x = end
                } else {
                    x++
                }
            }
        }
    }
}

/** Marks keyboard and switch focus with a visible ring. */
@Composable
fun Modifier.focusRing(): Modifier {
    var focused by remember { mutableStateOf(false) }
    return this.onFocusChanged { focused = it.isFocused }
        .then(if (focused) Modifier.border(2.dp, Colors.GoldLight) else Modifier)
}

@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, height: Dp = 60.dp, size: TextUnit = 17.sp) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(
        modifier
            .fillMaxWidth()
            .padding(end = 4.dp, bottom = 4.dp)
            .heightIn(min = height)
            .drawBehind {
                if (!pressed) drawRect(Colors.GoldShadow, Offset(4.dp.toPx(), 4.dp.toPx()), this.size)
            }
            .background(if (pressed) Colors.GoldLight else Colors.Gold)
            .focusRing()
            .clickable(source, null, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        T(text, Modifier.padding(horizontal = 12.dp, vertical = 8.dp), size = size, weight = FontWeight.ExtraBold, color = Colors.Bg, align = TextAlign.Center)
    }
}

@Composable
fun OutlineButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    height: Dp = 54.dp,
    size: TextUnit = 15.sp,
    color: Color = Colors.Text,
    icon: List<String>? = null,
) {
    Row(
        modifier
            .heightIn(min = height)
            .border(1.dp, color)
            .focusRing()
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) PixelIcon(icon, color, 16.dp)
        T(text, size = size, weight = FontWeight.Bold, color = color, align = TextAlign.Center)
    }
}

/** 20 blocks; [percent] lights them in steps of 5. */
@Composable
fun Blocks(percent: Int, height: Dp, modifier: Modifier = Modifier, label: String? = null) {
    val lit = Format.blocks(percent)
    Row(
        modifier
            .fillMaxWidth()
            .semantics {
                if (label != null) contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(percent.toFloat(), 0f..100f)
            },
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        for (i in 0 until 20) {
            Box(Modifier.weight(1f).height(height).background(if (i < lit) Colors.Gold else Colors.BlockOff))
        }
    }
}

/** A bordered panel with the dithered edge on top. */
@Composable
fun Panel(modifier: Modifier = Modifier, dither: Boolean = true, content: @Composable () -> Unit) {
    Column(modifier.fillMaxWidth().border(1.dp, Colors.Gray).background(Colors.Panel)) {
        if (dither) Sprite(R.drawable.sprite_dither, 360.dp, 14.dp, Modifier.fillMaxWidth(), stretch = true)
        content()
    }
}

/** The dotted path between two phones. */
@Composable
fun DottedLine(modifier: Modifier = Modifier) {
    Box(
        modifier.height(6.dp).drawBehind {
            var x = 0f
            val on = 6.dp.toPx()
            val period = 18.dp.toPx()
            while (x < size.width) {
                drawRect(Colors.Dash, Offset(x, 0f), Size(minOf(on, size.width - x), size.height))
                x += period
            }
        },
    )
}

/** A blinking block, still when the person asked for less motion. */
@Composable
fun Cursor(width: Dp, height: Dp, modifier: Modifier = Modifier) {
    val still = reducedMotion()
    val alpha = if (still) {
        1f
    } else {
        val transition = rememberInfiniteTransition(label = "cursor")
        transition.animateFloat(
            0f,
            1f,
            infiniteRepeatable(
                keyframes {
                    durationMillis = 1100
                    1f at 0
                    1f at 549
                    0f at 550
                    0f at 1100
                },
                RepeatMode.Restart,
            ),
            label = "blink",
        ).value
    }
    Box(modifier.size(width, height).background(Colors.Gold.copy(alpha = if (alpha > 0.5f) 1f else 0f)))
}

/** The whole trip of the parcel, 0 to 1; stands still when motion is off. */
@Composable
fun tripPosition(): Float {
    if (reducedMotion()) return 0.5f
    val transition = rememberInfiniteTransition(label = "trip")
    return transition.animateFloat(
        0f,
        1f,
        infiniteRepeatable(tween(1800, easing = LinearEasing), RepeatMode.Restart),
        label = "parcel",
    ).value
}

/** One round of the parcel that waits for an answer, 0 to 1, as a state: read it where the layout is placed. */
@Composable
fun hopPosition(): State<Float> {
    val transition = rememberInfiniteTransition(label = "hop")
    return transition.animateFloat(
        0f,
        1f,
        infiniteRepeatable(tween(Motion.HOP_MILLIS, easing = LinearEasing), RepeatMode.Restart),
        label = "parcel",
    )
}

/** The slow trip of the parcel on the home screen, 0 to 1, as a state: read it where the layout is placed. */
@Composable
fun driftPosition(): State<Float> {
    val transition = rememberInfiniteTransition(label = "drift")
    return transition.animateFloat(
        0f,
        1f,
        infiniteRepeatable(tween(6000, easing = LinearEasing), RepeatMode.Restart),
        label = "parcel",
    )
}

@Composable
fun FullWidth(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Box(Modifier.widthIn(max = 600.dp).fillMaxSize()) { content() }
    }
}
