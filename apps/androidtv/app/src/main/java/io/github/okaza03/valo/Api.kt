// Talking to the media server: the Valo API from docs/api/.
// Folder-listing servers aren't supported here; the desktop app crawls those.
package io.github.okaza03.valo

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromStream
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

val json = Json {
    ignoreUnknownKeys = true
    // lists sent as null, numbers where we expect nothing, …
    coerceInputValues = true
    explicitNulls = false
    isLenient = true
}

// ------------------------------------------------------------------ model

enum class Kind { Movie, Series }

@Serializable
data class CastMember(val name: String = "", val character: String? = null, val photo: String? = null)

@Serializable
data class FileInfo(
    val quality: String? = null,
    val container: String? = null,
    @SerialName("video_codec") val videoCodec: String? = null,
    @SerialName("audio_codec") val audioCodec: String? = null,
    @SerialName("audio_channels") val audioChannels: Int? = null,
    /** Bits per second. */
    val bitrate: Long? = null,
    /** Bytes. */
    val size: Long? = null,
    val name: String? = null,
    val path: String? = null,
)

/** A critic's quote. */
@Serializable
data class Review(val quote: String = "", val source: String? = null, val score: String? = null)

/** A subtitle file for a movie or episode; picked from the player's subtitle button. */
@Serializable
data class Subtitle(
    val id: String = "",
    /** "en", "nb", …; "und" when unknown. */
    val language: String = "und",
    val label: String? = null,
    /** "srt", "vtt", "ass" or "ssa"; taken from the URL when missing. */
    val format: String? = null,
    val forced: Boolean = false,
    val sdh: Boolean = false,
    val url: String = "",
)

/** Where an episode's intro, recap and credits are: start and end, in seconds. */
@Serializable
data class Markers(val intro: List<Double>? = null, val recap: List<Double>? = null, val credits: List<Double>? = null)

@Serializable
data class Episode(
    /** "episode:<server id>" once the library is loaded. */
    val id: String = "",
    val number: Int = 0,
    val title: String = "",
    val overview: String = "",
    val still: String? = null,
    /** Seconds. */
    val duration: Double? = null,
    val stream: String = "",
    val aired: String? = null,
    val score: Float? = null,
    val file: FileInfo? = null,
    val subtitles: List<Subtitle> = emptyList(),
    /** Being moved between disks (see [Item.unavailable]). */
    val unavailable: Boolean = false,
    val markers: Markers? = null,
)

@Serializable
data class Season(val number: Int = 0, val title: String? = null, val episodes: List<Episode> = emptyList()) {
    val label get() = title ?: when (number) {
        0 -> "Specials"
        FEATURETTES -> "Featurettes"
        else -> "Season $number"
    }

    /** An episode's code, "S1 E2" (or [format]), or "Featurette 2" for a featurette. */
    fun code(ep: Int, format: String = "S%d E%d") =
        if (number == FEATURETTES) "Featurette $ep" else format.format(number, ep)

    companion object {
        /** The season number of a show's Featurettes: after every real season. */
        const val FEATURETTES = 999
    }
}

@Serializable
data class Item(
    /** "movie:<server id>" or "series:<server id>" once the library is loaded. */
    val id: String = "",
    val title: String = "",
    val year: Int? = null,
    val overview: String = "",
    val poster: String? = null,
    val backdrop: String? = null,
    /** Landscape artwork for wide cards such as Continue watching. */
    val thumb: String? = null,
    val logo: String? = null,
    val genres: List<String> = emptyList(),
    val rating: String? = null,
    val duration: Double? = null,
    val added: Long? = null,
    val stream: String? = null,
    /** Movies only. */
    val subtitles: List<Subtitle> = emptyList(),
    val seasons: List<Season> = emptyList(),
    val director: String? = null,
    val creators: List<String> = emptyList(),
    val cast: List<CastMember> = emptyList(),
    /** "YYYY-MM-DD", or a database timestamp starting with it. */
    val released: String? = null,
    @SerialName("end_year") val endYear: Int? = null,
    val network: String? = null,
    /** Series: "Ended", "Returning Series", … */
    val status: String? = null,
    /** US dollars. */
    val budget: Long? = null,
    /** Box office, US dollars. */
    val revenue: Long? = null,
    val score: Float? = null,
    @SerialName("score_source") val scoreSource: String? = null,
    val file: FileInfo? = null,
    val reviews: List<Review> = emptyList(),
    /** `"Batman"` or `{"name": "Batman", …}`; see [collection]. */
    @SerialName("collection") val collectionRaw: JsonElement? = null,
    /** Its place in the collection, 0 first. */
    @SerialName("collection_index") val collectionIndex: Int? = null,
    /** "tt1375666": how addons and requests know the title. */
    @SerialName("imdb_id") val imdbId: String? = null,
    /** A number or a string. */
    @SerialName("tmdb_id") val tmdbId: JsonElement? = null,
    /**
     * An admin is moving its files between disks: it can't be played until
     * they're done, and its artwork carries a MOVING band. A series' episodes
     * all follow it.
     */
    val unavailable: Boolean = false,
    @kotlinx.serialization.Transient val kind: Kind = Kind.Movie,
    /** From an addon (see Addons.kt): the addon's name, its trailer, … */
    @kotlinx.serialization.Transient val addon: AddonInfo? = null,
) {
    val episodes get() = seasons.flatMap { it.episodes }

    /** How many seasons a series has, its Featurettes not counted. */
    val seasonCount get() = seasons.count { it.number != Season.FEATURETTES }

    /** The film series it belongs to, which keeps its titles together A to Z. */
    val collection: String?
        get() = when (val c = collectionRaw) {
            is JsonPrimitive -> c.contentOrNull?.takeIf { c.isString }
            is JsonObject -> (c["name"] as? JsonPrimitive)?.contentOrNull
            else -> null
        }?.trim()?.ifEmpty { null }

    /** The movie's director, else the series' first creator. */
    val maker get() = director ?: creators.firstOrNull()

    /** Everyone who directed or created it ("A, B" directors are split). */
    val makers get() = (director?.split(',').orEmpty() + creators).map { it.trim() }.filter { it.isNotEmpty() }

    /** An addon's title that isn't on the server (see [remoteId]). */
    val remote get() = id.startsWith("addon:")
}

/** What an addon's details add, for a title that isn't on the server. */
data class AddonInfo(
    val writers: List<String> = emptyList(),
    val country: String? = null,
    val awards: String? = null,
    /** The addon it came from: "Cinemeta". */
    val source: String = "",
)

/**
 * Where an item goes A to Z: under its collection's name, in the collection's
 * order (else oldest first), otherwise under its title (api::title_key).
 */
private val titleOrder: Comparator<Item> = compareBy<Item>(
    { (it.collection ?: it.title).lowercase() },
    { if (it.collection != null) it.collectionIndex ?: Int.MAX_VALUE else 0 },
    { if (it.collection != null) it.year ?: Int.MAX_VALUE else 0 },
    { if (it.collection != null) it.title.lowercase() else "" },
)

@Serializable
data class Library(val movies: List<Item> = emptyList(), val series: List<Item> = emptyList()) {
    val all get() = movies + series

    fun find(id: String) = movies.find { it.id == id } ?: series.find { it.id == id }

    /** The series an episode belongs to. */
    fun seriesOf(episodeId: String) = series.find { s -> s.episodes.any { it.id == episodeId } }

    /** An episode with its season and series. */
    fun findEpisode(episodeId: String): Triple<Item, Season, Episode>? {
        for (s in series) for (season in s.seasons) {
            season.episodes.find { it.id == episodeId }?.let { return Triple(s, season, it) }
        }
        return null
    }

    /** The artwork of everything being moved: posters, backdrops, thumbnails and stills. */
    fun movingArt(): Set<String> = buildSet {
        for (i in all) {
            if (i.unavailable) listOfNotNull(i.poster, i.backdrop, i.thumb).forEach(::add)
            i.episodes.filter { it.unavailable }.mapNotNullTo(this) { it.still }
        }
    }

    /** Genres ordered by how many titles have them. */
    fun genres(): List<String> = all.flatMap { it.genres }.groupingBy { it }.eachCount()
        .entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key })
        .map { it.key }

    /** Resolve relative URLs, tag ids by kind, drop what can't be played and ids seen before (lists need them unique, or Compose crashes). */
    fun finish(base: String): Library {
        fun fix(u: String?) = u?.let { join(base, it) }
        fun subs(l: List<Subtitle>) = l.filter { it.url.isNotEmpty() }.map { it.copy(url = join(base, it.url)) }
        fun item(it: Item, kind: Kind): Item {
            val stream = fix(it.stream)
            val raw = it.id.ifEmpty { stream ?: it.title }
            // servers often number movies, series and episodes separately
            val tag = if (kind == Kind.Movie) "movie" else "series"
            return it.copy(
                id = "$tag:$raw", kind = kind, stream = stream, subtitles = subs(it.subtitles),
                poster = fix(it.poster), backdrop = fix(it.backdrop), thumb = fix(it.thumb), logo = fix(it.logo),
                released = it.released?.take(10),
                cast = it.cast.map { c -> c.copy(photo = fix(c.photo)) },
                seasons = it.seasons.sortedBy { s -> s.number }.map { s ->
                    s.copy(episodes = s.episodes.sortedBy { e -> e.number }.map { e ->
                        val es = join(base, e.stream)
                        e.copy(
                            id = "episode:" + e.id.ifEmpty { es }, stream = es, still = fix(e.still),
                            aired = e.aired?.take(10),
                            subtitles = subs(e.subtitles),
                            unavailable = e.unavailable || it.unavailable,
                        )
                    })
                },
            )
        }
        return Library(
            movies = movies.map { item(it, Kind.Movie) }.filter { it.stream != null }.distinctBy { it.id }.sortedWith(titleOrder),
            series = series.map { item(it, Kind.Series) }
                .filter { s -> s.seasons.any { it.episodes.isNotEmpty() } }.distinctBy { it.id }.sortedWith(titleOrder),
        )
    }
}

/** One title's watch state as `/api/progress` sends and takes it. */
@Serializable
data class Watched(
    @SerialName("type") val kind: String = "",
    /** The library's id for it; a number or a string. */
    val id: JsonElement? = null,
    val position: Double = 0.0,
    val duration: Double = 0.0,
    val completed: Boolean = false,
    val updated: Long = 0,
) {
    /** The id the rest of the app uses ("movie:42"; see [Library.finish]). */
    fun key(): String? {
        val raw = (id as? JsonPrimitive)?.contentOrNull ?: return null
        return if (kind == "movie" || kind == "episode") "$kind:$raw" else null
    }
}

/** A My list change (`/api/mylist`) or a title taken off Continue watching (`/api/hidden`). */
@Serializable
data class Listed(
    /** "movie" or "series" */
    @SerialName("type") val kind: String = "",
    /** The library's id for it; a number or a string. */
    val id: JsonElement? = null,
    /** An addon's id for a title that isn't on the server ("tt1375666"). */
    @SerialName("addon_id") val addonId: String? = null,
    /** On My list (false: taken off). Not used for `/api/hidden`. */
    val on: Boolean = false,
    val updated: Long = 0,
) {
    /** The id the rest of the app uses: "movie:42", or "addon:movie:tt1375666". */
    fun key(): String? {
        if (kind != "movie" && kind != "series") return null
        if (!addonId.isNullOrEmpty()) return Addons.remoteId(kind, addonId)
        val raw = (id as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotEmpty() } ?: return null
        return "$kind:$raw"
    }
}

/** `GET /api/me`. */
@Serializable
data class Me(
    val admin: Boolean = false,
    @SerialName("must_change_password") val mustChangePassword: Boolean = false,
    /** The profile this sign-in is on, on servers with profiles. */
    val profile: Profile? = null,
)

/** One of the account's profiles ("Who's watching?"), with its own progress and My list. */
@Serializable
data class Profile(
    val id: String,
    val name: String,
    /** The account's own profile, which can't be deleted. */
    val main: Boolean = false,
    /** Has an age limit: only titles rated for [maxAge] or younger. */
    val kid: Boolean = false,
    @SerialName("max_age") val maxAge: Int? = null,
    /** Switching into it asks for its 4-digit PIN. */
    val locked: Boolean = false,
)

/** `GET /api/profiles`. */
@Serializable
data class Profiles(
    val profiles: List<Profile> = emptyList(),
    /** The profile this sign-in is on now. */
    val current: String? = null,
    val max: Int = 5,
    /** False on a kids profile: it can pick a profile but not change them. */
    @SerialName("can_manage") val canManage: Boolean = false,
)

/** The home page as the server's admin set it up (`GET /api/layout`). */
@Serializable
data class ServerLayout(
    /** Rows nobody sees: "recent", "genre:Drama", "catalog:<addon id>:movie:top", … */
    @SerialName("home_hidden") val homeHidden: List<String> = emptyList(),
    /** The rows top to bottom; empty for the usual order. */
    @SerialName("home_order") val homeOrder: List<String> = emptyList(),
) {
    fun shows(key: String) = key !in homeHidden

    /** `keys`, the rows in their usual order, in the admin's order. A row the admin never placed, like a new addon's, goes after the row it follows. */
    fun ordered(keys: List<String>): List<String> {
        val out = homeOrder.filter { it in keys }.distinct().toMutableList()
        for ((i, k) in keys.withIndex()) {
            if (k in out) continue
            val at = keys.subList(0, i).asReversed().firstNotNullOfOrNull { p -> out.indexOf(p).takeIf { it >= 0 } }
            out.add(if (at == null) 0 else at + 1, k)
        }
        return out
    }
}

/** A title someone asked the admin for (`/api/requests`). */
@Serializable
data class MediaRequest(
    val id: JsonElement? = null,
    val title: String = "",
    val year: Int? = null,
    @SerialName("imdb_id") val imdbId: String? = null,
    /** Their Discord (or Valo) name. */
    @SerialName("requested_by") val requestedBy: String? = null,
    /** Unix seconds. */
    val created: Long? = null,
    /** "pending", "approved", "available" or "denied" */
    val status: String = "pending",
    /** The admin's answer. */
    val note: String? = null,
)

/** A Stremio addon the admin added (`GET /api/addons`). Never streams. */
@Serializable
data class Addon(
    val id: JsonElement? = null,
    val url: String = "",
    val name: String = "",
    /** "movie", "series"; empty: whatever its manifest says. */
    val types: List<String> = emptyList(),
    /** What it offers; empty: subtitles (older servers). */
    val resources: List<AddonResource> = emptyList(),
    val catalogs: List<AddonCatalog> = emptyList(),
) {
    val key get() = (id as? JsonPrimitive)?.contentOrNull ?: id?.toString().orEmpty()

    /** It answers `resource` requests for this type and id. */
    fun serves(resource: String, kind: String, id: String): Boolean {
        if (resources.isEmpty()) return resource == "subtitles" && (types.isEmpty() || kind in types)
        return resources.any { r ->
            r.name == resource && (r.types.isEmpty() || kind in r.types) &&
                (r.idPrefixes == null || r.idPrefixes.any { id.startsWith(it) })
        }
    }
}

@Serializable
data class AddonResource(
    /** "catalog", "meta" or "subtitles". */
    val name: String = "",
    val types: List<String> = emptyList(),
    /** Ids it knows ("tt", "tmdb:"); null: any. */
    @SerialName("id_prefixes") val idPrefixes: List<String>? = null,
)

@Serializable
data class AddonCatalog(@SerialName("type") val kind: String = "", val id: String = "", val name: String = "")

/** The server has no such endpoint (404 and the like). */
class NoEndpoint(message: String) : IOException(message)

@Serializable
data class ServerInfo(val name: String? = null, val auth: Boolean = false)

@Serializable
data class Session(val token: String, val name: String? = null, val admin: Boolean = false)

/** A device signed in as the current user (`GET /api/sessions`). */
@Serializable
data class DeviceSession(
    /** Not the token: an id the server gives the session. */
    val id: JsonElement? = null,
    /** What the app said it is at sign-in: "Valo TV on SHIELD Android TV". */
    val device: String? = null,
    val ip: String? = null,
    /** Unix seconds. */
    val created: Long? = null,
    @SerialName("last_used") val lastUsed: Long? = null,
    /** The session this request came from: this device. */
    val current: Boolean = false,
) {
    val key get() = (id as? JsonPrimitive)?.contentOrNull ?: id?.toString().orEmpty()
}

// ----------------------------------------------------------------- client

/** The server rejected our token; the user has to sign in again. */
class Unauthorized : IOException("Your session expired. Please sign in again.")

class ServerError(message: String) : IOException(message)

/** Choosing a locked profile needs its PIN, or the PIN was wrong. */
class PinNeeded(message: String) : IOException(message)

/** "192.168.1.5:8080/" -> "http://192.168.1.5:8080" */
fun normalize(input: String): String {
    val s = input.trim().trimEnd('/')
    return if ("://" in s) s else "http://$s"
}

private fun origin(url: String): String {
    val start = url.indexOf("://").let { if (it < 0) 0 else it + 3 }
    val slash = url.indexOf('/', start)
    return if (slash < 0) url else url.substring(0, slash)
}

/** Resolve a possibly-relative URL against the server base. */
fun join(base: String, rel: String): String = when {
    "://" in rel -> rel
    rel.startsWith("/") -> origin(base) + rel
    else -> base.trimEnd('/') + "/" + rel
}

class Client(val base: String, val info: ServerInfo, @Volatile var token: String? = null) {
    val name get() = info.name ?: base.substringAfter("://")

    /** Requests to our server carry the token; images on a CDN don't. */
    fun authFor(url: String): String? = token?.takeIf { url.startsWith(base) }?.let { "Bearer $it" }

    private fun request(path: String) = Request.Builder().url("$base$path")
        .header("Accept", "application/json")
        .apply { token?.let { header("Authorization", "Bearer $it") } }

    private inline fun <T> call(req: Request, what: String, handle: (Response) -> T): T =
        try {
            http.newCall(req).execute().use(handle)
        } catch (e: IOException) {
            throw if (e is Unauthorized || e is ServerError || e is NoEndpoint || e is PinNeeded) e else ServerError("$what: ${e.message}")
        }

    private fun Response.fail(what: String): Nothing =
        if (code == 401 || code == 403) throw Unauthorized()
        else throw ServerError("$what: the server answered $code")

    fun login(username: String, password: String): Session {
        val body = buildJsonObject {
            put("username", username); put("password", password)
            put("device", "${BuildConfig.DEVICE_NAME} on ${android.os.Build.MODEL}")
        }
        val req = request("/api/login").post(body.toString().toRequestBody(JSON)).build()
        return call(req, "Sign-in failed") { r ->
            when (r.code) {
                200 -> runCatching { json.decodeFromString<Session>(r.body.string()) }
                    .getOrElse { throw ServerError("This server has no sign-in API (/api/login).") }
                400, 401, 403, 422 -> throw ServerError("Wrong username or password")
                404, 405, 501 -> throw ServerError("This server has no sign-in API (/api/login).")
                else -> r.fail("Sign-in failed")
            }
        }
    }

    /** Best effort; the session is forgotten here either way. */
    fun logout() {
        if (token == null) return
        runCatching { http.newCall(request("/api/logout").post(ByteArray(0).toRequestBody()).build()).execute().close() }
    }

    @OptIn(ExperimentalSerializationApi::class)
    fun library(): Library = call(request("/api/library").build(), "Can't load the library") { r ->
        if (r.code in listOf(404, 405, 501)) {
            throw ServerError("This server has a Valo API but no library (/api/library).")
        }
        if (!r.isSuccessful) r.fail("Can't load the library")
        // read as it arrives: a big library's text alone can be more than a TV has room for
        runCatching { json.decodeFromStream<Library>(r.body.byteStream()) }
            .getOrElse { throw ServerError("The server sent a library this app doesn't understand: ${it.message}") }
            .finish(base)
    }

    /** The signed-in user's watch progress; null when the server doesn't keep it. */
    fun progress(): List<Watched>? = call(request("/api/progress").build(), "Can't load watch progress") { r ->
        when {
            // 401 also covers servers without sign-in, which have no user to keep it for
            r.code in listOf(401, 404, 405, 501) -> null
            !r.isSuccessful -> r.fail("Can't load watch progress")
            else -> json.decodeFromString<List<Watched>>(r.body.string())
        }
    }

    /**
     * Save one entry. Returns what the server stored, or null when it doesn't
     * know the item; throws to try again later.
     */
    fun saveProgress(key: String, position: Double, duration: Double): Watched? {
        val kind = key.substringBefore(':')
        val raw = key.substringAfter(':')
        // ids that are whole numbers go out as numbers
        val id = raw.toULongOrNull()?.takeIf { it.toString() == raw }
        val body = buildJsonObject {
            put("type", kind)
            if (id != null) put("id", id.toLong()) else put("id", raw)
            put("position", position)
            put("duration", duration)
        }
        val req = request("/api/progress").post(body.toString().toRequestBody(JSON)).build()
        return call(req, "Can't save watch progress") { r ->
            when {
                r.code == 404 || r.code == 422 -> null
                !r.isSuccessful -> r.fail("Can't save watch progress")
                else -> runCatching { json.decodeFromString<Watched>(r.body.string()) }.getOrNull()
            }
        }
    }

    /** My list changes (`path` "mylist") or Continue watching removals ("hidden"); null when the server doesn't keep them. */
    fun lists(path: String): List<Listed>? = call(request("/api/$path").build(), "Can't load your lists") { r ->
        when {
            r.code in listOf(401, 404, 405, 501) -> null
            !r.isSuccessful -> r.fail("Can't load your lists")
            else -> json.decodeFromString<List<Listed>>(r.body.string())
        }
    }

    /**
     * Send one change for `key` ("movie:42", "addon:movie:tt1375666"): `on`
     * for My list, null to take it off Continue watching. Returns what the
     * server stored, or null when it turns it down; throws to try again later.
     */
    fun saveListed(key: String, on: Boolean?): Listed? {
        val path = if (on == null) "hidden" else "mylist"
        val remote = Addons.splitRemote(key)
        val kind = remote?.first ?: key.substringBefore(':')
        if (kind != "movie" && kind != "series") return null
        val body = buildJsonObject {
            put("type", kind)
            if (remote != null) {
                put("addon_id", remote.second)
            } else {
                val raw = key.substringAfter(':')
                val id = raw.toULongOrNull()?.takeIf { it.toString() == raw }
                if (id != null) put("id", id.toLong()) else put("id", raw)
            }
            if (on != null) put("on", on)
        }
        val req = request("/api/$path").post(body.toString().toRequestBody(JSON)).build()
        return call(req, "Can't save your lists") { r ->
            when {
                r.code in listOf(404, 405, 422, 501) -> null
                !r.isSuccessful -> r.fail("Can't save your lists")
                else -> runCatching { json.decodeFromString<Listed>(r.body.string()) }.getOrNull()
            }
        }
    }

    /** Where the signed-in user is signed in; null when the server doesn't list sessions. */
    fun sessions(): List<DeviceSession>? = call(request("/api/sessions").build(), "Can't load your devices") { r ->
        when {
            r.code in listOf(404, 405, 501) -> null
            !r.isSuccessful -> r.fail("Can't load your devices")
            else -> runCatching { json.decodeFromString<List<DeviceSession>>(r.body!!.string()) }.getOrNull()
        }
    }

    /** Sign one of the user's devices out (`DELETE /api/sessions/<id>`). */
    fun endSession(id: String) {
        val url = "$base/api/sessions/" + java.net.URLEncoder.encode(id, "UTF-8").replace("+", "%20")
        val req = Request.Builder().url(url).header("Accept", "application/json")
            .apply { token?.let { header("Authorization", "Bearer $it") } }.delete().build()
        call(req, "Can't sign that device out") { r -> if (!r.isSuccessful) r.fail("Can't sign that device out") }
    }

    /** Who the token belongs to; null when the server doesn't say. */
    fun me(): Me? = call(request("/api/me").build(), "Can't load your account") { r ->
        if (!r.isSuccessful) null else runCatching { json.decodeFromString<Me>(r.body.string()) }.getOrNull()
    }

    /** Change the signed-in user's own password; this session stays signed in. */
    fun changePassword(current: String, new: String) {
        val body = buildJsonObject { put("current_password", current); put("password", new) }
        val req = request("/api/password").post(body.toString().toRequestBody(JSON)).build()
        call(req, "Can't change the password") { r ->
            when {
                r.isSuccessful -> Unit
                r.code == 401 -> throw Unauthorized()
                r.code == 403 -> throw ServerError("Your current password isn't right")
                r.code in listOf(404, 405, 501) -> throw ServerError("This server can't change passwords from the app")
                else -> throw ServerError(
                    runCatching { json.parseToJsonElement(r.body.string()).let { (it as JsonObject)["error"] as JsonPrimitive }.content }
                        .getOrElse { "The server answered ${r.code}" },
                )
            }
        }
    }

    // ------------------------------------------------------------ profiles

    /** The server's message: "error" (Python), or "message" (Laravel's validation). */
    private fun errorOf(r: Response, fallback: String): String =
        runCatching {
            val o = json.parseToJsonElement(r.body.string()) as JsonObject
            ((o["error"] ?: o["message"]) as JsonPrimitive).content
        }.getOrNull()?.replaceFirstChar { it.uppercase() } ?: fallback

    private fun profilePath(id: String) =
        "/api/profiles/" + java.net.URLEncoder.encode(id, "UTF-8").replace("+", "%20")

    /** The account's profiles; null when the server has none (everyone watches as the account). */
    fun profiles(): Profiles? {
        if (token == null) return null
        return call(request("/api/profiles").build(), "Can't load the profiles") { r ->
            when {
                r.code in listOf(404, 405, 501) -> null
                r.code == 401 -> throw Unauthorized()
                !r.isSuccessful -> r.fail("Can't load the profiles")
                else -> runCatching { json.decodeFromString<Profiles>(r.body.string()) }.getOrNull()
            }
        }
    }

    /** Watch as profile [id] from now on. A locked one needs [pin]; without it, or with a wrong one, throws [PinNeeded]. */
    fun selectProfile(id: String, pin: String? = null): Me {
        val body = buildJsonObject { if (pin != null) put("pin", pin) }
        val req = request(profilePath(id) + "/select").post(body.toString().toRequestBody(JSON)).build()
        return call(req, "Can't open the profile") { r ->
            when {
                r.isSuccessful -> runCatching { json.decodeFromString<Me>(r.body.string()) }.getOrDefault(Me())
                r.code == 401 -> throw Unauthorized()
                r.code == 403 -> throw PinNeeded(errorOf(r, "Wrong PIN"))
                else -> throw ServerError(errorOf(r, "Can't open the profile: the server answered ${r.code}"))
            }
        }
    }

    /** Add a profile: [maxAge] makes it a kids profile, [pin] (4 digits) locks it. */
    fun addProfile(name: String, maxAge: Int?, pin: String?) {
        val body = buildJsonObject {
            put("name", name.trim())
            if (maxAge != null) put("max_age", maxAge)
            if (!pin.isNullOrEmpty()) put("pin", pin)
        }
        val req = request("/api/profiles").post(body.toString().toRequestBody(JSON)).build()
        call(req, "Can't add the profile") { r -> if (!r.isSuccessful) throw ServerError(errorOf(r, "Can't add the profile")) }
    }

    /** Change a profile's name and age limit; [pin] sets a new PIN, [removePin] takes it off. */
    fun updateProfile(id: String, name: String, maxAge: Int?, pin: String?, removePin: Boolean) {
        val body = buildJsonObject {
            put("name", name.trim())
            put("max_age", maxAge?.let { JsonPrimitive(it) } ?: kotlinx.serialization.json.JsonNull)
            when {
                !pin.isNullOrEmpty() -> put("pin", pin)
                removePin -> put("pin", kotlinx.serialization.json.JsonNull)
            }
        }
        val req = request(profilePath(id)).patch(body.toString().toRequestBody(JSON)).build()
        call(req, "Can't save the profile") { r -> if (!r.isSuccessful) throw ServerError(errorOf(r, "Can't save the profile")) }
    }

    /** Delete a profile with its progress and My list. */
    fun deleteProfile(id: String) {
        val req = request(profilePath(id)).delete().build()
        call(req, "Can't delete the profile") { r -> if (!r.isSuccessful) throw ServerError(errorOf(r, "Can't delete the profile")) }
    }

    /** The admin's home page; the usual one when the server has none. */
    fun layout(): ServerLayout = call(request("/api/layout").build(), "Can't load the home page layout") { r ->
        if (!r.isSuccessful) ServerLayout() else runCatching { json.decodeFromString<ServerLayout>(r.body.string()) }.getOrDefault(ServerLayout())
    }

    /** The admin's addons; none when the server has no addons. */
    fun addons(): List<Addon> = call(request("/api/addons").build(), "Can't load the addons") { r ->
        if (!r.isSuccessful) emptyList() else runCatching { json.decodeFromString<List<Addon>>(r.body.string()) }.getOrDefault(emptyList())
    }

    /** The user's own requests. Throws [NoEndpoint] when the server doesn't take requests. */
    fun myRequests(): List<MediaRequest> = call(request("/api/requests").build(), "Can't load your requests") { r ->
        when {
            r.code in listOf(404, 405, 501) -> throw NoEndpoint("This server doesn't take requests.")
            r.code == 401 -> throw Unauthorized()
            !r.isSuccessful -> r.fail("Can't load your requests")
            else -> runCatching { json.decodeFromString<List<MediaRequest>>(r.body.string()) }
                .getOrElse { throw NoEndpoint("This server doesn't take requests.") }
        }
    }

    /** Ask the admin for a title that isn't on the server. */
    fun requestTitle(item: Item): MediaRequest {
        val body = buildJsonObject {
            put("title", item.title)
            item.year?.let { put("year", it) }
            put("kind", if (item.kind == Kind.Movie) "movie" else "series")
            item.imdbId?.let { put("imdb_id", it) }
            item.poster?.let { put("poster", it) }
            put("source", "app")
        }
        val req = request("/api/requests").post(body.toString().toRequestBody(JSON)).build()
        return call(req, "Couldn't send the request") { r ->
            when {
                r.code in listOf(404, 405, 501) -> throw NoEndpoint("This server doesn't take requests.")
                !r.isSuccessful -> r.fail("Couldn't send the request")
                else -> runCatching { json.decodeFromString<MediaRequest>(r.body.string()) }.getOrDefault(MediaRequest(title = item.title))
            }
        }
    }

    companion object {
        private val JSON = "application/json".toMediaType()

        val http: OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(5, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .addInterceptor { chain ->
                chain.proceed(chain.request().newBuilder()
                    .header("User-Agent", "${BuildConfig.USER_AGENT}/${BuildConfig.VERSION_NAME}").build())
            }
            .build()

        /** Find the Valo API at `address`. */
        fun connect(address: String): Client {
            val base = normalize(address)
            if (base.length <= "http://".length) {
                throw ServerError("Enter the server's address, e.g. 192.168.1.20:8080")
            }
            val info = try {
                val req = Request.Builder().url("$base/api/info").header("Accept", "application/json").build()
                http.newCall(req).execute().use { r ->
                    if (!r.isSuccessful) null
                    else runCatching { json.decodeFromString<ServerInfo>(r.body.string()) }.getOrNull()
                }
            } catch (e: IllegalArgumentException) {
                throw ServerError("That isn't a valid address.")
            } catch (e: IOException) {
                throw ServerError("No answer from $base. Check the address and that the server is running.")
            } ?: throw ServerError(
                "$base answered, but it has no Valo API (/api/info). " +
                    "Folder-listing servers only work in the desktop app."
            )
            return Client(base, info)
        }
    }
}
