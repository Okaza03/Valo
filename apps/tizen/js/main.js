// Valo on a Samsung TV: starts the app, puts the current screen on the page
// and sends it the remote's keys.
import { Model } from "./model.js";
import { move, focused, focus, topLayer } from "./focus.js";
import { loadingScreen, setupScreen, loginScreen } from "./screens/connect.js";
import { profilesScreen } from "./screens/profiles.js";
import { homeScreen } from "./screens/home.js";
import { detailsScreen } from "./screens/details.js";
import { playerScreen } from "./screens/player.js";
import { gridScreen, searchScreen, streamingScreen } from "./screens/browse.js";
import { personScreen, profileScreen } from "./screens/people.js";
import { showPopups } from "./popups.js";
import { h, button } from "./dom.js";
import { modal } from "./ui.js";
import { loadWebapis } from "./video.js";
import { prefs } from "./store.js";

const KEY = { LEFT: 37, UP: 38, RIGHT: 39, DOWN: 40, ENTER: 13, BACK: 10009, ESC: 27, BACKSPACE: 8 };
/** Holding OK this long opens a card's menu. */
const HOLD_MS = 600;

const app = document.getElementById("app");
const model = new Model();
// for a look from the TV's web inspector
window.valo = model;
/** A screen per entry on the model's stack, kept while it's there so Back lands where you were. */
const screens = new Map();
let shown = null;

function create(s) {
  switch (s.name) {
    case "setup": return setupScreen(model, s);
    case "login": return loginScreen(model, s);
    case "profiles": return profilesScreen(model, s);
    case "home": return homeScreen(model);
    case "details": return detailsScreen(model, s);
    case "grid": return gridScreen(model, s);
    case "streaming": return streamingScreen(model);
    case "search": return searchScreen(model);
    case "person": return personScreen(model, s);
    case "profile": return profileScreen(model);
    case "player": return playerScreen(model, s);
    default: return loadingScreen(s);
  }
}

function render() {
  document.body.classList.toggle("potato", prefs.potato);
  const s = model.screen;
  // screens no longer on the stack go
  screens.forEach((page, entry) => {
    if (model.stack.indexOf(entry) < 0) {
      if (page.el.parentNode) page.el.remove();
      page.destroy();
      screens.delete(entry);
    }
  });
  let page = screens.get(s);
  // a library-wide screen can't draw before the library is in
  const fresh = !page;
  if (fresh) {
    page = create(s);
    screens.set(s, page);
  }
  if (shown !== page) {
    if (shown && screens.has(screenEntry(shown))) {
      shown.hidden();
      if (shown.el.parentNode) shown.el.remove();
    }
    // any menus over the old screen go with it
    Array.prototype.slice.call(app.children).forEach(c => c.remove());
    app.appendChild(page.el);
    shown = page;
    // back to a screen: drawn again (progress may have changed), focus where it was
    if (!fresh) page.draw();
    page.shown();
    if (s.name === "player") screens.forEach(p => { if (p !== page && p.release) p.release(); });
  } else {
    page.update();
  }
  // never over a menu, or another of them
  if (topLayer() === page.el) showPopups(model);
}

function screenEntry(page) {
  let found = null;
  screens.forEach((p, e) => { if (p === page) found = e; });
  return found;
}

model.listeners.push(render);

// ------------------------------------------------------------------ keys

let holdTimer = null;
let held = false;
let enterDown = false;
/** What OK went down on: focus can move on before it's let go. */
let pressed = null;
/** The line that fills while OK is held. */
const holdLine = h("div", { class: "holdline" }, h("div"));
/** The last move isn't on the screen yet. */
let drawing = false;

function back() {
  // a menu first
  const top = topLayer();
  if (top && top.close) {
    top.close();
    return;
  }
  if (shown && shown.back && shown.back()) return;
  if (model.back()) return;
  if (model.screen.name !== "home") return exit();
  const box = modal(420, () => [
    h("h1", null, "Leave Valo?"),
    h("div", { class: "btns" }, button("leave", "Leave", exit, { primary: true }), button("stay", "Stay", () => box.close())),
  ], "leave");
}

function exit() {
  try {
    tizen.application.getCurrentApplication().exit();
  } catch (e) {
    // not on a TV
  }
}

document.addEventListener("keydown", e => {
  const c = e.keyCode;
  if (c === KEY.BACK || c === KEY.ESC || (c === KEY.BACKSPACE && !isTyping())) {
    e.preventDefault();
    back();
    return;
  }
  if (isTyping()) return;
  if (shown) shown.touched = true;
  const top = topLayer();
  const onScreen = shown && top === shown.el;
  if (onScreen && shown.onKey && shown.onKey(e)) {
    e.preventDefault();
    return;
  }
  if (c === KEY.ENTER) {
    e.preventDefault();
    if (e.repeat || enterDown) return;
    enterDown = true;
    held = false;
    const f = pressed = focused();
    clearTimeout(holdTimer);
    if (f && f.hold) {
      if (!prefs.potato) (f.querySelector(".art") || f).appendChild(holdLine);
      holdTimer = setTimeout(() => {
        held = true;
        holdLine.remove();
        f.hold();
      }, HOLD_MS);
    }
    return;
  }
  const dir = c === KEY.LEFT ? "left" : c === KEY.RIGHT ? "right" : c === KEY.UP ? "up" : c === KEY.DOWN ? "down" : null;
  if (dir) {
    e.preventDefault();
    // a held key goes no faster than the TV can draw: presses piling up would
    // keep it busy long after the key is let go, and in the end hang the app
    if (e.repeat && drawing) return;
    drawing = true;
    requestAnimationFrame(() => setTimeout(() => { drawing = false; }, 0));
    move(dir);
  }
});

document.addEventListener("keyup", e => {
  if (e.keyCode !== KEY.ENTER || !enterDown) return;
  enterDown = false;
  clearTimeout(holdTimer);
  holdLine.remove();
  if (held) return;
  const f = focused();
  if (f && pressed && f.dataset.k === pressed.dataset.k) f.click();
});

function isTyping() {
  const a = document.activeElement;
  return a && a.tagName === "INPUT";
}

// clicks keep focus where the remote is (a mouse on a desktop browser)
document.addEventListener("mousedown", e => {
  const f = e.target.closest && e.target.closest(".f");
  if (f) focus(f);
});

// back from another app or the TV's home screen
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) model.resumed();
});

/** The remote's keys we use besides the arrows, OK and Back (TizenBrew registers the same from package.json). */
function registerKeys() {
  try {
    const want = ["MediaPlayPause", "MediaPlay", "MediaPause", "MediaStop", "MediaFastForward", "MediaRewind",
      "MediaTrackNext", "MediaTrackPrevious", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    want.forEach(k => { try { tizen.tvinputdevice.registerKey(k); } catch (e) { /* not on this remote */ } });
  } catch (e) {
    // not on a TV
  }
}

registerKeys();
// the TV's player loads in the background while the app connects
loadWebapis();
model.start();
// tells the installed app's start page (packaging/tizen/index.html) that this version runs
window.valoReady = true;
