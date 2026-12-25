// What the screens share: a page that redraws without losing your place,
// the top bar, menus, and text fields for the remote (apps/androidtv ui/Ui.kt).
import { h, button } from "./dom.js";
import { artwork, releaseArtwork } from "./artwork.js";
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
    artwork(this.el);
  }

  update() {
    const key = this.draw();
    if (topLayer() === this.el) focusKey(this.touched ? key : null, this.firstKey());
    if (this.afterFocus) this.afterFocus();
    artwork(this.el);
  }

  /** Draw again with focus on `k`. */
  focusOn(k) {
    this.draw();
    this.touched = true;
    if (topLayer() === this.el) focusKey(k, this.firstKey());
    artwork(this.el);
  }

  firstKey() {
    return typeof this.first === "function" ? this.first() : this.first;
  }

  /** Off screen (another on top): remember where focus was. */
  hidden() {
    const f = focused();
    if (f && this.el.contains(f)) this.lastKey = f.dataset.k;
  }

  /** A video plays over this screen: let go of its artwork until it's back. */
  release() {
    releaseArtwork(this.el);
  }

  destroy() {}
}

/**
 * A menu over the page: [{text, onclick} | null for a line]. The first item
 * takes focus; Back (or picking one) closes it and focus goes back to `from`.
 * `anchor`: the element to show it under; centered without one.
 */
export function menu(items, from, anchor, header) {
  const app = document.getElementById("app");
  const back = from || focused();
  const close = () => {
    layer.remove();
    if (back && document.body.contains(back)) focus(back);
  };
  let n = 0;
  const box = h("div", { class: "menu" },
    header ? [h("div", { class: "head" }, header), h("div", { class: "divider" })] : null,
    items.map(it => it == null ? h("div", { class: "divider" }) : h("div", {
      k: "menu" + n++, class: "item",
      onclick: () => { close(); it.onclick(); },
    }, it.text)));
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
  focus(box.querySelector(".f"));
  return layer;
}

/**
 * A text field. It shows as a box the remote moves over; OK turns it into an
 * input and the TV's keyboard opens. Done or Up/Down leave it.
 * `get()` and `set(v)` hold the text; `opts`: label, hint, password, onDone.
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

/** The top bar: the server's name, the tabs, and the profile menu. */
export function topBar(model, current) {
  let name = ((model.client && model.client.name) || "Valo").toUpperCase();
  if (name.length > 28) name = name.slice(0, 27) + "…";
  const who = model.shownName || "?";
  const avatar = h("div", { k: "bar/profile", class: "avatar" }, who.charAt(0).toUpperCase());
  avatar.addEventListener("click", () => {
    const items = [];
    if (model.profile) items.push({ text: "Switch profile", onclick: () => model.switchProfile() });
    if (model.client && model.client.info.auth) items.push({ text: "Sign out", onclick: () => model.signOut() });
    items.push({ text: "Change server", onclick: () => model.changeServer() });
    menu(items, avatar, avatar, h("div", null,
      h("div", { style: "font-weight:700;font-size:16rem" }, who),
      h("div", { class: "muted", style: "font-size:13rem" }, model.client ? model.client.name : "")));
  });
  return h("div", { class: "topbar" },
    h("div", { class: "name one" }, name),
    h("div", { class: "sep" }),
    h("div", { k: "bar/home", class: "tab" + (current === "home" ? " selected" : ""), onclick: () => model.replace({ name: "home" }) }, "Home"),
    h("div", { class: "spacer" }),
    avatar);
}

export { button };
