// The home page: the focused title's artwork and details on top, rows of
// titles below (Continue watching, My list, Recently added, Top rated,
// Movies, TV shows, genres and the addons' catalogs), in the order the
// server's admin picked. Hold OK on a card for its menu.
package io.github.okaza03.valo.ui

import kotlinx.coroutines.flow.collectLatest
import androidx.compose.ui.focus.focusRequester
import androidx.compose.runtime.snapshotFlow
import androidx.compose.animation.core.tween
import androidx.compose.animation.Crossfade
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Item
import io.github.okaza03.valo.Kind
import io.github.okaza03.valo.Library
import io.github.okaza03.valo.Screen
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun HomeScreen(model: AppModel, lib: Library) {
    val rows by model.home(lib)
    var focused by remember { mutableStateOf(rows.firstOrNull()?.cards?.firstOrNull()?.item) }
    val target = model.homeFocus?.takeIf { k -> rows.any { r -> r.cards.any { it.key == k } } }
        ?: rows.firstOrNull()?.cards?.firstOrNull()?.key
    // what the top shows: the focused title, once the remote rests on it
    var rested by remember { mutableStateOf(focused) }
    LaunchedEffect(Unit) {
        snapshotFlow { focused }.collectLatest {
            delay(200)
            rested = it
        }
    }
    val requester = remember { FocusRequester() }
    // the page's first card, and whether focus is past it: Back goes there before it leaves the app
    val top = remember { FocusRequester() }
    val firstKey = rows.firstOrNull()?.cards?.firstOrNull()?.key
    var deep by remember { mutableStateOf(target != firstKey) }
    val scope = rememberCoroutineScope()
    // again after a search, which replaced the rows
    LaunchedEffect(model.query.isBlank()) {
        if (model.query.isNotBlank()) return@LaunchedEffect
        // bring the remembered card's row into view, or there's nothing to focus
        val row = rows.indexOfFirst { r -> r.cards.any { it.key == target } }
        if (row >= 0) model.homeList.scrollToItem(row)
        requester.focusSoon()
    }

    // Continue watching shows up once progress arrives from the server. The
    // list keeps the row you're on in place, which would push it out of view.
    // (Not for My list, which appears when you add to it: the card you're on stays in view.)
    val firstRow = rows.firstOrNull()?.title
    LaunchedEffect(firstRow) {
        if (firstRow == "Continue watching" && model.homeList.firstVisibleItemIndex <= 1) model.homeList.scrollToItem(0)
    }

    BackHandler(deep && model.query.isBlank()) {
        deep = false
        scope.launch {
            model.homeList.scrollToItem(0)
            rows.firstOrNull()?.let { model.homeRows[it.key] }?.scrollToItem(0)
            top.focusSoon()
        }
    }

    Box(Modifier.fillMaxSize().background(BG)) {
        if (model.query.isBlank()) Fading(rested) { Backdrop(it?.backdrop ?: it?.poster) }
        LibraryPage(model, lib, Screen.Home) { Column(Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxWidth().height(190.dp)) { Fading(rested) { Hero(it) } }
            if (rows.isEmpty()) {
                Text(
                    "No movies or series were found on this server.",
                    color = MUTED, fontSize = 18.sp, modifier = Modifier.padding(horizontal = EDGE),
                )
            }
            LazyColumn(
                state = model.homeList,
                contentPadding = PaddingValues(bottom = EDGE),
                verticalArrangement = Arrangement.spacedBy(24.dp),
                modifier = Modifier.fillMaxWidth().weight(1f),
            ) {
                items(rows, key = { it.key }) { row ->
                    val state = model.homeRows.getOrPut(row.key) { LazyListState() }
                    CardRow(row, state, target, requester, firstKey, top, onFocus = { card ->
                        focused = card.item
                        deep = card.key != firstKey
                        model.homeFocus = card.key
                    }, onClick = { model.push(it.open) }, menu = { card ->
                        if (card.removable) {
                            listOf(
                                MenuItem("Remove from Continue watching") {
                                    model.hide(card.item.id)
                                    // its card is gone: on to the first one once the row redraws
                                    scope.launch {
                                        delay(50)
                                        requester.focusSoon()
                                    }
                                },
                                MenuItem("Open ${card.item.title}") { model.push(Screen.Details(card.item.id)) },
                            )
                        } else {
                            listOf(listItem(model, card.item))
                        }
                    })
                }
            }
        } }
    }
}

/** One title fading into the next: its artwork and its text together. */
@Composable
private fun Fading(item: Item?, content: @Composable BoxScope.(Item?) -> Unit) {
    Crossfade(item, animationSpec = tween(if (potato) 0 else 350), label = "title") { Box(Modifier.fillMaxSize()) { content(it) } }
}

/** The focused title, large. */
@Composable
private fun Hero(item: Item?) {
    Column(Modifier.fillMaxSize().padding(start = EDGE, top = 8.dp)) {
        if (item == null) return@Column
        if (item.logo != null) {
            Logo(item.logo, item.title, Modifier.height(80.dp).width(320.dp))
        } else {
            Text(
                item.title, fontSize = 32.sp, fontWeight = FontWeight.Bold, color = TEXT,
                maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.fillMaxWidth(0.55f),
            )
        }
        Spacer(Modifier.height(10.dp))
        Text(metaLine(item), color = MUTED, fontSize = 15.sp)
        Spacer(Modifier.height(10.dp))
        Text(
            item.overview, color = TEXT, fontSize = 15.sp, maxLines = 3, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.fillMaxWidth(0.5f),
        )
    }
}

@Composable
private fun CardRow(
    row: HomeRow,
    state: LazyListState,
    target: String?,
    requester: FocusRequester,
    firstKey: String?,
    top: FocusRequester,
    onFocus: (HomeCard) -> Unit,
    onClick: (HomeCard) -> Unit,
    menu: (HomeCard) -> List<MenuItem>,
) {
    Column {
        MonoText(row.title, 14.sp, modifier = Modifier.padding(start = EDGE, bottom = 10.dp))
        LazyRow(
            state = state,
            contentPadding = PaddingValues(horizontal = EDGE),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            items(row.cards, key = { it.key }) { card ->
                WithMenu({ menu(card) }) { m, open ->
                    ArtCard(
                        art = card.art, title = card.title, sub = card.sub,
                        width = if (row.wide) 200.dp else 112.dp,
                        ratio = if (row.wide) 16f / 9f else 2f / 3f,
                        progress = card.progress,
                        watched = card.watched,
                        plays = row.wide,
                        onClick = { onClick(card) },
                        onLongClick = open,
                        onFocus = { onFocus(card) },
                        focusRequester = if (card.key == target) requester else null,
                        modifier = if (card.key == firstKey) m.focusRequester(top) else m,
                    )
                }
            }
        }
    }
}
