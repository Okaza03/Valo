// What the player offers and says over the picture: skipping an intro or
// recap, the next episode near the end, and how far a skip went.
package io.github.okaza03.valo.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.okaza03.valo.Markers
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.ceil

/** Without known credits, the next episode is offered this long before the end, in seconds. */
private const val NEXT_NEAR_END = 30.0

/** What the player offers right now. */
sealed interface Prompt {
    /** Jump over the intro or recap. */
    data class Skip(val label: String, val toMs: Long) : Prompt
    /** The next episode starts by itself in this many seconds. */
    data class UpNext(val seconds: Int) : Prompt
}

/** The offer at `pos` of `dur` seconds. */
fun promptAt(pos: Double, dur: Double, m: Markers?, hasNext: Boolean): Prompt? {
    fun inside(t: List<Double>?) = t != null && t.size == 2 && pos >= t[0] && pos < t[1]
    val credits = m?.credits?.takeIf { it.size == 2 && it[1] > it[0] }
    val ending = if (credits != null) inside(credits) else dur - pos <= NEXT_NEAR_END
    return when {
        m != null && inside(m.recap) -> Prompt.Skip("Skip recap", (m.recap!![1] * 1000).toLong())
        m != null && inside(m.intro) -> Prompt.Skip("Skip intro", (m.intro!![1] * 1000).toLong())
        // not for a clip that's over before it could be read
        hasNext && dur > 4 * NEXT_NEAR_END && ending -> Prompt.UpNext(ceil(dur - pos).toInt().coerceAtLeast(0))
        else -> null
    }
}

/** How far the last skips went together: quick ones the same way add up. */
class Skips {
    var seconds by mutableIntStateOf(0)
        private set
    var count by mutableIntStateOf(0)
        private set
    var shown by mutableStateOf(false)

    fun add(by: Int) {
        seconds = if (shown && seconds * by > 0) seconds + by else by
        shown = true
        count++
    }
}

/** "+20 s" on the side it went to, fading out. */
@Composable
fun BoxScope.SkipNote(skips: Skips) {
    LaunchedEffect(skips.count) {
        if (skips.count == 0) return@LaunchedEffect
        delay(900)
        skips.shown = false
    }
    val back = skips.seconds < 0
    val ms = if (potato) 0 else 180
    AnimatedVisibility(
        skips.shown, Modifier.align(if (back) Alignment.CenterStart else Alignment.CenterEnd).padding(horizontal = 96.dp),
        enter = fadeIn(tween(ms)), exit = fadeOut(tween(ms * 2)),
    ) {
        BasicText(
            "${if (back) "−" else "+"}${abs(skips.seconds)} s",
            Modifier.clip(RoundedCornerShape(24.dp)).background(Color.Black.copy(alpha = 0.6f)).padding(20.dp, 10.dp),
            style = TextStyle(color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold, fontFamily = Sans),
        )
    }
}
