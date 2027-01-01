// Playing on a TV: starts titles on the Chromecast's own player and follows
// them. Progress is saved like local playback, so moving between the phone and
// the TV carries on where you were, and the next episode plays by itself.
package io.github.okaza03.valo.cast

import android.app.Application
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.viewModelScope
import com.google.android.gms.cast.MediaError
import com.google.android.gms.cast.MediaInfo
import com.google.android.gms.cast.MediaLoadRequestData
import com.google.android.gms.cast.MediaMetadata
import com.google.android.gms.cast.MediaSeekOptions
import com.google.android.gms.cast.MediaStatus
import com.google.android.gms.cast.MediaTrack
import com.google.android.gms.cast.framework.CastContext
import com.google.android.gms.cast.framework.CastSession
import com.google.android.gms.cast.framework.SessionManagerListener
import com.google.android.gms.cast.framework.media.RemoteMediaClient
import com.google.android.gms.common.images.WebImage
import io.github.okaza03.valo.Addons
import io.github.okaza03.valo.AppModel
import io.github.okaza03.valo.Client
import io.github.okaza03.valo.Item
import io.github.okaza03.valo.Screen
import io.github.okaza03.valo.SubTrack
import io.github.okaza03.valo.Subtitle
import io.github.okaza03.valo.ui.ADDON_SUBS
import io.github.okaza03.valo.ui.subLabel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** Wait this long for the addons' subtitles before starting without them. */
private const val ADDON_WAIT_MS = 3_000L
/** Save the position this often, like the local player. */
private const val SAVE_EVERY_MS = 5_000L
/** The TV lost the connection, which says nothing about the file (MediaError.DetailedErrorCode). */
private const val MEDIA_NETWORK = 103
private const val SKIP_WAIT_MS = 500L
/** Subtitles wait this long to hear where a converted video really starts. */
private const val START_WAIT_S = 15L

/** What's on the TV. */
data class Casting(
    val itemId: String, val episodeId: String?, val title: String, val sub: String?, val art: String?,
    /** Who started it: it stays their progress when the phone moves to another profile. */
    val viewer: String,
) {
    val key get() = episodeId ?: itemId
}

/** A subtitle track the TV can show. */
data class CastTrack(val id: Long, val label: String)

/**
 * The Chromecast takes these files as they are. Others it may seem to accept
 * and then play without a picture, so they're rewrapped first (StereoStream).
 */
fun castsDirectly(url: String) = url.substringBefore('?').substringAfterLast('.').lowercase() in setOf("mp4", "m4v", "mov", "webm", "m3u8")

/**
 * The video has to become H.264 on this device: anything else it can't decode,
 * and it would play the sound with no picture and no error. Cast's plain
 * "Chromecast" model is the dongles without HEVC; TVs and newer ones have it.
 */
fun needsH264(codec: String?, model: String?): Boolean {
    val c = codec?.lowercase() ?: return false
    return when {
        isH264(c) -> false
        c.contains("265") || c.contains("hevc") -> model == "Chromecast"
        else -> true
    }
}

private fun isH264(codec: String) = codec.contains("264", true) || codec.contains("avc", true)

/** What the container is called to the Chromecast. It goes by the file's extension. */
fun castType(url: String): String = when (url.substringBefore('?').substringAfterLast('.').lowercase()) {
    "webm" -> "video/webm"
    "m3u8" -> "application/x-mpegurl"
    // Chromecasts play Matroska but won't take a load that says so
    else -> "video/mp4"
}

class Caster(private val app: Application, private val model: AppModel) {
    private val scope get() = model.viewModelScope
    // a paused TV stops reading for as long as it likes
    private val streamHttp = Client.http.newBuilder().readTimeout(0, TimeUnit.SECONDS).build()
    private val proxy = CastProxy(streamHttp)
    private var context: CastContext? = null
    private var session: CastSession? = null
    private var lastSave = 0L
    /** The title that has finished, so a repeated status doesn't move on twice. */
    private var ended: String? = null
    /** The TV stopped on an error, and its code when it gave one. */
    private var failed = false
    private var errorCode: Int? = null
    /** How the title on the TV was started, to start it again another way. */
    private class Start(
        val url: String, val auth: String?, var toH264: Boolean, val codec: String?, val meta: MediaMetadata,
        /** Grows when the addons answer. */
        var subs: List<Pair<Subtitle, Lazy<SubTrack>>>,
        var active: LongArray, val base: String, val durationMs: Long,
    ) {
        /** How many of `subs` the TV knows about; picking a later one starts the title again with all of them. */
        var told = 0
        /** Kept between seeks, so its index isn't fetched each time. */
        var file: ServerFile? = null
    }
    private var started: Start? = null
    /** The phone is converting the sound to stereo, from this far in. */
    private var stereo = false
    @Volatile private var offsetMs = 0L
    /** TVs that turned surround sound down: they get stereo straight away from now on. */
    private val stereoOnly = HashSet<String>()
    /** TVs that turned down video that isn't H.264. */
    private val onlyH264 = HashSet<String>()

    /** The file on the TV: "mkv / hevc / eac3". */
    private var fileInfo: String? = null
    private var fileChannels: Int? = null
    /** A title on its way to the TV. */
    private var loading: Job? = null
    /** A seek waiting to see if another comes. */
    private var skip: Job? = null
    /** Where this title started, for the next try. */
    private var startMs = 0L

    /** The Cast SDK runs here; it needs Google Play services. */
    var available by mutableStateOf(false)
        private set
    /** The TV we're connected to. */
    var device by mutableStateOf<String?>(null)
        private set
    var now by mutableStateOf<Casting?>(null)
        private set
    var playing by mutableStateOf(false)
        private set
    var buffering by mutableStateOf(false)
        private set
    var positionMs by mutableLongStateOf(0L)
        private set
    var durationMs by mutableLongStateOf(0L)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    var tracks by mutableStateOf<List<CastTrack>>(emptyList())
        private set
    var activeTrack by mutableStateOf<Long?>(null)
        private set

    private val client get() = session?.remoteMediaClient

    private val listener = object : SessionManagerListener<CastSession> {
        override fun onSessionStarted(s: CastSession, id: String) = attach(s)
        override fun onSessionResumed(s: CastSession, wasSuspended: Boolean) = attach(s)
        override fun onSessionEnding(s: CastSession) = save()
        override fun onSessionEnded(s: CastSession, e: Int) = detach()
        override fun onSessionStartFailed(s: CastSession, e: Int) {
            error = "Couldn't connect to the TV"
        }
        override fun onSessionResumeFailed(s: CastSession, e: Int) = detach()
        override fun onSessionStarting(s: CastSession) {}
        override fun onSessionResuming(s: CastSession, id: String) {}
        // the Wi-Fi dropped for a moment: it may come back by itself
        override fun onSessionSuspended(s: CastSession, reason: Int) {}
    }

    private val callback = object : RemoteMediaClient.Callback() {
        override fun onStatusUpdated() = status()
        override fun onMediaError(e: MediaError) {
            errorCode = e.detailedErrorCode
            if (failed) report()
        }
    }

    private val progress = RemoteMediaClient.ProgressListener { pos, dur ->
        // still about the title before, while the next one is prepared
        if (now != null && started == null) return@ProgressListener
        if (skip == null) positionMs = pos + offsetMs
        durationMs = started?.durationMs?.takeIf { stereo && it > 0 } ?: dur
        val at = System.currentTimeMillis()
        if (playing && at - lastSave >= SAVE_EVERY_MS) {
            lastSave = at
            save()
        }
    }

    init {
        CastService.caster = this
        // without Google Play services this fails, and the app just has no Cast button
        runCatching {
            CastContext.getSharedInstance(app, Executors.newSingleThreadExecutor())
                .addOnSuccessListener { c ->
                    context = c
                    available = true
                    c.sessionManager.addSessionManagerListener(listener, CastSession::class.java)
                    c.sessionManager.currentCastSession?.let(::attach)
                }
        }
    }

    fun close() {
        stop()
        context?.sessionManager?.removeSessionManagerListener(listener, CastSession::class.java)
        if (CastService.caster === this) CastService.caster = null
    }

    private fun attach(s: CastSession) {
        session = s
        device = s.castDevice?.friendlyName ?: "your TV"
        error = null
        s.remoteMediaClient?.let {
            it.registerCallback(callback)
            it.addProgressListener(progress, 1_000)
        }
    }

    private fun detach() {
        loading?.cancel()
        session?.remoteMediaClient?.let {
            it.unregisterCallback(callback)
            it.removeProgressListener(progress)
        }
        session = null
        device = null
        now = null
        playing = false
        buffering = false
        tracks = emptyList()
        activeTrack = null
        proxy.stop()
        CastService.end(app)
        model.playerClosed()
    }

    private fun status() {
        val c = client ?: return
        val st = c.mediaStatus
        val wasPlaying = playing
        playing = st?.playerState == MediaStatus.PLAYER_STATE_PLAYING
        buffering = st?.playerState == MediaStatus.PLAYER_STATE_BUFFERING || st?.playerState == MediaStatus.PLAYER_STATE_LOADING
        activeTrack = st?.activeTrackIds?.firstOrNull()
        if (playing) error = null
        if (wasPlaying != playing && now != null) CastService.show(app)
        if (st?.playerState != MediaStatus.PLAYER_STATE_IDLE) return
        when (st.idleReason) {
            MediaStatus.IDLE_REASON_FINISHED -> finished()
            MediaStatus.IDLE_REASON_ERROR -> {
                if (failed) return
                failed = true
                // it had the file and turned it down: often it's the sound, which we can change
                val refused = proxy.delivery.requests > 0 && errorCode != MEDIA_NETWORK
                val st = started
                val from = positionMs.coerceAtLeast(startMs)
                when {
                    !refused || st == null -> report()
                    !stereo -> {
                        if ((fileChannels ?: 0) > 2) session?.castDevice?.deviceId?.let(stereoOnly::add)
                        loadStereo(from)
                    }
                    // the sound wasn't it: the last thing left to change is the video
                    !st.toH264 && st.codec?.let(::isH264) == false -> {
                        session?.castDevice?.deviceId?.let(onlyH264::add)
                        st.toH264 = true
                        loadStereo(from)
                    }
                    else -> report()
                }
            }
        }
    }

    private fun report() {
        val made = started?.file?.h264
        val video = if (started?.toH264 == true) {
            "video converted" + (made?.let { f -> " to ${f.initializationData.firstOrNull()?.let(::avcCodec)} ${f.width}x${f.height}" } ?: "")
        } else {
            "video copied"
        }
        error = castFailure(errorCode, proxy.delivery, fileInfo, fileChannels, stereo) +
            " · ${session?.castDevice?.modelName ?: "unknown model"} · $video"
    }

    /** Remember where the TV is. */
    private fun save() {
        val n = now ?: return
        val dur = durationMs.takeIf { it > 0 } ?: return
        model.save(n.key, positionMs / 1000.0, dur / 1000.0, n.viewer)
    }

    private fun finished() {
        val n = now ?: return
        if (ended == n.key) return
        ended = n.key
        durationMs.takeIf { it > 0 }?.let { model.save(n.key, it / 1000.0, it / 1000.0, n.viewer) }
        val on = (model.screen as? Screen.Player)?.let { (it.episodeId ?: it.itemId) == n.key } == true
        val item = model.library?.find(n.itemId)
        val next = n.episodeId?.let { id -> item?.let { model.episodeAfter(it, id) } }
        if (item != null && next != null) {
            play(item, next.id, fromStart = true, n.viewer)
            if (on) model.swap(Screen.Player(item.id, next.id))
        } else {
            now = null
            // nothing more to send: let the Wi-Fi and the processor rest
            CastService.end(app)
            model.playerClosed()
            if (on) model.back()
        }
    }

    private fun tvAddress(s: CastSession) =
        runCatching { s.castDevice?.let { if (it.hasIPv4Address()) it.ipAddress else it.inetAddress } }.getOrNull()

    /** The subtitles as tracks, each made into WebVTT when the TV first asks for it. */
    private fun subtitleTracks(subs: List<Pair<Subtitle, Lazy<SubTrack>>>, base: String, fromMs: () -> Long): List<MediaTrack> = subs.mapIndexed { i, (sub, file) ->
        val path = proxy.add("text/vtt; charset=utf-8") { file.value.toVtt(fromMs()).toByteArray() }
        MediaTrack.Builder(i + 1L, MediaTrack.TYPE_TEXT)
            .setName(subLabel(sub))
            .setSubtype(MediaTrack.SUBTYPE_SUBTITLES)
            .setContentId(base + path)
            .setContentType("text/vtt")
            .apply { sub.language.takeIf { it != "und" }?.let(::setLanguage) }
            .build()
    }

    /** Start a title on the TV. `fromStart` ignores the resume point. */
    fun play(item: Item, episodeId: String?, fromStart: Boolean, viewer: String = model.viewer) {
        val s = session ?: return
        val c = model.client ?: return
        val episode = episodeId?.let { id -> item.episodes.find { it.id == id } }
        val url = episode?.stream ?: item.stream ?: return
        val key = episode?.id ?: item.id
        val season = episode?.let { e -> item.seasons.find { x -> x.episodes.any { it.id == e.id } } }
        val sub = episode?.let { e ->
            listOfNotNull(season?.code(e.number), e.title.takeIf { it.isNotEmpty() }).joinToString(" · ")
        }
        val art = item.poster ?: item.backdrop
        save()
        // one still being prepared would replace this one on the TV
        loading?.cancel()
        skip?.cancel()
        skip = null
        ended = null
        error = null
        failed = false
        errorCode = null
        val file = episode?.file ?: item.file
        fileInfo = file?.let { listOfNotNull(it.container, it.videoCodec, it.audioCodec).joinToString(" / ").ifEmpty { null } }
        fileChannels = file?.audioChannels
        positionMs = 0
        durationMs = 0
        tracks = emptyList()
        now = Casting(item.id, episode?.id, item.title, sub, art, viewer)
        val start = if (fromStart) 0.0 else model.entry(key)?.takeIf { it.inProgress }?.pos ?: 0.0
        startMs = (start * 1000).toLong()
        started = null
        stereo = false
        offsetMs = 0
        val lang = model.prefs.subtitleLanguage
        val files = episode?.subtitles ?: item.subtitles
        loading = scope.launch {
            val imdb = Addons.imdbId(item.imdbId)
            val asked = async(Dispatchers.IO) {
                if (imdb == null) return@async emptyList()
                val (kind, id) = if (episode != null && season != null) "series" to "$imdb:${season.number}:${episode.number}" else "movie" to imdb
                runCatching { Addons.subtitles(model.discover.addons, kind, id) }.getOrDefault(emptyList())
                    .sortedBy { if (it.language == lang) 0 else 1 }.take(ADDON_SUBS)
            }
            // worth waiting for only when the language they use could be among them; else they join later
            val wanted = lang != null && files.none { !it.forced && it.language == lang }
            val addons = (if (wanted) withTimeoutOrNull(ADDON_WAIT_MS) { asked.await() } else null)
            // which of the phone's addresses the TV can reach it at
            val tv = tvAddress(s)
            val mine = withContext(Dispatchers.IO) { localAddresses(app) }
            val ip = pickAddress(tv, mine)?.hostAddress
            if (ip == null) {
                error = "Couldn't find this phone's Wi-Fi address. Is it on the same Wi-Fi as the TV?\n\n${addressReport(tv, mine)}"
                now = null
                return@launch
            }
            withContext(Dispatchers.IO) { proxy.start() }
            proxy.clear()
            CastService.show(app)
            val base = "http://$ip:${proxy.port}"
            val subs = files + addons.orEmpty()
            fun loaded(list: List<Subtitle>) = list.map { it to lazy { SubTrack.load(c, it) } }
            val meta = MediaMetadata(if (episode != null) MediaMetadata.MEDIA_TYPE_TV_SHOW else MediaMetadata.MEDIA_TYPE_MOVIE).apply {
                putString(MediaMetadata.KEY_TITLE, item.title)
                sub?.let { putString(MediaMetadata.KEY_SUBTITLE, it) }
                art?.let { addImage(WebImage(Uri.parse(base + proxy.add(it, c.authFor(it))))) }
            }
            // the language picked last comes on by itself
            val on = subs.indexOfFirst { !it.forced && lang != null && it.language == lang }
            val active = if (on >= 0) longArrayOf(on + 1L) else longArrayOf()
            val known = ((episode?.duration ?: item.duration ?: 0.0) * 1000).toLong()
            val toH264 = needsH264(file?.videoCodec, s.castDevice?.modelName) || s.castDevice?.deviceId in onlyH264 && file?.videoCodec?.let(::isH264) == false
            started = Start(url, c.authFor(url), toH264, file?.videoCodec, meta, loaded(subs), active, base, known)
            showTracks()
            if (toH264 || !castsDirectly(url) || (fileChannels ?: 0) > 2 && s.castDevice?.deviceId in stereoOnly) loadStereo(startMs) else loadDirect(startMs)
            if (addons == null) {
                val late = asked.await()
                started?.let { it.subs += loaded(late) }
                showTracks()
            }
        }
    }

    private fun showTracks() {
        tracks = started?.subs.orEmpty().mapIndexed { i, (sub, _) -> CastTrack(i + 1L, subLabel(sub)) }
    }

    private fun send(st: Start, info: MediaInfo.Builder, ms: Long) {
        val rc = client ?: return
        st.told = st.subs.size
        // until this one is up, the TV reports where the one before was
        lastSave = System.currentTimeMillis()
        val req = MediaLoadRequestData.Builder().setMediaInfo(info.setStreamType(MediaInfo.STREAM_TYPE_BUFFERED).setMetadata(st.meta).build())
            .setAutoplay(true).setCurrentTime(ms)
            .apply { if (st.active.isNotEmpty()) setActiveTrackIds(st.active) }
            .build()
        rc.load(req).setResultCallback { r ->
            // an answer about a title that was replaced meanwhile says nothing about this one
            if (!r.status.isSuccess && !failed && started === st) error = "The TV couldn't start this title"
        }
    }

    /** Play the file as it is, from `ms` in. */
    private fun loadDirect(ms: Long) {
        val st = started ?: return
        failed = false
        errorCode = null
        send(
            st,
            MediaInfo.Builder(st.base + proxy.add(st.url, st.auth, castType(st.url))).setContentType(castType(st.url))
                .setMediaTracks(subtitleTracks(st.subs, st.base) { 0 }),
            ms,
        )
    }

    /** Play the title with the phone turning its sound to stereo, from `ms` in. */
    private fun loadStereo(ms: Long) {
        val st = started ?: return
        val file = st.file ?: ServerFile(streamHttp, st.url, st.auth).also { st.file = it }
        stereo = true
        failed = false
        errorCode = null
        proxy.restartDelivery()
        val fromUs = ms * 1000
        val start = CompletableFuture<Long>()
        val path = proxy.addLive("video/mp4") { out ->
            writeStereo(file, fromUs, out, st.toH264) { base ->
                offsetMs = base / 1000
                start.complete(base / 1000)
            }
        }
        // what it sees as the start: seeking is a new stream, not a jump in this one
        offsetMs = ms
        positionMs = ms
        send(
            st,
            // its clock starts at zero, so the subtitles' has to as well
            MediaInfo.Builder(st.base + path).setContentType("video/mp4")
                .setMediaTracks(subtitleTracks(st.subs, st.base) { runCatching { start.get(START_WAIT_S, TimeUnit.SECONDS) }.getOrDefault(ms) }),
            0,
        )
    }

    fun togglePause() {
        client?.togglePlayback()
    }

    fun seek(ms: Long) {
        positionMs = ms
        if (stereo) {
            // a stream can't jump, only start again: wait for the last of a few quick taps
            skip?.cancel()
            skip = scope.launch {
                delay(SKIP_WAIT_MS)
                skip = null
                loadStereo(ms)
            }
            return
        }
        client?.seek(MediaSeekOptions.Builder().setPosition(ms).build())
    }

    /** The subtitles to show; null: none. */
    fun pickTrack(id: Long?) {
        activeTrack = id
        val st = started
        st?.active = if (id == null) longArrayOf() else longArrayOf(id)
        // it came after the title started: the TV only takes new tracks with a fresh start
        if (st != null && id != null && id > st.told) return if (stereo) loadStereo(positionMs) else loadDirect(positionMs)
        client?.setActiveMediaTracks(if (id == null) longArrayOf() else longArrayOf(id))
    }

    /** End casting; the TV goes back to its home screen. */
    fun stop() {
        save()
        context?.sessionManager?.endCurrentSession(true)
    }
}
