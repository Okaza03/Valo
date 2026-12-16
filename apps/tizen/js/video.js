// Playing a video. On the TV that's Samsung's AVPlay, which uses the TV's own
// decoders and handles what its browser can't (MKV, HEVC, DTS, several audio
// tracks). Anywhere AVPlay isn't there (a desktop browser, or a TV that won't
// give it to the page) the browser's <video> plays instead.
//
// Both look the same to the player screen:
//   load(url, startSec), play(), pause(), seek(sec), position(), duration(),
//   paused(), destroy(); and the callbacks onTime(), onEnded(), onError(msg),
//   onBuffering(bool), onReady().

let webapisTried = null;

/**
 * Samsung's web APIs (`webapis.avplay`): the TV puts them at $WEBAPIS for an
 * installed app. Resolves to webapis, or null where there are none.
 */
export function loadWebapis() {
  if (webapisTried) return webapisTried;
  webapisTried = new Promise(resolve => {
    if (window.webapis && window.webapis.avplay) return resolve(window.webapis);
    if (!/Tizen/i.test(navigator.userAgent)) return resolve(null);
    const s = document.createElement("script");
    s.src = "$WEBAPIS/webapis/webapis.js";
    const done = () => resolve(window.webapis && window.webapis.avplay ? window.webapis : null);
    s.onload = done;
    s.onerror = () => resolve(null);
    setTimeout(done, 4000);
    document.head.appendChild(s);
  });
  return webapisTried;
}

/** A player for this device: AVPlay when the TV gives us it, else <video> in `box`. */
export async function makePlayer(box, handlers) {
  const w = await loadWebapis();
  return w ? new AvPlayer(w.avplay, handlers) : new HtmlPlayer(box, handlers);
}

class HtmlPlayer {
  constructor(box, on) {
    this.on = on;
    this.v = document.createElement("video");
    this.v.setAttribute("playsinline", "");
    this.v.preload = "auto";
    box.appendChild(this.v);
    const v = this.v;
    v.addEventListener("timeupdate", () => on.onTime());
    v.addEventListener("ended", () => on.onEnded());
    v.addEventListener("waiting", () => on.onBuffering(true));
    v.addEventListener("playing", () => on.onBuffering(false));
    v.addEventListener("canplay", () => on.onBuffering(false));
    v.addEventListener("loadedmetadata", () => on.onReady());
    v.addEventListener("error", () => {
      const e = v.error;
      const why = !e ? "unknown error" : e.code === 4 ? "this TV can't play its format" : e.code === 2 ? "a network error" : e.message || "error " + e.code;
      on.onError("Can't play this: " + why);
    });
  }

  load(url, start) {
    this.on.onBuffering(true);
    this.v.src = url;
    if (start > 0) {
      const at = () => {
        this.v.removeEventListener("loadedmetadata", at);
        try { this.v.currentTime = start; } catch (e) { /* not seekable */ }
      };
      this.v.addEventListener("loadedmetadata", at);
    }
    const p = this.v.play();
    if (p && p.catch) p.catch(() => {});
  }

  play() { const p = this.v.play(); if (p && p.catch) p.catch(() => {}); }
  pause() { this.v.pause(); }
  paused() { return this.v.paused; }
  seek(sec) { try { this.v.currentTime = Math.max(0, sec); } catch (e) { /* not seekable yet */ } }
  position() { return this.v.currentTime || 0; }
  duration() { const d = this.v.duration; return isFinite(d) ? d : 0; }

  destroy() {
    this.v.removeAttribute("src");
    try { this.v.load(); } catch (e) { /* gone already */ }
    this.v.remove();
  }
}

class AvPlayer {
  constructor(av, on) {
    this.av = av;
    this.on = on;
    this.isPaused = false;
    this.pos = 0;
    this.dur = 0;
    this.ready = false;
    this.pendingSeek = null;
    document.body.classList.add("playing");
  }

  load(url, start) {
    const av = this.av, on = this.on;
    try {
      av.open(url);
      av.setDisplayRect(0, 0, window.innerWidth, window.innerHeight);
      av.setDisplayMethod("PLAYER_DISPLAY_MODE_LETTER_BOX");
      // start quickly; the TV buffers as much as it needs after that
      try { av.setBufferingParam("PLAYER_BUFFER_FOR_PLAY", "PLAYER_BUFFER_SIZE_IN_SECOND", 4); } catch (e) { /* older TVs */ }
      av.setListener({
        onbufferingstart: () => on.onBuffering(true),
        onbufferingcomplete: () => on.onBuffering(false),
        oncurrentplaytime: ms => { this.pos = ms / 1000; on.onTime(); },
        onstreamcompleted: () => on.onEnded(),
        onerror: e => on.onError("Can't play this: " + e),
        onevent: () => {},
      });
      on.onBuffering(true);
      av.prepareAsync(() => {
        this.ready = true;
        this.dur = av.getDuration() / 1000;
        on.onReady();
        const go = () => { av.play(); this.isPaused = false; on.onBuffering(false); };
        if (start > 0) av.seekTo(Math.floor(start * 1000), go, go);
        else go();
      }, e => on.onError("Can't play this: " + e));
    } catch (e) {
      on.onError("Can't play this: " + (e.message || e.name || e));
    }
  }

  play() {
    try { this.av.play(); this.isPaused = false; } catch (e) { /* not ready */ }
  }

  pause() {
    try { this.av.pause(); this.isPaused = true; } catch (e) { /* not ready */ }
  }

  paused() { return this.isPaused; }

  /** A held arrow key asks many times a second: only the last one goes to the TV. */
  seek(sec) {
    if (!this.ready) return;
    const ms = Math.max(0, Math.floor(sec * 1000));
    this.pos = ms / 1000;
    if (this.seeking) {
      this.pendingSeek = ms;
      return;
    }
    this.seeking = true;
    const done = () => {
      this.seeking = false;
      if (this.pendingSeek != null) {
        const next = this.pendingSeek;
        this.pendingSeek = null;
        this.seek(next / 1000);
      }
    };
    try { this.av.seekTo(ms, done, done); } catch (e) { done(); }
  }

  position() {
    return this.pos;
  }

  duration() {
    if (!this.dur && this.ready) {
      try { this.dur = this.av.getDuration() / 1000; } catch (e) { /* not known yet */ }
    }
    return this.dur;
  }

  destroy() {
    try { this.av.stop(); } catch (e) { /* stopped */ }
    try { this.av.close(); } catch (e) { /* closed */ }
    document.body.classList.remove("playing");
  }
}
