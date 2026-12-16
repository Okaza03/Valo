// Full-screen playback (apps/androidtv ui/Player.kt and ui/VideoPlayer.kt).
// Remembers where you stopped and plays the next episode on its own.
// Left and right skip 10 seconds (held, further); OK pauses; the controls
// come up with any key and go away after a few seconds of playing.
// Subtitles and audio tracks come later.
import { h, button, clock, epCode } from "../dom.js";
import { Page } from "../ui.js";
import { focus, focused, move } from "../focus.js";
import { inProgress } from "../model.js";
import { makePlayer } from "../video.js";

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

  const videoBox = h("div");
  const spinner = h("div", { class: "spinner" });
  const done = h("div", { class: "done" });
  const knob = h("div", { class: "knob" });
  const posText = h("span", null, clock(start));
  const durText = h("span", null, "");
  const playBtn = button("toggle", "Pause", () => toggle());
  const seekBar = h("div", { k: "seek", class: "track", style: "height:6rem" }, done, knob);
  const controls = [playBtn];
  if (next) controls.push(button("next", "Next episode", () => playNext()));
  const msg = h("div", { class: "msg" });
  const what = episode ? [epCode(season, episode.number), episode.title].filter(Boolean).join("  ·  ") : null;

  const root = h("div", { class: "layer player" },
    videoBox,
    h("div", { class: "top" },
      h("div", { class: "t one" }, item.title),
      what ? h("div", { class: "e one" }, what) : null),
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
    focus(seekBar);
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
    onReady: () => draw(),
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
    if (c === 13 && (onBar || !hudUp())) {
      if (!hudUp()) focus(seekBar);
      toggle();
      return true;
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

  page.destroy = () => {
    closed = true;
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
