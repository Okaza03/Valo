// "Who's watching?" on the TV: a tile per profile for the remote, the PIN of a
// locked one, and adding and changing profiles (Manage profiles).
package io.github.okaza03.valo.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Border
import androidx.tv.material3.Card
import androidx.tv.material3.CardDefaults
import androidx.tv.material3.Text
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Profile

private val TILE = 150.dp

@Composable
fun ProfilesScreen(model: AppModel, error: String?) {
    var manage by remember { mutableStateOf(false) }
    var draft by remember { mutableStateOf<ProfileDraft?>(null) }
    var pinFor by remember { mutableStateOf<Profile?>(null) }
    var pinError by remember { mutableStateOf<String?>(null) }
    val d = draft
    val locked = pinFor
    // Back leaves the PIN, the form or Manage profiles before the app
    BackHandler(enabled = locked != null || d != null || manage) {
        when {
            locked != null -> pinFor = null
            d != null -> draft = null
            else -> manage = false
        }
    }
    when {
        locked != null -> PinPanel(model, locked, pinError) { pinFor = null }
        d != null -> EditPanel(model, d, { draft = it }) { draft = null }
        else -> Grid(model, error, manage, { manage = it }, { draft = it }) { p, msg ->
            pinError = msg
            pinFor = p
        }
    }
}

@Composable
private fun Grid(
    model: AppModel,
    error: String?,
    manage: Boolean,
    setManage: (Boolean) -> Unit,
    edit: (ProfileDraft) -> Unit,
    askPin: (Profile, String?) -> Unit,
) {
    val list = model.profiles
    val first = remember { FocusRequester() }
    LaunchedEffect(list, manage) { runCatching { first.requestFocus() } }
    Box(Modifier.fillMaxSize().background(BG), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(if (manage) "Manage profiles" else "Who's watching?", fontSize = 40.sp, fontWeight = FontWeight.Black, color = TEXT)
            Spacer(Modifier.height(8.dp))
            MonoText(model.prefs.user.orEmpty(), 12.sp, MUTED)
            Spacer(Modifier.height(40.dp))
            if (list == null) {
                Text(if (model.busy) "Loading profiles…" else "", color = MUTED, fontSize = 16.sp)
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
                    list.profiles.forEachIndexed { i, p ->
                        val tags = listOf(profileTags(p), if (manage) "Edit" else "").filter { it.isNotEmpty() }.joinToString("  ·  ")
                        Tile(p.name, profileColor(i), tags, if (i == 0) Modifier.focusRequester(first) else Modifier) {
                            when {
                                manage -> edit(ProfileDraft.of(p))
                                p.locked && p.id != list.current -> askPin(p, null)
                                else -> model.pickProfile(p) { msg -> askPin(p, msg) }
                            }
                        }
                    }
                    if (manage && list.profiles.size < list.max) {
                        Tile("Add profile", null, "", Modifier) { edit(ProfileDraft.new()) }
                    }
                }
                if (manage) {
                    Spacer(Modifier.height(28.dp))
                    Text(
                        "Up to ${list.max} profiles, each with its own progress and My list. A kids profile only sees " +
                            "titles rated for its age; a PIN keeps others out of a profile.",
                        color = MUTED, fontSize = 14.sp, textAlign = TextAlign.Center, modifier = Modifier.width(560.dp),
                    )
                }
            }
            Spacer(Modifier.height(36.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                if (list?.canManage == true) {
                    TvButton(if (manage) "Done" else "Manage profiles", { setManage(!manage) }, primary = manage)
                }
                if (list == null && error != null) TvButton("Try again", { model.chooseProfile() }, Modifier.focusRequester(first))
                TvButton("Sign out", model::signOut)
            }
            if (error != null) {
                Spacer(Modifier.height(16.dp))
                Text(error, color = ERROR, fontSize = 15.sp)
            }
        }
    }
}

/** A profile (or Add profile, `color` null): its initial on a colored square, the name and tags under it. */
@Composable
private fun Tile(name: String, color: Color?, tags: String, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(12.dp)
    Column(Modifier.width(TILE), horizontalAlignment = Alignment.CenterHorizontally) {
        Card(
            onClick = onClick,
            shape = CardDefaults.shape(shape),
            scale = CardDefaults.scale(focusedScale = grown(1.1f)),
            border = CardDefaults.border(focusedBorder = Border(BorderStroke(3.dp, TEXT), shape = shape)),
            colors = CardDefaults.colors(containerColor = color ?: Color.Transparent),
            modifier = modifier.size(TILE),
        ) {
            Box(
                Modifier.fillMaxSize().then(if (color == null) Modifier.border(2.dp, MUTED, shape) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (color == null) "+" else name.firstOrNull()?.uppercase() ?: "?",
                    color = if (color == null) MUTED else Color.White, fontSize = 60.sp, fontWeight = FontWeight.Black,
                )
            }
        }
        Spacer(Modifier.height(12.dp))
        Text(name, color = TEXT, fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (tags.isNotEmpty()) {
            Spacer(Modifier.height(4.dp))
            MonoText(tags, 11.sp, if (tags.startsWith("Kids")) OK else MUTED)
        }
    }
}

/** A centered column of fixed width, like the sign-in screen. */
@Composable
private fun Form(title: String, sub: String?, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(BG), contentAlignment = Alignment.Center) {
        Column(Modifier.width(560.dp).verticalScroll(rememberScrollState()).padding(vertical = 32.dp)) {
            Text(title, fontSize = 32.sp, fontWeight = FontWeight.Bold, color = TEXT)
            if (sub != null) {
                Spacer(Modifier.height(8.dp))
                Text(sub, fontSize = 16.sp, color = MUTED)
            }
            Spacer(Modifier.height(28.dp))
            content()
        }
    }
}

@Composable
private fun PinPanel(model: AppModel, p: Profile, error0: String?, back: () -> Unit) {
    var pin by remember { mutableStateOf("") }
    var error by remember { mutableStateOf(error0) }
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { first.requestFocus() } }
    val go = {
        if (pin.length == 4 && !model.busy) {
            model.pickProfile(p, pin) { msg ->
                error = msg
                pin = ""
            }
        }
    }
    Form("Profile lock", "Enter the PIN for ${p.name}.") {
        TvTextField(
            pin, { pin = pinDigits(it) }, "4-digit PIN", Modifier.focusRequester(first),
            password = true, keyboard = KeyboardType.NumberPassword, imeAction = ImeAction.Done, onDone = go,
        )
        Spacer(Modifier.height(24.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            TvButton(if (model.busy) "Opening…" else "Open profile", go, primary = true, enabled = pin.length == 4 && !model.busy)
            TvButton("Back", back)
        }
        error?.let {
            Spacer(Modifier.height(16.dp))
            Text(it, color = ERROR, fontSize = 15.sp)
        }
    }
}

@Composable
private fun EditPanel(model: AppModel, d: ProfileDraft, set: (ProfileDraft) -> Unit, close: () -> Unit) {
    var error by remember { mutableStateOf<String?>(null) }
    var confirm by remember { mutableStateOf(false) }
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { first.requestFocus() } }
    val done: (String?) -> Unit = { msg ->
        error = msg
        if (msg == null) close()
    }
    val save = { if (d.ok && !model.busy) d.save(model, done) }
    Form(if (d.id == null) "Add profile" else "Edit profile", null) {
        TvTextField(d.name, { set(d.copy(name = it.take(32))) }, "Name", Modifier.focusRequester(first))
        Spacer(Modifier.height(20.dp))
        TvButton(
            if (d.kid) "Kids profile: on" else "Kids profile: off",
            { set(d.copy(kid = !d.kid)) }, selected = d.kid,
        )
        if (d.kid) {
            Spacer(Modifier.height(14.dp))
            MonoText("Age limit: only titles rated for this age or younger", 12.sp, MUTED)
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (a in PROFILE_AGES) TvButton("$a", { set(d.copy(age = a)) }, selected = d.age == a)
            }
        }
        Spacer(Modifier.height(20.dp))
        TvTextField(
            d.pin, { set(d.copy(pin = pinDigits(it), removePin = false)) },
            if (d.locked) "New PIN (leave empty to keep it)" else "PIN (optional, 4 digits)",
            password = true, keyboard = KeyboardType.NumberPassword, imeAction = ImeAction.Done, onDone = save,
        )
        if (d.locked) {
            Spacer(Modifier.height(12.dp))
            TvButton(
                if (d.removePin) "The PIN will be removed" else "Remove the PIN",
                { set(d.copy(removePin = !d.removePin, pin = "")) }, selected = d.removePin,
            )
        }
        Spacer(Modifier.height(28.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            TvButton(if (model.busy) "Saving…" else "Save", save, primary = true, enabled = d.ok && !model.busy)
            TvButton("Cancel", close)
            if (d.id != null && !d.main) {
                TvButton(
                    if (confirm) "Really delete ${d.name}?" else "Delete profile",
                    {
                        if (!confirm) confirm = true
                        else if (!model.busy) model.deleteProfile(d.id, done)
                    },
                )
            }
        }
        if (confirm) {
            Spacer(Modifier.height(12.dp))
            Text("Their progress and My list go with it, and devices on this profile are signed out.", color = MUTED, fontSize = 14.sp)
        }
        error?.let {
            Spacer(Modifier.height(16.dp))
            Text(it, color = ERROR, fontSize = 15.sp)
        }
    }
}
