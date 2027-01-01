// The page that's up. One left for a page deeper in keeps its place (how far
// it's scrolled, the season picked), so Back lands where you were.
package io.github.okaza03.valo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Screen

/** `slide`: new pages come in from this far to the right, earlier ones from the left. */
@Composable
fun Pages(model: AppModel, slide: Dp = 0.dp, page: @Composable (Screen) -> Unit) {
    val kept = rememberSaveableStateHolder()
    val places = model.places
    val seen = remember { ArrayList<String>() }
    // a page that was left for good is forgotten
    LaunchedEffect(places) {
        seen.filter { it !in places }.forEach(kept::removeState)
        seen.clear()
        seen += places
    }
    val depth = remember { intArrayOf(places.size) }
    val from = if (places.size < depth[0]) -slide else slide
    SideEffect { depth[0] = places.size }
    val at = places.last()
    val screen = model.screen
    key(at) {
        kept.SaveableStateProvider(at) {
            // the video draws on a surface of its own, which can't fade
            Box(Modifier.fillMaxSize().then(if (screen is Screen.Player) Modifier else Modifier.softly(from))) { page(screen) }
        }
    }
}

/** Fades in as it appears, sliding in from `x` to the side; at once in potato mode. */
@Composable
fun Modifier.softly(x: Dp = 0.dp, ms: Int = 220): Modifier {
    val shown = remember { Animatable(if (potato) 1f else 0f) }
    val from = remember { x }
    LaunchedEffect(Unit) { shown.animateTo(1f, tween(ms)) }
    return graphicsLayer {
        alpha = shown.value
        translationX = (1 - shown.value) * from.toPx()
    }
}
