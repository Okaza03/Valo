// The wordmark shown after signing in, while the library loads.
package io.github.okaza03.valo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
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
import kotlin.math.sin

/** On the way to the library it stays at least this long, so the letters all land. */
private const val HOLD_MS = 1200L

/** The letters come in one after the other: V, A, L, O. */
private const val STAGGER_MS = 110
private const val RISE_MS = 600
private const val INTRO_MS = 3 * STAGGER_MS + RISE_MS

/** While a big library still loads, a dip in brightness runs through them, then rests. */
private const val DIP_MS = 700
private const val WAVE_MS = 1600

/**
 * The letters rise in, it waits for `ready`, then fades out and calls `done`.
 * `hold` (the library opened) keeps it up for HOLD_MS; an error shows straight
 * away. In potato mode the wordmark stands still.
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
    val cover = remember { Animatable(1f) }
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
        cover.animateTo(0f, tween(350, easing = FastOutSlowInEasing))
        done()
    }
    Box(
        Modifier.fillMaxSize().graphicsLayer { alpha = cover.value }.background(BG),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(
            Modifier.width(280.dp).aspectRatio(word.viewportWidth / word.viewportHeight)
                .graphicsLayer {
                    // comes a little closer as it leaves
                    val s = if (potato) 1f else 1f + 0.08f * (1f - cover.value)
                    scaleX = s
                    scaleY = s
                }
                .semantics {
                    contentDescription = "Valo"
                    role = Role.Image
                },
        ) {
            scale(size.width / word.viewportWidth, pivot = Offset.Zero) {
                letters.forEachIndexed { i, letter ->
                    val late = i * STAGGER_MS
                    val up = LinearOutSlowInEasing.transform(((intro.value - late) / RISE_MS).coerceIn(0f, 1f))
                    val dip = sin(PI.toFloat() * ((wave.value - late) / DIP_MS).coerceIn(0f, 1f))
                    translate(top = (1f - up) * word.viewportHeight / 2) {
                        drawPath(letter, Color.White, alpha = up * (1f - 0.65f * dip))
                    }
                }
            }
        }
    }
}
