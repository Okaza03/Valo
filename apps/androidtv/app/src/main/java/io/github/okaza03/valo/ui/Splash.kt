// The wordmark shown after signing in, while the library loads.
package io.github.okaza03.valo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorPath
import androidx.compose.ui.graphics.vector.toPath
import androidx.compose.ui.res.vectorResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.okaza03.valo.R
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin

/** On the way to the library it stays at least this long, so the letters all land. */
private const val HOLD_MS = 1500L

/** The letters come in one after the other: V, A, L, O. */
private const val STAGGER_MS = 130
private const val LAND_MS = 750
private const val INTRO_MS = 3 * STAGGER_MS + LAND_MS

/** While a big library still loads, a dip in brightness runs through them, then rests. */
private const val DIP_MS = 700
private const val WAVE_MS = 1600

/** Leaving for the library, and the plain fade for everything else. */
private const val LEAVE_MS = 750
private const val FADE_MS = 350

/** Where each letter starts, in wordmark.xml's units: V, A and L slide along their own slant, O rolls in. */
private val FROM = listOf(Offset(-150f, -300f), Offset(-150f, 300f), Offset(-150f, -300f), Offset(420f, 0f))
private const val ROLL = 220f
private val O_CENTER = Offset(611f, 115f)

/** The opening in the A, which the way out flies through. */
private val A_OPENING = Offset(328f, 112f)

/** A little past its place, then back. */
private val Land = CubicBezierEasing(0.2f, 1.2f, 0.35f, 1f)

private fun part(x: Float, from: Float, to: Float) = ((x - from) / (to - from)).coerceIn(0f, 1f)

/**
 * The letters fly in, it waits for `ready`, then the view goes through the A
 * into the library and `done` is called. `hold` (the library opened) keeps it
 * up for HOLD_MS; anything else, like an error, fades in straight away. In
 * potato mode the wordmark stands still and fades.
 */
@Composable
fun Splash(ready: Boolean, hold: Boolean, done: () -> Unit) {
    val isReady by rememberUpdatedState(ready)
    val isHold by rememberUpdatedState(hold)
    val word = ImageVector.vectorResource(R.drawable.wordmark)
    val letters = remember(word) { word.root.filterIsInstance<VectorPath>().map { it.pathData.toPath() } }
    // both in ms
    val intro = remember { Animatable(if (potato) INTRO_MS.toFloat() else 0f) }
    val wave = remember { Animatable(0f) }
    val leave = remember { Animatable(0f) }
    val fade = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        val start = System.currentTimeMillis()
        if (!potato) launch {
            intro.animateTo(INTRO_MS.toFloat(), tween(INTRO_MS, easing = LinearEasing))
            delay(HOLD_MS - INTRO_MS)
            while (!isReady) {
                wave.snapTo(0f)
                wave.animateTo(WAVE_MS.toFloat(), tween(WAVE_MS, easing = LinearEasing))
            }
        }
        snapshotFlow { isReady }.first { it }
        if (isHold) delay(HOLD_MS - (System.currentTimeMillis() - start))
        if (isHold && !potato) leave.animateTo(1f, tween(LEAVE_MS, easing = LinearEasing))
        else fade.animateTo(0f, tween(FADE_MS))
        done()
    }
    Canvas(
        Modifier.fillMaxSize().semantics {
            contentDescription = "Valo"
            role = Role.Image
        },
    ) {
        val out = leave.value
        drawRect(BG, alpha = fade.value * (1f - part(out, 0.5f, 0.9f)))
        // a small step back, then faster and faster through the A
        val rush = part(out, 0.25f, 1f)
        val zoom = (1f - 0.12f * sin(PI.toFloat() / 2 * part(out, 0f, 0.25f))) * exp(3.6f * rush * rush)
        val shown = fade.value * (1f - part(out, 0.75f, 1f))
        val unit = 280.dp.toPx() / word.viewportWidth
        withTransform({
            translate((size.width - word.viewportWidth * unit) / 2, (size.height - word.viewportHeight * unit) / 2)
            scale(unit, unit, Offset.Zero)
            scale(zoom, zoom, A_OPENING)
        }) {
            letters.forEachIndexed { i, letter ->
                val late = i * STAGGER_MS
                val t = part(intro.value - late, 0f, LAND_MS.toFloat())
                val away = 1f - Land.transform(t)
                val dip = sin(PI.toFloat() * part(wave.value - late, 0f, DIP_MS.toFloat()))
                withTransform({
                    translate(FROM[i].x * away, FROM[i].y * away)
                    if (i == letters.lastIndex) rotate(ROLL * away, O_CENTER)
                }) {
                    drawPath(letter, Color.White, alpha = shown * part(t, 0f, 0.3f) * (1f - 0.65f * dip))
                }
            }
        }
    }
}
