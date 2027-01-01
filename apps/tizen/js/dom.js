// Building the page, and how numbers, dates and titles are written
// (apps/androidtv ui/Look.kt).
import { picture } from "./artwork.js";

/**
 * An element: h("div", {class: "x", onclick: f, k: "focus key"}, child, …).
 * Children are elements, strings, or arrays of them; null and false are skipped.
 * `k` marks something the remote can land on (see focus.js).
 */
export function h(tag, props) {
  const el = document.createElement(tag);
  if (props) {
    for (const name of Object.keys(props)) {
      const v = props[name];
      if (v == null || v === false) continue;
      if (name === "class") el.className = v;
      else if (name === "style") el.setAttribute("style", v);
      else if (name === "text") el.textContent = v;
      else if (name === "k") {
        el.dataset.k = v;
        el.tabIndex = -1;
      } else if (name.slice(0, 2) === "on") el.addEventListener(name.slice(2), v);
      else if (name === "dataset") Object.assign(el.dataset, v);
      else el.setAttribute(name, v === true ? "" : v);
    }
  }
  // after `class`, which would replace it
  if (props && props.k != null) el.classList.add("f");
  for (let i = 2; i < arguments.length; i++) add(el, arguments[i]);
  return el;
}

function add(el, c) {
  if (c == null || c === false) return;
  if (Array.isArray(c)) c.forEach(x => add(el, x));
  else el.appendChild(typeof c === "object" ? c : document.createTextNode(String(c)));
}

/** The desktop app's buttons; `primary` and `selected` ones are white. */
export function button(k, text, onclick, opts) {
  const o = opts || {};
  return h("div", {
    k, onclick: o.disabled ? null : onclick,
    class: "btn" + (o.primary ? " primary" : "") + (o.selected ? " selected" : "") + (o.disabled ? " disabled" : "")
      + (o.cls ? " " + o.cls : ""),
  }, text);
}

/** A stable muted color per title, for artwork that's missing (util::color_for). */
export function colorFor(s) {
  // FNV-1a over the UTF-8 bytes, as the desktop app does
  let hsh = 2166136261;
  const bytes = unescape(encodeURIComponent(s));
  for (let i = 0; i < bytes.length; i++) hsh = Math.imul(hsh ^ bytes.charCodeAt(i), 16777619) >>> 0;
  const hue = (hsh % 360) / 60;
  const sat = 0.45, v = 0.42;
  const c = v * sat;
  const x = c * (1 - Math.abs((hue % 2) - 1));
  const rgb = [[c, x, 0], [x, c, 0], [0, c, x], [0, x, c], [x, 0, c], [c, 0, x]][Math.floor(hue)] || [c, 0, x];
  const m = v - c;
  const srgb = l => (l <= 0.0031308 ? 12.92 * l : 1.055 * Math.pow(l, 1 / 2.4) - 0.055);
  return "rgb(" + rgb.map(l => Math.round(srgb(l + m) * 255)).join(",") + ")";
}

/** The artwork of the titles being moved, from the latest library: it gets the MOVING band. */
export const moving = { art: new Set() };

/**
 * An image filling its box, `width` rem wide, the MOVING band over it while
 * its title is being moved. `missing()` takes its place when it can't be had.
 */
export function art(url, media, width, missing) {
  if (!url) return null;
  const img = h("img", { alt: "" });
  img.addEventListener("error", () => {
    img.style.visibility = "hidden";
    if (missing && img.parentNode) img.parentNode.replaceChild(missing(), img);
  });
  picture(img, media(url), width);
  if (!moving.art.has(url)) return img;
  return [img, h("div", { class: "moving" }, h("div", null, "MOVING"))];
}

/**
 * One artwork card with a caption, for rows. `ratio` is height / width;
 * `opts`: progress (0–1), watched (the sash), plays (▶ when focused).
 */
export function card(k, media, o) {
  const box = h("div", { class: "art", style: "padding-top:" + (o.ratio * 100).toFixed(3) + "%" });
  const missing = () => h("div", { class: "placeholder", style: "background:" + colorFor(o.title) }, h("span", null, o.title));
  add(box, o.art ? art(o.art, media, o.width, missing) : missing());
  if (o.watched) add(box, h("div", { class: "sash" }, h("div", null, "WATCHED")));
  if (o.progress > 0) add(box, h("div", { class: "bar" }, h("div", { style: "width:" + Math.min(100, o.progress * 100) + "%" })));
  if (o.plays) add(box, h("div", { class: "play" }, "▶"));
  return h("div", { k, class: "card", style: "width:" + o.width + "rem", onclick: o.onclick, dataset: o.data },
    box,
    h("div", { class: "title one" }, o.title),
    o.sub ? h("div", { class: "sub one" }, o.sub) : null);
}

/** A person in a cast row: a round photo (or initial), their name and part. Cards are 120 rem wide. */
export function personCard(k, media, name, photo, role, onclick) {
  return h("div", { k, class: "card person", style: "width:120rem", onclick },
    round(name, photo, media, 96),
    h("div", { class: "title one" }, name),
    role ? h("div", { class: "sub one" }, role) : null);
}

/** A round photo, `size` rem across, or the name's initial. */
export function round(name, photo, media, size) {
  const px = "width:" + size + "rem;height:" + size + "rem;";
  const initial = () => h("div", { class: "initial", style: "background:" + colorFor(name) + ";font-size:" + size * 0.36 + "rem" }, name.charAt(0).toUpperCase() || "?");
  return h("div", { class: "art round", style: px }, photo ? art(photo, media, size, initial) : initial());
}

/** "Movies  12" over a row. */
export function rowTitle(text, count) {
  return h("div", { class: "row-title mono" }, text, count != null ? h("span", { class: "count" }, String(count)) : null);
}

/** A block of text the remote can land on, so a list scrolls down to it. `rows`: [label, value, gold]. */
export function panel(k, title, rows, more) {
  return h("div", { k, class: "info" }, h("div", { class: "kicker mono" }, title),
    (rows || []).map(r => h("div", { class: "kv" }, h("div", null, r[0]), h("div", { class: "clamp" + (r[2] ? " gold" : "") }, r[1]))), more);
}

const group = n => String(Math.round(n)).replace(/\B(?=(\d{3})+$)/g, ",");
/** "$160,000,000" */
export const money = n => "$" + group(n);

/** "1.4 GB" */
export function bytes(n) {
  return n >= 1073741824 ? (n / 1073741824).toFixed(1) + " GB" : n >= 1048576 ? Math.round(n / 1048576) + " MB" : Math.round(n / 1024) + " KB";
}

/** "just now", "3 hours ago", "yesterday", "12 days ago", from unix seconds */
export function ago(t) {
  const s = Math.max(0, Date.now() / 1000 - t);
  const n = (by, unit) => { const c = Math.floor(s / by); return c + " " + unit + (c === 1 ? "" : "s") + " ago"; };
  return s < 60 ? "just now" : s < 3600 ? n(60, "minute") : s < 86400 ? n(3600, "hour") : s < 172800 ? "yesterday"
    : s < 5184000 ? n(86400, "day") : s < 31536000 ? n(2592000, "month") : n(31536000, "year");
}

export function fmtRuntime(seconds) {
  const m = Math.round(seconds / 60);
  return m >= 60 ? Math.floor(m / 60) + "h " + (m % 60) + "m" : m + "m";
}

/** "2010 · 2h 28m · PG-13 · ★ 8.4 · Sci-Fi, Action" */
export function metaLine(item) {
  const out = [];
  if (item.year) out.push(item.endYear && item.endYear !== item.year ? item.year + "–" + item.endYear : String(item.year));
  if (item.kind === "movie") {
    if (item.duration > 0) out.push(fmtRuntime(item.duration));
  } else {
    const n = item.seasons.filter(s => s.number !== FEATURETTES).length;
    if (n) out.push(n + " season" + (n === 1 ? "" : "s"));
  }
  if (item.rating) out.push(item.rating);
  if (item.score != null) out.push("★ " + Number(item.score).toFixed(1));
  if (item.genres.length) out.push(item.genres.slice(0, 3).join(", "));
  return out.join("  ·  ");
}

/** The season number of a show's Featurettes: after every real season. */
export const FEATURETTES = 999;

export function seasonLabel(s) {
  if (s.title) return s.title;
  if (s.number === 0) return "Specials";
  if (s.number === FEATURETTES) return "Featurettes";
  return "Season " + s.number;
}

/** "S1 E2" (or "S01 E02" with `pad`), or "Featurette 2". */
export function epCode(season, ep, pad) {
  if (season.number === FEATURETTES) return "Featurette " + ep;
  const p = n => (pad && n < 10 ? "0" + n : String(n));
  return "S" + p(season.number) + " E" + p(ep);
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "Jan 5, 2021" from "2021-01-05". */
export function dateLong(s) {
  const p = s.slice(0, 10).split("-").map(Number);
  return p.length === 3 && p[1] >= 1 && p[1] <= 12 ? MONTHS[p[1] - 1] + " " + p[2] + ", " + p[0] : s;
}

/** "1:02:03" or "2:03" */
export function clock(sec) {
  const s = Math.max(0, Math.floor(sec || 0));
  const two = n => (n < 10 ? "0" : "") + n;
  const hh = Math.floor(s / 3600), mm = Math.floor((s % 3600) / 60), ss = s % 60;
  return hh > 0 ? hh + ":" + two(mm) + ":" + two(ss) : mm + ":" + two(ss);
}

/** A row of cards or a list that scrolls (see focus.js): `cls` is hscroll or vscroll. */
export function scroller(cls, props, children) {
  return h("div", Object.assign({ class: cls }, props), h("div", { class: "track" }, children));
}

/** A title's logo, in place of its name. */
export function logo(url, media, title) {
  const img = h("img", { class: "logo", alt: title });
  img.addEventListener("error", () => { if (img.parentNode) img.parentNode.replaceChild(h("h1", { class: "clamp" }, title), img); });
  return picture(img, media(url), 400, "image/png");
}

/** A short message at the bottom of the screen. */
export function toast(msg) {
  const el = h("div", { class: "toast" }, msg);
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 4000);
}
