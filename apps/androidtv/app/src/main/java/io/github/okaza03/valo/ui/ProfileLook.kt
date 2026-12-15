// What the TV's and the phone's "Who's watching?" screens share: tile colors,
// the age limits on offer and the add/edit form's state.
package io.github.okaza03.valo.ui

import androidx.compose.ui.graphics.Color
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Profile

/** The age limits offered for a kids profile, as on the desktop. */
val PROFILE_AGES = listOf(3, 7, 10, 12, 13, 15, 16, 18)
private const val DEFAULT_AGE = 7

/** A profile tile's color, by its place in the list (the desktop's). */
private val PROFILE_COLORS = listOf(
    Color(0xFF4A7CF7), Color(0xFFE58E26), Color(0xFF2EA06A), Color(0xFFD63C5A), Color(0xFF915CD6),
)

fun profileColor(i: Int) = PROFILE_COLORS[i % PROFILE_COLORS.size]

/** "Kids · 7  ·  PIN" under a tile; empty for a plain profile. */
fun profileTags(p: Profile): String = listOfNotNull(
    if (p.kid) p.maxAge?.let { "Kids · $it" } ?: "Kids" else null,
    if (p.locked) "PIN" else null,
).joinToString("  ·  ")

/** Only digits, at most four: what a PIN field keeps. */
fun pinDigits(s: String) = s.filter(Char::isDigit).take(4)

/** The add (`id` null) or edit form. */
data class ProfileDraft(
    val id: String?,
    val main: Boolean,
    val name: String,
    val kid: Boolean,
    val age: Int,
    /** A new PIN; empty keeps the one it has. */
    val pin: String,
    val locked: Boolean,
    val removePin: Boolean,
) {
    val ok get() = name.isNotBlank() && (pin.isEmpty() || pin.length == 4)

    fun save(model: AppModel, done: (String?) -> Unit) =
        model.saveProfile(id, name, if (kid) age else null, pin.ifEmpty { null }, removePin, done)

    companion object {
        fun new() = ProfileDraft(null, false, "", false, DEFAULT_AGE, "", false, false)
        fun of(p: Profile) = ProfileDraft(
            p.id, p.main, p.name, p.kid, p.maxAge?.takeIf { it in PROFILE_AGES } ?: DEFAULT_AGE, "", p.locked, false,
        )
    }
}
