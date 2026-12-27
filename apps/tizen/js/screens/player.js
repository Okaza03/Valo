// Full-screen playback (apps/androidtv ui/Player.kt and ui/VideoPlayer.kt).
// Remembers where you stopped and plays the next episode on its own.
// Left and right skip 10 seconds (held, further); OK pauses; the controls
// come up with any key and go away after a few seconds of playing.
// Holding OK opens the subtitles and audio tracks: the server's subtitle
// files, the addons' and the video's own; the files' timing can be moved.
import { h, button, clock, epCode } from "../dom.js";
import { Page, modal } from "../ui.js";
import { focus, focused, move, topLayer } from "../focus.js";
import { inProgress } from "../model.js";
import { makePlayer } from "../video.js";
import { imdbId, langName } from "../discover.js";
import { delayText, loadSubs, plain, textAt } from "../subs.js";
import { prefs } from "../store.js";

/** Save the position this often while playing. */
const SAVE_EVERY_MS = 5000;
/** The controls stay up this long after the last key while playing. */
const HUD_MS = 4000;
const STEP = 10;

export function playerScreen(model, s) {
  const lib = model.library;
  const item = lib.find(s.itemId);
  const found = s.episodeId ? lib.findEpisode(s.episodeId) : null;
  const episode = found ? found[2] : null;
  const season = found ? found[1] : null;
  const key = episode ? episode.id : item.id;
  const url = episode ? episode.stream : item.stream;
  const next = episode ? model.episodeAfter(item, episode.id) : null;
  const resume = s.fromStart ? null : model.entry(key);
  const start = resume && inProgress(resume) ? resume.pos : 0;

  let player = null;
  let closed = false;
  let error = null;
  let hudTimer = null;
  let saveTimer = null;
  // where a run of skips is heading, before it's sent to the player
  let target = null;
  let seekTimer = null;

  // subtitles: what's picked (null, {file} or {track}), a file's cues, and the
  // panel they're picked in while it's open
  const files = (episode || item).subtitles;
  const lang = prefs.subtitleLanguage;
  let fromAddons = [];
  let tracks = { audio: [], text: [] };
  let picked = null, cues = null, delay = 0, subError = null, subTimer = null, textTimer = null, panel = null;
  // the video's tracks are known; something was picked, or turned off, by hand
  let ready = false, chosen = false;

  const videoBox = h("div");
  const spinner = h("div", { class: "spinner" });
  const done = h("div", { class: "done" });
  const knob = h("div", { class: "knob" });
  const posText = h("span", null, clock(start));
  const durText = h("span", null, "");
  const playBtn = button("toggle", "Pause", () => toggle());
  const seekBar = h("div", { k: "seek", class: "track", style: "height:6rem", onclick: () => toggle() }, done, knob);
  const controls = [playBtn];
  if (next) controls.push(button("next", "Next episode", () => playNext()));
  controls.push(button("subs", "Subtitles and sound", () => openPanel()));
  seekBar.hold = () => openPanel();
  const words = h("div", { class: "words" });
  const msg = h("div", { class: "msg" });
  const what = episode ? [epCode(season, episode.number), episode.title].filter(Boolean).join("  ·  ") : null;

  const root = h("div", { class: "layer player" },
    videoBox,
    h("div", { class: "top" },
      h("div", { class: "t one" }, item.title),
      what ? h("div", { class: "e one" }, what) : null,
      h("div", { class: "mono hold" }, "Hold OK for subtitles and sound")),
    words,
    h("div", { class: "bottom" },
      h("div", { class: "seek" }, posText, seekBar, durText),
      h("div", { class: "controls" }, controls)),
    spinner, msg);

  function showHud() {
    root.classList.remove("hidden-hud");
    clearTimeout(hudTimer);
    const playing = player && !player.paused();
    if (playing && !error) hudTimer = setTimeout(hideHud, HUD_MS);
  }

  function hideHud() {
    if (player && player.paused()) return;
    root.classList.add("hidden-hud");
    if (topLayer() === page.el) focus(seekBar);
  }

  const hudUp = () => !root.classList.contains("hidden-hud");

  function draw() {
    if (!player) return;
    const dur = player.duration();
    const pos = target != null ? target : player.position();
    const f = dur > 0 ? Math.max(0, Math.min(1, pos / dur)) : 0;
    done.style.width = f * 100 + "%";
    knob.style.left = f * 100 + "%";
    posText.textContent = clock(pos);
    durText.textContent = dur > 0 ? clock(dur) : "";
    playBtn.textContent = player.paused() ? "Play" : "Pause";
  }

  function save() {
    if (!player) return;
    const dur = player.duration();
    if (dur > 0) model.save(key, player.position(), dur);
  }

  function toggle() {
    if (!player || error) return;
    if (player.paused()) player.play();
    else player.pause();
    draw();
    showHud();
  }

  /** Skip `by` seconds; a run of presses adds up and goes to the player once they stop. */
  function skip(by) {
    if (!player || error) return;
    const dur = player.duration();
    const from = target != null ? target : player.position();
    target = Math.max(0, dur > 0 ? Math.min(dur - 1, from + by) : from + by);
    draw();
    showHud();
    clearTimeout(seekTimer);
    seekTimer = setTimeout(() => {
      const t = target;
      target = null;
      player.seek(t);
      draw();
    }, 450);
  }

  // ---------------------------------------------------- subtitles and sound

  const show = t => { if (words.textContent !== t) words.textContent = t; };

  /** `p`: null for off, {file} or {track}; by hand, its language comes on by itself from then on. */
  function pick(p, byHand) {
    const hadTrack = picked && picked.track;
    picked = p;
    cues = subError = null;
    delay = 0;
    clearInterval(subTimer);
    clearTimeout(textTimer);
    show("");
    try {
      if (p && p.track) player.pickText(p.track.index);
      else if (hadTrack) player.pickText(null);
    } catch (e) {
      subError = "This TV can't show these subtitles";
    }
    if (byHand) {
      chosen = true;
      const l = !p ? null : p.file ? p.file.language : p.track.language;
      prefs.subtitleLanguage = l === "und" ? null : l;
    }
    if (p && p.file) {
      loadSubs(model.client.media(p.file.url)).then(c => {
        if (picked !== p || closed) return;
        cues = c;
        subTimer = setInterval(() => show(textAt(cues, (target != null ? target : player.now()) - delay / 1000)), 100);
      }).catch(e => { if (picked === p) subError = e.message || "Can't load the subtitles"; }).then(redraw);
    }
    redraw();
  }

  function redraw() {
    if (panel && document.body.contains(panel)) panel.draw();
  }

  /** The language picked last comes on by itself: a file on the server, else the video's own track, else the addons'. */
  function autoPick() {
    if (picked || chosen || !lang || !ready) return;
    const file = files.find(f => !f.forced && f.language === lang), track = tracks.text.find(t => t.language === lang);
    const more = fromAddons.find(f => f.language === lang);
    if (file) pick({ file });
    else if (track) pick({ track });
    else if (more) pick({ file: more });
  }

  function addonSubs() {
    const imdb = imdbId(item.imdbId);
    if (!imdb) return;
    const id = episode ? imdb + ":" + season.number + ":" + episode.number : imdb;
    model.discover.subtitles(episode ? "series" : "movie", id, lang).then(l => {
      if (closed) return;
      fromAddons = l;
      autoPick();
      redraw();
    }).catch(() => {});
  }

  function openPanel() {
    if (!player || error || (panel && document.body.contains(panel))) return;
    tracks = player.tracks();
    const label = f => f.label || langName(f.language) + (f.forced ? " (forced)" : "");
    const line = (k, text, on, onclick) => button(k, (on ? "✓  " : "") + text, onclick, { selected: on });
    const head = t => h("div", { class: "mono muted head" }, t);
    const ofFile = (k, l) => l.map((f, i) => line(k + i, label(f), picked && picked.file === f, () => pick({ file: f }, true)));
    const move = ms => { delay += ms; redraw(); };
    const body = () => [
      h("h1", null, "Subtitles"),
      line("off", "Off", !picked, () => pick(null, true)),
      files.length ? head("On the server") : null, ofFile("file", files),
      tracks.text.length ? head("In the video") : null,
      tracks.text.map((t, i) => line("track" + i, t.label, picked && picked.track && picked.track.index === t.index, () => pick({ track: t }, true))),
      fromAddons.length ? head("From the addons") : null, ofFile("addon", fromAddons),
      picked && picked.file && !cues && !subError ? h("div", { class: "muted" }, "Loading the subtitles…") : null,
      subError ? h("div", { class: "error" }, subError) : null,
      picked && picked.track ? h("div", { class: "muted" }, "The timing of subtitles in the video can't be moved.") : null,
      picked && picked.file ? [head("Timing: " + delayText(delay)),
        h("div", { class: "btns" }, [-500, -100, 100, 500].map(ms => button("by" + ms, (ms < 0 ? "−" : "+") + Math.abs(ms) / 1000 + " s", () => move(ms))),
          button("by0", "Reset", () => move(-delay))),
        h("div", { class: "muted" }, "Minus shows them earlier, plus later.")] : null,
      tracks.audio.length > 1 ? [h("h1", { style: "margin-top:24rem" }, "Sound"), tracks.audio.map((t, i) => line("audio" + i, t.label, t.on, () => {
        try {
          player.pickAudio(t.index);
          tracks.audio.forEach(x => { x.on = x === t; });
        } catch (e) {
          subError = "This TV can't switch to that track";
        }
        redraw();
      }))] : null,
      h("div", { class: "btns" }, button("done", "Done", () => panel.close(), { primary: true })),
    ];
    const at = !picked ? "off" : picked.track ? "track" + tracks.text.findIndex(t => t.index === picked.track.index)
      : files.indexOf(picked.file) >= 0 ? "file" + files.indexOf(picked.file) : "addon" + fromAddons.indexOf(picked.file);
    panel = modal(560, body, at, () => showHud(), 0.2);
    panel.classList.add("subs");
  }

  function playNext() {
    save();
    if (next) model.swap({ name: "player", itemId: item.id, episodeId: next.id });
  }

  function fail(m) {
    error = m;
    spinner.style.display = "none";
    while (msg.firstChild) msg.removeChild(msg.firstChild);
    msg.appendChild(h("div", { class: "error" }, m));
    msg.appendChild(h("div", { class: "muted" }, "Press Back to return."));
    showHud();
  }

  const page = new Page(() => root, "seek");
  // the video can't be drawn again: a change elsewhere (sync) leaves it be
  page.update = () => {};

  makePlayer(videoBox, {
    onTime: () => { if (target == null) draw(); },
    onReady: () => {
      if (closed) return;
      ready = true;
      tracks = player.tracks();
      autoPick();
      draw();
    },
    onText: (t, sec) => {
      clearTimeout(textTimer);
      show(plain(t));
      if (sec > 0) textTimer = setTimeout(() => show(""), sec * 1000);
    },
    onBuffering: b => { if (!error) spinner.style.display = b ? "block" : "none"; },
    onEnded: () => {
      if (closed) return;
      save();
      if (next) model.swap({ name: "player", itemId: item.id, episodeId: next.id });
      else model.back();
    },
    onError: m => fail(m),
  }).then(p => {
    if (closed) return p.destroy();
    player = p;
    if (!url) return fail("This title has no video on the server.");
    player.load(model.client.media(url), start);
    addonSubs();
    saveTimer = setInterval(() => { if (!player.paused()) save(); }, SAVE_EVERY_MS);
    showHud();
  });

  page.onKey = e => {
    const c = e.keyCode;
    // the remote's media keys
    if (c === 415) { if (player && player.paused()) toggle(); return true; }
    if (c === 19) { if (player && !player.paused()) toggle(); return true; }
    if (c === 10252) { toggle(); return true; }
    if (c === 417) { skip(30); return true; }
    if (c === 412) { skip(-STEP); return true; }
    if (c === 10233) { if (next) playNext(); return true; }
    if (c === 413) { model.back(); return true; }
    const f = focused();
    const onBar = !f || f === seekBar;
    // with the controls down, or on the bar: left and right skip, OK pauses
    if ((c === 37 || c === 39) && (onBar || !hudUp())) {
      if (!hudUp()) focus(seekBar);
      skip(c === 37 ? -STEP : STEP);
      return true;
    }
    // the bar's click pauses, once OK is let go; held, it opens the subtitles
    if (c === 13 && (onBar || !hudUp())) {
      if (!hudUp()) focus(seekBar);
      return false;
    }
    if (!hudUp()) {
      showHud();
      focus(seekBar);
      return true;
    }
    showHud();
    if (c === 38 || c === 40) {
      move(c === 38 ? "up" : "down");
      return true;
    }
    return false;
  };

  // the TV's Home button, or another app: pause, and let the TV have its decoder
  const away = () => {
    if (!player || error) return;
    if (document.hidden) {
      save();
      player.suspend();
      model.pushNow();
    } else {
      player.restore();
      draw();
      showHud();
    }
  };
  document.addEventListener("visibilitychange", away);

  page.destroy = () => {
    closed = true;
    document.removeEventListener("visibilitychange", away);
    clearInterval(subTimer);
    clearTimeout(textTimer);
    clearTimeout(hudTimer);
    clearTimeout(seekTimer);
    clearInterval(saveTimer);
    if (player) {
      save();
      player.destroy();
    }
    model.playerClosed();
  };
  return page;
}
