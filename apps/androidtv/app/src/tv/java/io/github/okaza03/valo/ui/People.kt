// Person pages (a cast member, director or creator, built from what the
// library knows about them, and everything they've been in from Wikidata)
// and the signed-in user's profile page, with
// watching stats and "Your devices" (the desktop app's browse/people.rs).
package io.github.okaza03.valo.ui

import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Devices
import io.github.okaza03.valo.Filter
import io.github.okaza03.valo.Films
import io.github.okaza03.valo.Item
import io.github.okaza03.valo.Kind
import io.github.okaza03.valo.Library
import io.github.okaza03.valo.Screen

@Composable
fun PersonScreen(model: AppModel, lib: Library, name: String) {
    val p = remember(lib, name) { Person(lib, name) }
    val titles = p.titles
    val first = remember { FocusRequester() }
    val place = rememberPlace()
    LaunchedEffect(name) {
        model.discover.loadFilms(name)
        place.land(first)
    }
    // their best-known part: the highest-scored title they acted in
    val known = (p.movies + p.shows).maxByOrNull { it.item.score ?: 0f }
    val costars = top(
        titles.flatMap { i -> (i.cast.map { it.name } + i.makers).distinct() }.filter { !same(it, name) }, 8,
    )
    // the filmography: ids (and whether the server has them), then the titles the filter leaves
    val films = model.discover.filmography(name)
    val filmIds = remember(lib, films) { (films as? Films.Done)?.let { model.discover.credits(lib, it.f) }.orEmpty() }
    var filmFilter by rememberSaveable { mutableStateOf(FilmFilter.All) }
    val shownFilms = filmIds.filter { (_, ours) ->
        when (filmFilter) {
            FilmFilter.All -> true
            FilmFilter.OnServer -> ours
            FilmFilter.NotOnServer -> !ours
        }
    }.mapNotNull { (id, _) -> model.discover.find(lib, id) }

    Box(Modifier.fillMaxSize().background(BG)) {
        Backdrop(titles.filter { it.backdrop != null }.maxByOrNull { it.year ?: 0 }?.backdrop)
        LazyColumn(
            contentPadding = PaddingValues(top = EDGE, bottom = EDGE),
            verticalArrangement = Arrangement.spacedBy(28.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            item {
                Row(
                    Modifier.padding(horizontal = EDGE).onFocusChanged { if (it.hasFocus) place.clear() },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(150.dp).clip(CircleShape)) {
                        val photo = p.photo ?: model.discover.personPhoto(name)
                        if (photo != null) Art(photo, Modifier.fillMaxSize()) else Avatar(name, 150.dp)
                    }
                    Spacer(Modifier.width(32.dp))
                    Column(Modifier.fillMaxWidth(0.7f)) {
                        MonoText(p.roles.ifEmpty { listOf("Person") }.joinToString("  ·  "), 13.sp, TEAL)
                        Spacer(Modifier.height(6.dp))
                        Text(name, fontSize = 40.sp, fontWeight = FontWeight.Black, color = TEXT, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Spacer(Modifier.height(6.dp))
                        val n = titles.size
                        Text(
                            listOfNotNull("$n title${if (n == 1) "" else "s"} in your library", span(titles)).joinToString("  ·  "),
                            color = TEXT.copy(alpha = 0.85f), fontSize = 15.sp,
                        )
                        Spacer(Modifier.height(14.dp))
                        if (known != null) {
                            val label = "Known for ${known.item.title}" + (known.character?.let { " as $it" } ?: "")
                            TvButton(label, { model.push(Screen.Details(known.item.id)) }, Modifier.focusRequester(first))
                        } else {
                            TvButton("Back", { model.back() }, Modifier.focusRequester(first))
                        }
                    }
                }
            }
            if (titles.isEmpty()) {
                item { MonoText("Nothing in your library with them", 13.sp, MUTED, Modifier.padding(horizontal = EDGE)) }
            }
            for ((title, list) in listOf("Movies" to p.movies, "TV shows" to p.shows, "Directed" to p.directed, "Created" to p.created)) {
                if (list.isEmpty()) continue
                item(key = title) {
                    Column {
                        RowTitle(title, list.size)
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = EDGE),
                            horizontalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            items(list, key = { it.item.id }) { c ->
                                val year = c.item.year?.toString()
                                val sub = when {
                                    c.character != null && year != null -> "as ${c.character} · $year"
                                    c.character != null -> "as ${c.character}"
                                    else -> year
                                }
                                PosterCard(model, c.item, sub, modifier = place.mark("$title/${c.item.id}"))
                            }
                        }
                    }
                }
            }
            if (costars.isNotEmpty()) {
                item(key = "costars") {
                    Column {
                        RowTitle("Often works with")
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = EDGE),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            items(costars, key = { it.first }) { (who, k) ->
                                val photo = titles.firstNotNullOfOrNull { i -> i.cast.find { same(it.name, who) }?.photo }
                                PersonCard(who, photo, "$k title${if (k == 1) "" else "s"}", place.mark("with/$who")) { model.push(Screen.Person(who)) }
                            }
                        }
                    }
                }
            }
            filmography(model, place, films, filmIds, shownFilms, filmFilter) { filmFilter = it }
            if (titles.isNotEmpty()) {
                item(key = "about") {
                    val genres = top(titles.flatMap { it.genres }, 4)
                    val scores = titles.mapNotNull { it.score }
                    val watched = titles.count { model.status(it) == Filter.Watched }
                    val rows = buildList {
                        if (p.roles.isNotEmpty()) add("Roles" to p.roles.joinToString(", "))
                        for ((k, n) in listOf("Movies" to p.movies.size, "TV shows" to p.shows.size, "Directed" to p.directed.size, "Created" to p.created.size)) {
                            if (n > 0) add(k to n.toString())
                        }
                        span(titles)?.let { add("Years" to it) }
                        if (genres.isNotEmpty()) add("Genres" to genres.joinToString(", ") { it.first })
                        if (scores.isNotEmpty()) add("Average score" to "%.1f".format(scores.average()))
                        add("You've watched" to "$watched of ${titles.size}")
                    }
                    Panel(Modifier.padding(horizontal = EDGE).width(560.dp)) {
                        MonoText("About", 13.sp, TEAL)
                        InfoRows(rows)
                    }
                }
            }
        }
    }
}

/** Which of a person's titles to show. */
private enum class FilmFilter { All, OnServer, NotOnServer }

/** Posters per line in the filmography. */
private const val FILM_COLS = 6

/** Everything a person has been in, and which of it is on the server. */
private fun LazyListScope.filmography(
    model: AppModel, place: Place, films: Films, ids: List<Pair<String, Boolean>>, shown: List<Item>, filter: FilmFilter, onFilter: (FilmFilter) -> Unit,
) {
    item(key = "films") {
        Column(Modifier.padding(horizontal = EDGE)) {
            MonoText("Everything they've been in", 13.sp, TEAL)
            Spacer(Modifier.height(4.dp))
            Text("Filmography", fontSize = 24.sp, fontWeight = FontWeight.Bold, color = TEXT)
            Spacer(Modifier.height(8.dp))
            when (films) {
                Films.Loading -> MonoText("Looking them up…", 13.sp, MUTED)
                is Films.Failed -> Text("Couldn't look them up: ${films.message}", color = MUTED, fontSize = 14.sp)
                is Films.Done -> if (films.f.credits.isEmpty()) Text("Wikidata doesn't list any titles for them.", color = MUTED, fontSize = 14.sp)
            }
        }
    }
    if (ids.isEmpty()) return
    item(key = "films/filter") {
        Column(Modifier.padding(horizontal = EDGE), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            val on = ids.count { it.second }
            Segmented(
                filter,
                listOf(
                    Triple(FilmFilter.All, "All", ids.size),
                    Triple(FilmFilter.OnServer, "On the server", on),
                    Triple(FilmFilter.NotOnServer, "Not on the server", ids.size - on),
                ),
                onFilter,
            )
            if (shown.isEmpty()) MonoText("Nothing here", 13.sp, MUTED)
        }
    }
    // a list item per line: only the posters on screen are loaded, not a whole career's
    items(shown.chunked(FILM_COLS)) { line ->
        Row(Modifier.padding(horizontal = EDGE), horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            for (i in line) {
                val sub = listOfNotNull(i.year?.toString(), if (i.remote) "not on server" else null).joinToString(" · ")
                PosterCard(model, i, sub, modifier = place.mark("film/${i.id}"))
            }
        }
    }
}

@Composable
fun ProfileScreen(model: AppModel, lib: Library) {
    val c = model.client ?: return
    val signedIn = c.token != null
    val name = model.shownName?.takeIf { signedIn } ?: "Guest"
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        first.focusSoon()
        if (signedIn) model.loadDevices()
    }

    val w = WatchStats(model, lib)
    fun time(s: Double) = watchTime(s)

    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to colorFor(name).copy(alpha = 0.35f), 0.4f to BG))) {
        LazyColumn(
            contentPadding = PaddingValues(top = EDGE, bottom = EDGE),
            verticalArrangement = Arrangement.spacedBy(28.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            item {
                Row(Modifier.padding(horizontal = EDGE), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(name, 120.dp)
                    Spacer(Modifier.width(28.dp))
                    Column {
                        MonoText("Profile", 13.sp, TEAL)
                        Spacer(Modifier.height(4.dp))
                        Text(name, fontSize = 40.sp, fontWeight = FontWeight.Black, color = TEXT)
                        Spacer(Modifier.height(4.dp))
                        MonoText("${if (signedIn) "Signed in to" else "Connected to"} ${c.name}  ·  ${c.base}", 13.sp, MUTED)
                        Spacer(Modifier.height(14.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            if (signedIn) {
                                if (model.profile != null) {
                                    TvButton("Switch profile", model::switchProfile, Modifier.focusRequester(first))
                                    TvButton("Sign out", model::signOut)
                                } else {
                                    TvButton("Sign out", model::signOut, Modifier.focusRequester(first))
                                }
                                TvButton("Change server", model::changeServer)
                            } else {
                                TvButton("Change server", model::changeServer, Modifier.focusRequester(first))
                            }
                        }
                    }
                }
            }
            item {
                Row(Modifier.padding(horizontal = EDGE), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    for ((v, label) in listOf(
                        time(w.movieSecs + w.epSecs) to "Time watched",
                        "${w.moviesDone}" to "Movies finished",
                        "${w.epsDone}" to "Episodes finished",
                        "${w.showsDone}" to "Shows completed",
                        "${w.inProgress}" to "In progress",
                        "${w.onList}" to "On My list",
                    )) {
                        Stat(v, label, Modifier.weight(1f))
                    }
                }
            }
            item(key = "recent") {
                Column {
                    RowTitle("Recently watched", w.recent.size.coerceAtMost(15))
                    if (w.recent.isEmpty()) {
                        Text("Nothing watched yet.", color = MUTED, fontSize = 15.sp, modifier = Modifier.padding(horizontal = EDGE))
                    }
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = EDGE),
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        items(w.recent.take(15), key = { it.episodeId ?: it.item.id }) { r ->
                            val state = if (r.e.watched) "Watched" else "%.0f%%".format(r.e.fraction * 100)
                            ArtCard(
                                art = r.art, title = r.item.title, sub = "${r.sub}  ·  $state  ·  ${ago(r.e.updated)}",
                                width = 240.dp, ratio = 16f / 9f, progress = if (r.e.watched) 1f else r.e.fraction,
                                onClick = { model.push(Screen.Details(r.item.id)) },
                            )
                        }
                    }
                }
            }
            item(key = "stats") {
                Row(Modifier.padding(horizontal = EDGE), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    if (w.genres.isNotEmpty()) {
                        Panel(Modifier.weight(1f)) {
                            MonoText("Favorite genres", 13.sp, TEAL)
                            val max = w.genres.first().value.coerceAtLeast(1.0)
                            for ((g, s) in w.genres) Bar(g, fmtRuntime(s), (s / max).toFloat())
                        }
                    }
                    Panel(Modifier.weight(1f)) {
                        MonoText("Watching", 13.sp, TEAL)
                        InfoRows(
                            listOf(
                                "Movies" to time(w.movieSecs),
                                "TV shows" to time(w.epSecs),
                                "Started" to "${w.entries.size} movies & episodes",
                            ) + w.shows.map { (s, done, t) -> s.title to "$done of ${s.episodes.size} episodes · ${fmtRuntime(t)}" },
                            labelWidth = 170.dp,
                        )
                        Text("Counted from your watch history on this server.", color = MUTED, fontSize = 13.sp)
                    }
                }
            }
            if (signedIn) item(key = "devices") { DevicesSection(model) }
        }
    }
}

/** One big number with a label under it (people::stat). */
@Composable
private fun Stat(value: String, label: String, modifier: Modifier) {
    Column(
        modifier.clip(RoundedCornerShape(10.dp)).background(SURFACE).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(value, color = TEXT, fontSize = 26.sp, fontWeight = FontWeight.Bold, maxLines = 1)
        Text(label, color = MUTED, fontSize = 14.sp, lineHeight = 16.sp, minLines = 2, maxLines = 2)
    }
}

/** A labelled bar, for "Favorite genres" (people::bar). */
@Composable
private fun Bar(label: String, value: String, f: Float) {
    Column {
        Row {
            Text(label, color = TEXT, fontSize = 14.sp, modifier = Modifier.weight(1f))
            MonoText(value, 13.sp, MUTED)
        }
        Spacer(Modifier.height(4.dp))
        Box(Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(2.dp)).background(TEXT.copy(alpha = 0.08f))) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(f.coerceIn(0f, 1f)).background(GOLD))
        }
    }
}

/** Where this user is signed in, and signing any of them out (devices.rs). */
@Composable
private fun DevicesSection(model: AppModel) {
    Column(Modifier.padding(horizontal = EDGE), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        MonoText("Your devices", 14.sp)
        when (val d = model.devices) {
            Devices.Loading -> Text("Loading…", color = MUTED, fontSize = 14.sp)
            Devices.Unsupported -> Text("This server doesn't list the devices you're signed in on.", color = MUTED, fontSize = 14.sp)
            is Devices.Failed -> Text(d.message, color = ERROR, fontSize = 14.sp)
            is Devices.Loaded -> {
                if (d.list.isEmpty()) Text("No devices.", color = MUTED, fontSize = 14.sp)
                for (s in d.list) {
                    Row(
                        Modifier.width(760.dp).clip(RoundedCornerShape(6.dp)).background(SURFACE).padding(horizontal = 18.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(s.device ?: "Unknown device", color = TEXT, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (s.current) {
                                    Spacer(Modifier.width(10.dp))
                                    MonoText("This TV", 10.sp, TEAL)
                                }
                            }
                            val meta = listOfNotNull(
                                s.ip,
                                s.lastUsed?.let { "Last used ${ago(it)}" },
                                s.created?.let { "Signed in ${ago(it)}" },
                            )
                            if (meta.isNotEmpty()) MonoText(meta.joinToString("  ·  "), 10.sp, MUTED)
                        }
                        TvButton("Sign out", { model.signOutDevice(s) })
                    }
                }
            }
        }
    }
}
