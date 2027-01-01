// What the screens share: a page that redraws without losing your place,
// the top bar, menus, and text fields for the remote (apps/androidtv ui/Ui.kt).
import { h, button, card, scroller } from "./dom.js";
import { cardRow, cardHeight, emptyRows, fillRows } from "./rows.js";
import { inProgress, fraction, subOf } from "./model.js";
import { isRemote } from "./discover.js";
import { prefs } from "./store.js";
import { resume } from "./artwork.js";
import { focus, focusKey, focused, saveScroll, restoreScroll, move, topLayer } from "./focus.js";

/**
 * A screen drawn by `build()`. `update()` draws it again, keeping what's
 * focused (by its focus key) and how far everything was scrolled.
 * `first` is the focus key to start on. `same()`, when given, says whether
 * a drawing would come out as the one that's there: then it stays.
 */
export class Page {
  constructor(build, first, same) {
    this.build = build;
    this.first = first;
    this.same = same || null;
    this.el = h("div", { class: "layer screen" });
    this.lastKey = null;
    this.touched = false;
    // a change came in while the TV's keyboard was up: drawn once it's done
    this.late = false;
    this.el.addEventListener("focusout", e => {
      if (e.target.tagName === "INPUT") setTimeout(() => { if (this.late && this.el.parentNode && !typingIn(this.el)) this.update(); }, 0);
    });
    this.draw();
  }

  draw() {
    const saved = saveScroll(this.el);
    const f = focused();
    const key = f && this.el.contains(f) ? f.dataset.k : this.lastKey;
    if (this.same && this.same() && this.el.firstChild) return key;
    while (this.el.firstChild) this.el.removeChild(this.el.firstChild);
    const tree = this.build();
    if (tree) this.el.appendChild(tree);
    restoreScroll(this.el, saved);
    return key;
  }

  /** On screen: focus where it was, or the first focus key. */
  shown() {
    // until a key is pressed here, a redraw starts over at the first focus key
    this.touched = !!this.lastKey;
    if (topLayer() === this.el) focusKey(this.lastKey, this.firstKey());
    if (this.afterFocus) this.afterFocus();
    fillRows(this.el);
    resume(this.el);
  }

  update() {
    this.late = typingIn(this.el);
    if (this.late) return;
    const key = this.draw();
    if (topLayer() === this.el) focusKey(this.touched ? key : null, this.firstKey());
    if (this.afterFocus) this.afterFocus();
    fillRows(this.el);
  }

  /** Draw again with focus on `k`. */
  focusOn(k) {
    this.draw();
    this.touched = true;
    if (topLayer() === this.el) focusKey(k, this.firstKey());
    fillRows(this.el);
  }

  firstKey() {
    return typeof this.first === "function" ? this.first() : this.first;
  }

  /** Off screen (another on top): remember where focus was. */
  hidden() {
    const f = focused();
    if (f && this.el.contains(f)) this.lastKey = f.dataset.k;
  }

  /** A video plays over this screen: take its cards off until it's back. */
  release() {
    emptyRows(this.el);
  }

  destroy() {}
}

function typingIn(el) {
  const a = document.activeElement;
  return !!a && a.tagName === "INPUT" && el.contains(a);
}

/** Close a layer over the page; focus goes back to `back`, or what replaced it. */
function closeLayer(layer, back) {
  layer.remove();
  if (back && document.body.contains(back)) focus(back);
  else if (topLayer()) focusKey(back && back.dataset.k, null);
}

/**
 * A menu over the page: [{text, onclick, selected} | null for a line]. The
 * selected item, or the first, takes focus; Back (or picking one) closes it and focus goes back to `from`.
 * `anchor`: the element to show it under; centered without one.
 */
export function menu(items, from, anchor, header) {
  const app = document.getElementById("app");
  const back = from || focused();
  const close = () => closeLayer(layer, back);
  let n = 0, start = null;
  const box = h("div", { class: "menu" },
    header ? [h("div", { class: "head" }, header), h("div", { class: "divider" })] : null,
    scroller("vscroll", { "data-pad": "36" }, items.map(it => {
      if (it == null) return h("div", { class: "divider" });
      const el = h("div", { k: "menu" + n++, class: "item", onclick: () => { close(); it.onclick(); } }, (it.selected ? "✓  " : "") + it.text);
      if (it.selected) start = el;
      return el;
    })));
  const layer = h("div", { class: "layer menu-back" }, box);
  layer.close = close;
  app.appendChild(layer);
  // under the anchor, kept on screen
  const W = window.innerWidth, H = window.innerHeight;
  const b = box.getBoundingClientRect();
  let x = (W - b.width) / 2, y = (H - b.height) / 2;
  if (anchor) {
    const a = anchor.getBoundingClientRect();
    x = Math.min(Math.max(a.left, 16), W - b.width - 16);
    y = a.bottom + 8;
    if (y + b.height > H - 16) y = Math.max(16, a.top - b.height - 8);
  }
  box.style.left = x + "px";
  box.style.top = y + "px";
  focus(start || box.querySelector(".f"));
  return layer;
}

/**
 * A box over the page, `width` rem wide: `body()` draws what's in it, again
 * with the returned `draw(k)`, which puts focus on `k`. Up and down scroll it.
 * Back closes it: `onClose` hears.
 */
export function modal(width, body, first, onClose, dim) {
  const back = focused();
  const box = h("div", { class: "modal", style: "width:" + width + "rem" });
  const layer = h("div", { class: "layer center modal-back", style: "background:rgba(0,0,0," + (dim == null ? 0.7 : dim) + ")" }, box);
  layer.close = () => {
    closeLayer(layer, back);
    if (onClose) onClose();
  };
  layer.draw = k => {
    const f = focused(), key = k || (f && layer.contains(f) ? f.dataset.k : first), saved = saveScroll(box);
    while (box.firstChild) box.removeChild(box.firstChild);
    box.appendChild(scroller("vscroll", { "data-pad": "60", "data-sk": "modal" }, body()));
    restoreScroll(box, saved);
    if (document.body.contains(layer)) {
      focusKey(key, first);
      fillRows(layer);
    }
  };
  document.getElementById("app").appendChild(layer);
  layer.draw(first);
  return layer;
}

/** A row of options, the picked one white: [[value, label, count]]. */
export function segmented(k, value, options, onpick) {
  return h("div", { class: "seg" }, options.map(o => h("div", {
    k: k + "/" + o[0], class: "tab" + (o[0] === value ? " selected" : ""), onclick: () => onpick(o[0]),
  }, o[1], o[2] != null ? h("span", { class: "count" }, String(o[2])) : null)));
}

/** A box with its current value that opens a menu of the others: [[value, label]]; `is` says which it is. */
export function choice(k, label, options, is, onpick) {
  const now = options.find(o => is(o[0]));
  const box = h("div", { k, class: "choice", onclick: () => menu(options.map(o => ({
    text: o[1], selected: o === now, onclick: () => onpick(o[0]),
  })), box, box) }, h("span", { class: "one" }, now ? now[1] : ""), h("span", null, "▾"));
  return [h("div", { class: "mono muted", style: "font-size:11rem;margin:0 10rem 0 24rem" }, label), box];
}

/** "Add to My list" or "Remove from My list"; a title that isn't on the server can only be opened. */
export function listItem(model, i) {
  if (isRemote(i)) return { text: "Open " + i.title, onclick: () => model.push({ name: "details", itemId: i.id }) };
  return { text: model.onList(i.id) ? "Remove from My list" : "Add to My list", onclick: () => model.toggleList(i.id) };
}

/** A poster that opens its title; hold OK for My list. */
export function posterCard(model, k, i, sub, width) {
  const e = i.kind === "movie" ? model.entry(i.id) : null;
  const el = card(k, u => model.client.media(u), {
    title: i.title, sub: sub === undefined ? subOf(i) : sub, art: i.poster, width: width || 124, ratio: 1.5,
    progress: e && inProgress(e) ? fraction(e) : null, watched: model.watched(i),
    onclick: () => model.push({ name: "details", itemId: i.id }),
  });
  el.hold = () => menu([listItem(model, i)], el, el);
  return el;
}

/** Posters in a row that scrolls sideways; `sub(item)` is the line under the title. */
export function posterRow(model, k, items, sub) {
  return cardRow({ "data-sk": k }, items.map(i => ({ k: k + "/" + i.id, make: () => posterCard(model, k + "/" + i.id, i, sub && sub(i)) })),
    { width: 124, height: cardHeight(124, 1.5) });
}

/** Posters per line of a grid, their width and the space between, in rem: the screen's 864 inside its edges. */
const COLS = 6, POSTER = 129, GAP = 18;

/** Posters in lines that fill the width: a section per line, for a list that scrolls. */
export function posterGrid(model, k, items, sub) {
  const lines = [];
  for (let n = 0; n < items.length; n += COLS) {
    lines.push(h("section", null, cardRow({}, items.slice(n, n + COLS).map(i => ({
      k: k + "/" + i.id, make: () => posterCard(model, k + "/" + i.id, i, sub && sub(i), POSTER),
    })), { width: POSTER, gap: GAP, height: cardHeight(POSTER, 1.5), grid: true })));
  }
  return lines;
}

/**
 * A text field. It shows as a box the remote moves over; OK turns it into an
 * input and the TV's keyboard opens. Done or Up/Down leave it.
 * `get()` and `set(v)` hold the text; `opts`: label, hint, password, onDone, live
 * (hears the text as it's typed).
 */
export function field(k, get, set, opts) {
  const o = opts || {};
  const shown = () => {
    const v = get();
    if (!v) return h("span", { class: "hint" }, o.hint || "");
    return o.password ? "•".repeat(v.length) : v;
  };
  const box = h("div", { k, class: "field" }, shown());
  box.addEventListener("click", () => edit());

  function edit() {
    const input = h("input", {
      class: "field", type: o.password ? "password" : "text", autocomplete: "off", spellcheck: "false",
      autocapitalize: "off",
    });
    input.value = get();
    if (o.live) input.addEventListener("input", () => o.live(input.value));
    let done = false;
    const finish = (next, keep) => {
      if (done) return;
      done = true;
      if (keep) set(input.value);
      while (box.firstChild) box.removeChild(box.firstChild);
      box.appendChild(shownNode());
      input.replaceWith(box);
      focus(box);
      if (next === "done" && o.onDone) o.onDone();
      else if (next === "up" || next === "down") move(next);
    };
    const shownNode = () => {
      const s = shown();
      return typeof s === "string" ? document.createTextNode(s) : s;
    };
    input.addEventListener("keydown", e => {
      const c = e.keyCode;
      // Enter, or the TV keyboard's Done
      if (c === 13 || c === 65376) { e.preventDefault(); e.stopPropagation(); finish("done", true); }
      // Back, Escape, or the TV keyboard's Cancel: keep what was typed, just leave
      else if (c === 10009 || c === 27 || c === 65385) { e.preventDefault(); e.stopPropagation(); finish(null, true); }
      else if (c === 38 || c === 40) { e.preventDefault(); e.stopPropagation(); finish(c === 38 ? "up" : "down", true); }
      else e.stopPropagation();
    });
    input.addEventListener("keyup", e => e.stopPropagation());
    input.addEventListener("blur", () => finish(null, true));
    box.replaceWith(input);
    input.focus();
  }
  return h("div", null, o.label ? h("div", { class: "field-label mono" }, o.label) : null, box);
}

/** The profile menu's Settings. */
function settings(model) {
  const box = modal(560, () => [
    h("h1", null, "Settings"),
    h("div", { k: "potato", class: "setting", onclick: () => { model.togglePotato(); box.draw(); } },
      h("div", { class: "text" },
        h("b", null, "Potato mode"),
        h("div", { class: "desc" }, "Plainer and lighter, for TVs that struggle.")),
      h("div", { class: "switch" + (prefs.potato ? " on" : "") }, h("div"))),
    h("div", { class: "btns" }, button("ok", "Close", () => box.close())),
  ], "potato");
}

/** The top bar: the server's name, the tabs, and the profile menu. */
export function topBar(model, current) {
  let name = ((model.client && model.client.name) || "Valo").toUpperCase();
  if (name.length > 28) name = name.slice(0, 27) + "…";
  const who = model.shownName || "Guest";
  const avatar = h("div", { k: "bar/profile", class: "avatar" }, who.charAt(0).toUpperCase());
  avatar.addEventListener("click", () => {
    menu([
      { text: "Profile", onclick: () => model.push({ name: "profile" }) },
      null,
      { text: "Refresh library", onclick: () => model.loadLibrary() },
      { text: "Settings", onclick: () => settings(model) },
      { text: "Change server", onclick: () => model.changeServer() },
      model.profile || model.client.token ? null : undefined,
      model.profile ? { text: "Switch profile", onclick: () => model.switchProfile() } : undefined,
      model.client.token ? { text: "Sign out", onclick: () => model.signOut() } : undefined,
    ].filter(i => i !== undefined), avatar, avatar, h("div", null,
      h("div", { style: "font-weight:700;font-size:16rem" }, who),
      h("div", { class: "muted", style: "font-size:13rem" }, model.client ? model.client.name : "")));
  });
  const tabs = [["home", "Home", { name: "home" }], ["movie", "Movies", { name: "grid", kind: "movie" }], ["series", "TV Shows", { name: "grid", kind: "series" }]];
  // the addons' catalogs, when the admin added any
  if (model.discover.sources().length) tabs.push(["streaming", "Streaming", { name: "streaming" }]);
  tabs.push(["search", "Search", { name: "search" }]);
  return h("div", { class: "topbar" },
    h("div", { class: "name one" }, name),
    h("div", { class: "sep" }),
    tabs.map(t => h("div", { k: "bar/" + t[0], class: "tab" + (current === t[0] ? " selected" : ""), onclick: () => { if (current !== t[0]) model.openTab(t[2]); } }, t[1])),
    h("div", { class: "spacer" }),
    avatar);
}

export { button };
