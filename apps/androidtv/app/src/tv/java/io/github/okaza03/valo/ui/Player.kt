// Full-screen playback on the TV (VideoPlayer has the rest). The controls
// (ExoPlayer's own) show the title on top while they're up. Holding OK opens
// the subtitles.
package io.github.okaza03.valo.ui

import androidx.compose.ui.draw.clip
import androidx.compose.runtime.SideEffect
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.border
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.core.tween
import androidx.compose.animation.AnimatedVisibility
import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.ui.PlayerView
import androidx.tv.material3.Text
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Item
import io.github.okaza03.valo.Screen
import io.github.okaza03.valo.Subtitle

/** Left and right jump this far, in seconds. */
private const val SKIP_S = 10

/**
 * The player's view while one is on screen. When the controls hide while one
 * of their buttons has focus (after picking subtitles, say), Android hands
 * focus to the window instead, and the remote's keys stop reaching the
 * player; MainActivity sends them back here.
 */
object PlayerKeys {
    var view: PlayerView? = null
    /** OK held down (or the remote's subtitles key): the subtitle panel. */
    var onHold: (() -> Unit)? = null
    /** Sees every key first, and returns whether it used it. */
    var onKey: ((KeyEvent) -> Boolean)? = null
}

@Composable
fun PlayerScreen(model: AppModel, item: Item, screen: Screen.Player) {
    val key = screen.episodeId ?: item.id
    var panel by remember(key) { mutableStateOf(false) }

    // hold OK for the subtitle panel
    DisposableEffect(key) {
        PlayerKeys.onHold = { panel = true }
        onDispose { PlayerKeys.onHold = null }
    }

    VideoPlayer(
        model, item, screen,
        setup = {
            isFocusable = true
            isFocusableInTouchMode = true
            post { requestFocus() }
        },
        onView = { PlayerKeys.view = it },
        // the focused button just disappeared: keep the remote on the player
        onHud = { up -> if (!up) requestFocus() },
    ) { s ->
        val skips = remember(key) { Skips() }
        // "Play now" rather than "Cancel"
        var playNow by remember(key) { mutableStateOf(true) }
        // over the bare picture only: the controls have a Next button, and need the keys
        val offer = s.prompt.takeIf { !s.hud && !panel && s.error == null }
        // the key that went down on an offer: one let go here may have been pressed for something else
        val pressed = remember(key) { intArrayOf(0) }
        SideEffect {
            PlayerKeys.onKey = onKey@{ e ->
                if (panel || s.hud || s.error != null) return@onKey false
                val down = e.action == KeyEvent.ACTION_DOWN
                val up = !down && pressed[0] == e.keyCode
                pressed[0] = if (down && offer != null) e.keyCode else 0
                val left = e.keyCode == KeyEvent.KEYCODE_DPAD_LEFT
                when (e.keyCode) {
                    KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> {
                        if (offer is Prompt.UpNext) {
                            if (down) playNow = left
                        } else if (down) {
                            val by = if (left) -SKIP_S else SKIP_S
                            s.skip(by)
                            skips.add(by)
                        }
                        true
                    }
                    KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> {
                        if (offer != null && up) if (offer is Prompt.Skip || playNow) s.accept() else s.decline()
                        offer != null
                    }
                    KeyEvent.KEYCODE_BACK -> {
                        if (offer is Prompt.UpNext && up) s.decline()
                        offer is Prompt.UpNext
                    }
                    else -> false
                }
            }
        }
        DisposableEffect(Unit) { onDispose { PlayerKeys.onKey = null } }
        SkipNote(skips)
        Offers(item, s, offer, playNow)

        val fade = if (potato) 0 else 200
        AnimatedVisibility(s.hud && s.error == null, enter = fadeIn(tween(fade)), exit = fadeOut(tween(fade))) {
            Column(
                Modifier.fillMaxWidth()
                    .background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.7f), Color.Transparent)))
                    .padding(start = EDGE, end = EDGE, top = 28.dp, bottom = 40.dp),
            ) {
                Text(
                    item.title, color = Color.White, fontSize = 24.sp, fontWeight = FontWeight.Bold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                val episode = s.episode
                if (episode != null) {
                    val season = item.seasons.find { c -> c.episodes.any { it.id == episode.id } }
                    val what = listOfNotNull(
                        season?.code(episode.number),
                        episode.title.takeIf { it.isNotEmpty() },
                    ).joinToString("  ·  ")
                    Text(what, color = Color.White.copy(alpha = 0.8f), fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.height(6.dp))
                MonoText("Hold OK for subtitles", 13.sp, Color.White.copy(alpha = 0.6f))
            }
        }
        if (panel) {
            SubtitlePanel(
                files = s.files, fromAddons = s.fromAddons, embedded = s.embedded, picked = s.picked, delayMs = s.delayMs,
                loading = s.loading, error = s.subError,
                onPick = s.pick, onDelay = s.setDelay, onClose = { panel = false },
            )
        }
        s.error?.let {
            val again = remember { FocusRequester() }
            LaunchedEffect(Unit) { again.focusSoon() }
            Modal(640.dp, { model.back() }, footer = {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvButton("Try again", s.retry, Modifier.focusRequester(again), primary = true)
                    TvButton("Back", { model.back() })
                }
            }) { Text(it, color = ERROR, fontSize = 18.sp, modifier = Modifier.padding(horizontal = 32.dp)) }
        }
    }
}

/**
 * "Skip intro", or the next episode's card near the end, sliding in at the
 * bottom right. They don't take focus: the player hands them OK, Left and Right.
 */
@Composable
private fun BoxScope.Offers(item: Item, s: PlayerState, offer: Prompt?, playNow: Boolean) {
    // what it was stays readable while it leaves
    var last by remember { mutableStateOf(offer) }
    if (offer != null) last = offer
    val ms = if (potato) 0 else 300
    AnimatedVisibility(
        offer != null, Modifier.align(Alignment.BottomEnd).padding(end = EDGE, bottom = EDGE),
        enter = slideInHorizontally(tween(ms)) { it } + fadeIn(tween(ms)), exit = fadeOut(tween(ms)),
    ) {
        val next = s.next
        when (val p = last) {
            is Prompt.Skip -> OfferButton(p.label, true)
            is Prompt.UpNext -> if (next != null) Row(
                Modifier.clip(RoundedCornerShape(8.dp)).background(SURFACE.copy(alpha = 0.95f)).padding(14.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Art(next.still ?: item.backdrop, Modifier.width(200.dp).aspectRatio(16f / 9f).clip(RoundedCornerShape(4.dp)))
                Column(Modifier.width(260.dp)) {
                    MonoText("Up next in ${p.seconds} s", 14.sp, MUTED)
                    Spacer(Modifier.height(4.dp))
                    val season = item.seasons.find { c -> c.episodes.any { it.id == next.id } }
                    Text(
                        listOfNotNull(season?.code(next.number), next.title.takeIf { it.isNotEmpty() }).joinToString("  ·  "),
                        color = TEXT, fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OfferButton("Play now", playNow)
                        OfferButton("Cancel", !playNow)
                    }
                }
            }
            null -> {}
        }
    }
}

/** Looks like a [TvButton]; `on`: the one OK presses. */
@Composable
private fun OfferButton(text: String, on: Boolean) {
    val shape = RoundedCornerShape(2.dp)
    Box(
        Modifier.height(40.dp).background(if (on) Color.White else Color.Black.copy(alpha = 0.5f), shape)
            .border(1.dp, if (on) Color.White else LINE_HI, shape).padding(horizontal = 18.dp),
        contentAlignment = Alignment.Center,
    ) { MonoText(text, 14.sp, if (on) INK else TEXT) }
}

/** Off, the files and the video's own tracks to pick from, and a file's timing. */
@Composable
private fun SubtitlePanel(
    files: List<Subtitle>,
    fromAddons: List<Subtitle>,
    embedded: List<SubPick.Embedded>,
    picked: SubPick,
    delayMs: Long,
    loading: Boolean,
    error: String?,
    onPick: (SubPick) -> Unit,
    onDelay: (Long) -> Unit,
    onClose: () -> Unit,
) {
    val current = remember { FocusRequester() }
    LaunchedEffect(Unit) { current.focusSoon() }
    @Composable
    fun Choice(text: String, p: SubPick) {
        val on = p == picked
        TvButton(
            (if (on) "✓  " else "") + text, { onPick(p) },
            Modifier.fillMaxWidth().then(if (on) Modifier.focusRequester(current) else Modifier), selected = on,
        )
    }

    Modal(560.dp, onClose, dim = 0.2f, footer = {
        if (picked is SubPick.File) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                MonoText("Timing", 13.sp, MUTED)
                Spacer(Modifier.width(12.dp))
                Text(delayText(delayMs), color = if (delayMs == 0L) TEXT else GOLD, fontSize = 15.sp)
            }
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TvButton("−0.5 s", { onDelay(delayMs - 500) })
                TvButton("−0.1 s", { onDelay(delayMs - 100) })
                TvButton("+0.1 s", { onDelay(delayMs + 100) })
                TvButton("+0.5 s", { onDelay(delayMs + 500) })
                if (delayMs != 0L) TvButton("Reset", { onDelay(0) })
            }
            Spacer(Modifier.height(6.dp))
            Text("Minus shows them earlier, plus later.", color = MUTED, fontSize = 14.sp)
            Spacer(Modifier.height(14.dp))
        }
        TvButton("Done", onClose, primary = true, modifier = if (picked == SubPick.Off && files.isEmpty()) Modifier.focusRequester(current) else Modifier)
    }) {
        Column(Modifier.padding(horizontal = 32.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Subtitles", fontSize = 28.sp, fontWeight = FontWeight.Bold, color = TEXT)
            Spacer(Modifier.height(4.dp))
            Choice("Off", SubPick.Off)
            if (files.isNotEmpty()) MonoText("On the server", 13.sp, MUTED)
            for (f in files) Choice(subLabel(f), SubPick.File(f))
            if (embedded.isNotEmpty()) MonoText("In the video", 13.sp, MUTED)
            for (e in embedded) Choice(e.label, e)
            if (fromAddons.isNotEmpty()) MonoText("From the addons", 13.sp, MUTED)
            for (f in fromAddons) Choice(subLabel(f), SubPick.File(f))
            if (loading) Text("Loading the subtitles…", color = MUTED, fontSize = 14.sp)
            error?.let { Text(it, color = ERROR, fontSize = 14.sp) }
            if (picked is SubPick.Embedded) Text("The timing of subtitles in the video can't be moved.", color = MUTED, fontSize = 14.sp)
        }
    }
}
