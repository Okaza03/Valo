// What the app remembers between runs: the server, the sign-in and where
// each title was left off.
package io.github.okaza03.valo

import android.content.Context
import kotlinx.serialization.Serializable
import java.io.File
import java.util.concurrent.Executors

class Prefs(context: Context) {
    private val p = context.getSharedPreferences("valo", Context.MODE_PRIVATE)

    var server: String?
        get() = p.getString("server", null)
        set(v) = p.edit().putString("server", v).apply()

    var token: String?
        get() = p.getString("token", null)
        set(v) = p.edit().putString("token", v).apply()

    var user: String?
        get() = p.getString("user", null)
        set(v) = p.edit().putString("user", v).apply()

    /** Subtitles in this language are turned on by themselves; null = off. */
    var subtitleLanguage: String?
        get() = p.getString("subtitle_language", null)
        set(v) = p.edit().putString("subtitle_language", v).apply()

    /** See [io.github.okaza03.valo.ui.potato]. */
    var potato: Boolean
        get() = p.getBoolean("potato", false)
        set(v) = p.edit().putBoolean("potato", v).apply()

    /** When the app last looked at why it had closed (the TV app's Crash.kt). */
    var crashSeen: Long
        get() = p.getLong("crash_seen", 0)
        set(v) = p.edit().putLong("crash_seen", v).apply()

    /** The last version whose "What's new" was shown. */
    var seenVersion: String?
        get() = p.getString("seen_version", null)
        set(v) = p.edit().putString("seen_version", v).apply()
}

@Serializable
data class Entry(val pos: Double, val dur: Double, val updated: Long) {
    val fraction get() = if (dur > 0) (pos / dur).coerceIn(0.0, 1.0).toFloat() else 0f

    /** Watched for more than a peek: a few seconds in doesn't count as having watched it at all. */
    val started get() = pos > 30

    /** Started, but not finished (90% watched counts as finished, which skips the end credits). */
    val inProgress get() = started && (dur <= 0 || pos < dur * 0.90)

    val watched get() = dur > 0 && !inProgress && started
}

/**
 * Resume points keyed by "<server>|<id>". An entry at position 0 is a cleared
 * one, kept so the clearing reaches the server (see Sync).
 */
class Progress(private val file: File) {
    @Serializable
    private data class Saved(val entries: Map<String, Entry> = emptyMap(), val unsent: Set<String> = emptySet())

    private val entries = HashMap<String, Entry>()
    private val unsent = HashSet<String>()
    /** Writes the file: storage on a TV can be slow enough to make the picture stutter. */
    private val disk = Executors.newSingleThreadExecutor()

    init {
        runCatching { json.decodeFromString<Saved>(file.readText()) }.onSuccess {
            entries.putAll(it.entries)
            unsent.addAll(it.unsent)
        }
    }

    @Synchronized
    fun get(key: String): Entry? = entries[key]?.takeIf { it.pos > 0 }

    @Synchronized
    fun set(key: String, pos: Double, dur: Double) {
        entries[key] = Entry(pos, dur, System.currentTimeMillis() / 1000)
        unsent += key
    }

    /** Entries for one server, newest first. */
    @Synchronized
    fun recent(prefix: String): List<Pair<String, Entry>> = entries
        .filter { (k, e) -> e.pos > 0 && k.startsWith(prefix) }
        .map { (k, e) -> k.removePrefix(prefix) to e }
        .sortedByDescending { it.second.updated }

    /** Take the server's entries where they're newer. Returns whether anything changed. */
    @Synchronized
    fun merge(prefix: String, remote: List<Pair<String, Entry>>): Boolean {
        var changed = false
        for ((id, e) in remote) {
            val key = prefix + id
            if ((entries[key]?.updated ?: Long.MIN_VALUE) >= e.updated) continue
            unsent -= key
            entries[key] = e
            changed = true
        }
        return changed
    }

    /** Changes for one server that still have to be sent. */
    @Synchronized
    fun unsent(prefix: String): List<Pair<String, Entry>> = unsent
        .filter { it.startsWith(prefix) }
        .mapNotNull { k -> entries[k]?.let { k.removePrefix(prefix) to it } }

    /**
     * The server has `id` as it was in `sent`. Unless it changed here in the
     * meantime, stop sending it and take the server's timestamp, so the next
     * pull doesn't mistake the server's copy for a newer one.
     */
    @Synchronized
    fun sent(prefix: String, id: String, sent: Entry, serverUpdated: Long?) {
        val key = prefix + id
        val local = entries[key] ?: return
        if (local.updated != sent.updated) return
        if (serverUpdated != null) entries[key] = local.copy(updated = serverUpdated)
        unsent -= key
    }

    /** Save it all, in the background and in order. */
    fun flush() = disk.execute {
        runCatching {
            val now = synchronized(this) { Saved(entries.toMap(), unsent.toSet()) }
            val tmp = File(file.path + ".tmp")
            tmp.writeText(json.encodeToString(Saved.serializer(), now))
            tmp.renameTo(file)
        }
    }
}

/**
 * My list, titles taken off Continue watching, and the titles each library
 * had when last seen (for New arrivals), keyed like [Progress] ("<server>|@<user>|<id>").
 * The desktop app keeps the same in watchlist.json, hidden.json and known.json.
 */
class Lists(private val file: File) {
    @Serializable
    private data class Saved(
        val watchlist: List<String> = emptyList(),
        val hidden: Map<String, Long> = emptyMap(),
        val known: Map<String, Set<String>> = emptyMap(),
        /** Each title's name ("Inception (2010)") by id, so one taken off the server can still be named. */
        val names: Map<String, Map<String, String>> = emptyMap(),
        /** When each My list key was last added or taken off; taken-off ones stay, so an older add can't undo them. */
        val changed: Map<String, Long> = emptyMap(),
        /** Changes the server hasn't been told about yet. */
        val unsentList: Set<String> = emptySet(),
        val unsentHidden: Set<String> = emptySet(),
    )

    /** Newest first. */
    private val watchlist = ArrayList<String>()
    /** When each was taken off Continue watching. */
    private val hidden = HashMap<String, Long>()
    private val known = HashMap<String, Set<String>>()
    private val names = HashMap<String, Map<String, String>>()
    private val changed = HashMap<String, Long>()
    private val unsentList = HashSet<String>()
    private val unsentHidden = HashSet<String>()

    init {
        runCatching { json.decodeFromString<Saved>(file.readText()) }.onSuccess {
            watchlist.addAll(it.watchlist)
            hidden.putAll(it.hidden)
            known.putAll(it.known)
            names.putAll(it.names)
            changed.putAll(it.changed)
            unsentList.addAll(it.unsentList)
            unsentHidden.addAll(it.unsentHidden)
        }
        // saved before My list synced: send them once
        watchlist.filter { it !in changed }.forEach { unsentList += it }
    }

    fun onList(key: String) = key in watchlist

    fun toggle(key: String) {
        setListed(key, key !in watchlist, System.currentTimeMillis() / 1000)
        unsentList += key
        save()
    }

    private fun setListed(key: String, on: Boolean, at: Long) {
        watchlist.remove(key)
        if (on) {
            // newest first; titles from before syncing count as oldest
            val i = watchlist.indexOfFirst { (changed[it] ?: 0) <= at }
            watchlist.add(if (i < 0) watchlist.size else i, key)
        }
        changed[key] = at
    }

    /** Take the server's adds and removals (id, on the list, when) that are newer than ours. Returns whether anything changed. */
    fun mergeList(prefix: String, remote: List<Triple<String, Boolean, Long>>): Boolean {
        var any = false
        for ((id, on, at) in remote) {
            val key = prefix + id
            if ((changed[key] ?: -1) >= at) continue
            unsentList -= key
            setListed(key, on, at)
            any = true
        }
        if (any) save()
        return any
    }

    /** My list changes for one server still to be sent: (id, on the list). */
    fun unsentList(prefix: String): List<Pair<String, Boolean>> =
        unsentList.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix) to (it in watchlist) }

    /** The server has `id` as `on`, since `at` (its clock) if it said. */
    fun sentList(prefix: String, id: String, on: Boolean, at: Long?) {
        val key = prefix + id
        // changed again while this was on its way: that goes next
        if ((key in watchlist) != on) return
        unsentList -= key
        changed[key] = at ?: changed[key] ?: (System.currentTimeMillis() / 1000)
        save()
    }

    /** Take the server's Continue watching removals (id, when) that are newer than ours. */
    fun mergeHidden(prefix: String, remote: List<Pair<String, Long>>): Boolean {
        var any = false
        for ((id, at) in remote) {
            val key = prefix + id
            if ((hidden[key] ?: -1) >= at) continue
            hidden[key] = at
            any = true
        }
        if (any) save()
        return any
    }

    fun unsentHidden(prefix: String): List<String> = unsentHidden.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix) }

    fun sentHidden(prefix: String, id: String, at: Long?) {
        val key = prefix + id
        unsentHidden -= key
        if (at != null) hidden[key] = at
        save()
    }

    /** Item ids on the list of the server and user whose keys start with `prefix`. */
    fun listed(prefix: String): List<String> = watchlist.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix) }

    fun hide(key: String) {
        hidden[key] = System.currentTimeMillis() / 1000
        unsentHidden += key
        save()
    }

    /** Whether `key`, last watched at `updated`, was taken off since; watching it again brings it back. */
    fun hides(key: String, updated: Long) = hidden[key]?.let { updated <= it } == true

    /** Null the first time a library is seen: nothing counts as new yet. */
    fun known(prefix: String): Set<String>? = known[prefix]

    fun setKnown(prefix: String, ids: Set<String>) {
        known[prefix] = ids
        names[prefix]?.let { n -> names[prefix] = n.filterKeys { it in ids } }
        save()
    }

    fun name(prefix: String, id: String): String? = names[prefix]?.get(id)

    /** Remember the titles' names; ones no longer listed are kept until [setKnown]. */
    fun nameAll(prefix: String, add: Map<String, String>) {
        val old = names[prefix].orEmpty()
        if (add.all { (id, n) -> old[id] == n }) return
        names[prefix] = old + add
        save()
    }

    private fun save() {
        runCatching {
            val tmp = File(file.path + ".tmp")
            tmp.writeText(json.encodeToString(Saved.serializer(), Saved(
                watchlist.toList(), hidden.toMap(), known.toMap(), names.toMap(),
                changed.toMap(), unsentList.toSet(), unsentHidden.toSet(),
            )))
            tmp.renameTo(file)
        }
    }
}
