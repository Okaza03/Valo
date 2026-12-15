// "Who's watching?" on the phone: a tile per profile, the PIN of a locked one,
// and adding and changing profiles (Manage profiles).
package io.github.okaza03.valo.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Profile

private val TILE = 104.dp

@Composable
fun ProfilesScreen(model: AppModel, error: String?) {
    var manage by remember { mutableStateOf(false) }
    var draft by remember { mutableStateOf<ProfileDraft?>(null) }
    var pinFor by remember { mutableStateOf<Profile?>(null) }
    var pinError by remember { mutableStateOf<String?>(null) }
    val d = draft
    val locked = pinFor
    BackHandler(enabled = locked != null || d != null || manage) {
        when {
            locked != null -> pinFor = null
            d != null -> draft = null
            else -> manage = false
        }
    }
    when {
        locked != null -> PinForm(model, locked, pinError) { pinFor = null }
        d != null -> EditForm(model, d, { draft = it }) { draft = null }
        else -> Grid(model, error, manage, { manage = it }, { draft = it }) { p, msg ->
            pinError = msg
            pinFor = p
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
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
    Box(
        Modifier.fillMaxSize().background(BG).verticalScroll(rememberScrollState()).padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(Modifier.widthIn(max = 520.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Spacer(Modifier.height(32.dp))
            Text(if (manage) "Manage profiles" else "Who's watching?", fontSize = 30.sp, fontWeight = FontWeight.Black, color = TEXT)
            Spacer(Modifier.height(6.dp))
            MonoText(model.prefs.user.orEmpty(), 11.sp, MUTED)
            Spacer(Modifier.height(32.dp))
            if (list == null) {
                Text(if (model.busy) "Loading profiles…" else "", color = MUTED)
            } else {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(24.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    list.profiles.forEachIndexed { i, p ->
                        val tags = listOf(profileTags(p), if (manage) "Edit" else "").filter { it.isNotEmpty() }.joinToString("  ·  ")
                        Tile(p.name, profileColor(i), tags, enabled = !model.busy) {
                            when {
                                manage -> edit(ProfileDraft.of(p))
                                p.locked && p.id != list.current -> askPin(p, null)
                                else -> model.pickProfile(p) { msg -> askPin(p, msg) }
                            }
                        }
                    }
                    if (manage && list.profiles.size < list.max) {
                        Tile("Add profile", null, "", enabled = !model.busy) { edit(ProfileDraft.new()) }
                    }
                }
                if (manage) {
                    Spacer(Modifier.height(24.dp))
                    Text(
                        "Up to ${list.max} profiles, each with its own progress and My list. A kids profile only sees " +
                            "titles rated for its age; a PIN keeps others out of a profile.",
                        color = MUTED, fontSize = 13.sp, textAlign = TextAlign.Center,
                    )
                }
            }
            Spacer(Modifier.height(32.dp))
            Column(Modifier.widthIn(max = 320.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                val wide = Modifier.fillMaxWidth()
                if (list?.canManage == true) {
                    Btn(if (manage) "Done" else "Manage profiles", { setManage(!manage) }, wide, primary = manage)
                }
                if (list == null && error != null) Btn("Try again", { model.chooseProfile() }, wide)
                Btn("Sign out", model::signOut, wide)
            }
            error?.let {
                Spacer(Modifier.height(14.dp))
                Text(it, color = ERROR, fontSize = 14.sp)
            }
        }
    }
}

/** A profile (or Add profile, `color` null): its initial on a colored square, the name and tags under it. */
@Composable
private fun Tile(name: String, color: Color?, tags: String, enabled: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(10.dp)
    Column(Modifier.width(TILE), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.size(TILE).clip(shape)
                .then(if (color != null) Modifier.background(color) else Modifier.border(2.dp, MUTED, shape))
                .clickable(enabled = enabled, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                if (color == null) "+" else name.firstOrNull()?.uppercase() ?: "?",
                color = if (color == null) MUTED else Color.White, fontSize = 44.sp, fontWeight = FontWeight.Black,
            )
        }
        Spacer(Modifier.height(8.dp))
        Text(name, color = TEXT, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (tags.isNotEmpty()) MonoText(tags, 10.sp, if (tags.startsWith("Kids")) OK else MUTED)
    }
}

@Composable
private fun Input(
    value: String,
    onChange: (String) -> Unit,
    label: String,
    pin: Boolean = false,
    action: ImeAction = ImeAction.Next,
    onDone: (() -> Unit)? = null,
) {
    OutlinedTextField(
        value, onChange, Modifier.fillMaxWidth(),
        label = { Text(label) },
        singleLine = true,
        visualTransformation = if (pin) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            keyboardType = if (pin) KeyboardType.NumberPassword else KeyboardType.Text, imeAction = action, autoCorrectEnabled = false,
        ),
        keyboardActions = if (onDone != null) KeyboardActions(onDone = { onDone() }) else KeyboardActions.Default,
    )
}

/** A centered column, like the sign-in screen. */
@Composable
private fun Form(title: String, sub: String?, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(BG).imePadding().verticalScroll(rememberScrollState()).padding(24.dp), contentAlignment = Alignment.Center) {
        Column(Modifier.widthIn(max = 480.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(title, fontSize = 28.sp, fontWeight = FontWeight.Bold, color = TEXT)
            if (sub != null) Text(sub, fontSize = 15.sp, color = MUTED)
            Spacer(Modifier.height(4.dp))
            content()
        }
    }
}

@Composable
private fun PinForm(model: AppModel, p: Profile, error0: String?, back: () -> Unit) {
    var pin by remember { mutableStateOf("") }
    var error by remember { mutableStateOf(error0) }
    val go = {
        if (pin.length == 4 && !model.busy) {
            model.pickProfile(p, pin) { msg ->
                error = msg
                pin = ""
            }
        }
    }
    Form("Profile lock", "Enter the PIN for ${p.name}.") {
        Input(pin, { pin = pinDigits(it) }, "4-digit PIN", pin = true, action = ImeAction.Done, onDone = go)
        Btn(if (model.busy) "Opening…" else "Open profile", go, Modifier.fillMaxWidth(), primary = true, enabled = pin.length == 4 && !model.busy)
        Btn("Back", back, Modifier.fillMaxWidth())
        error?.let { Text(it, color = ERROR, fontSize = 14.sp) }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun EditForm(model: AppModel, d: ProfileDraft, set: (ProfileDraft) -> Unit, close: () -> Unit) {
    var error by remember { mutableStateOf<String?>(null) }
    var confirm by remember { mutableStateOf(false) }
    val done: (String?) -> Unit = { msg ->
        error = msg
        if (msg == null) close()
    }
    val save = { if (d.ok && !model.busy) d.save(model, done) }
    val wide = Modifier.fillMaxWidth()
    Form(if (d.id == null) "Add profile" else "Edit profile", null) {
        Input(d.name, { set(d.copy(name = it.take(32))) }, "Name")
        Row(wide, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Kids profile", color = TEXT, fontWeight = FontWeight.Bold)
                Text("Only titles rated for their age", color = MUTED, fontSize = 13.sp)
            }
            Switch(d.kid, { set(d.copy(kid = it)) })
        }
        if (d.kid) {
            MonoText("Age limit", 11.sp, MUTED)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (a in PROFILE_AGES) FilterChip(d.age == a, { set(d.copy(age = a)) }, label = { Text("$a") })
            }
        }
        Input(
            d.pin, { set(d.copy(pin = pinDigits(it), removePin = false)) },
            if (d.locked) "New PIN (leave empty to keep it)" else "PIN (optional, 4 digits)",
            pin = true, action = ImeAction.Done, onDone = save,
        )
        if (d.locked) {
            Row(wide, verticalAlignment = Alignment.CenterVertically) {
                Text("Remove the PIN", color = TEXT, modifier = Modifier.weight(1f))
                Switch(d.removePin, { set(d.copy(removePin = it, pin = "")) })
            }
        }
        Btn(if (model.busy) "Saving…" else "Save", save, wide, primary = true, enabled = d.ok && !model.busy)
        Btn("Cancel", close, wide)
        if (d.id != null && !d.main) {
            if (confirm) {
                Text(
                    "Delete ${d.name}? Their progress and My list go with it, and devices on this profile are signed out.",
                    color = MUTED, fontSize = 14.sp,
                )
                Btn("Delete", { if (!model.busy) model.deleteProfile(d.id, done) }, wide, enabled = !model.busy)
            } else {
                Btn("Delete profile", { confirm = true }, wide)
            }
        }
        error?.let { Text(it, color = ERROR, fontSize = 14.sp, modifier = Modifier.padding(top = 4.dp)) }
    }
}
