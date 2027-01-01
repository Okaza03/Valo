// Getting around with the remote's arrows. Everything the remote can land on
// has the class "f" (see dom.h's `k`); the arrows move to the nearest one in
// that direction, within the topmost layer (a menu over a page, say). Rows
// and lists scroll by script so the focused card stays in view.
//
// A 2019 TV has little to spare, and a home page has hundreds of cards. So a
// row or list (hscroll, vscroll) doesn't really scroll: its one child, the
// "track", is moved with a CSS transform, which the TV's graphics chip does
// without drawing anything again. And positions come from the layout and
// where the tracks are heading (`rect`), so a held key never reads one that's
// halfway. js/rows.js keeps only the cards that show on the page.
import { moved } from "./artwork.js";
import { cardAt, cardByKey, fill, fillRows, indexNear } from "./rows.js";

/** The layer the remote is in: the last one on the page. */
export function topLayer() {
  const layers = document.querySelectorAll("#app > .layer");
  return layers[layers.length - 1] || null;
}

export function focused() {
  const a = document.activeElement;
  return a && a.classList && a.classList.contains("f") ? a : null;
}

/** Focus `el` and bring it into view. */
export function focus(el) {
  if (!el) return;
  moved();
  el.focus({ preventScroll: true });
  // Chromium 63 doesn't know preventScroll and scrolls the page itself: undone,
  // or it would add up with where the tracks go
  for (let p = el.parentElement; p; p = p.parentElement) {
    if (p.scrollLeft) p.scrollLeft = 0;
    if (p.scrollTop) p.scrollTop = 0;
  }
  reveal(el);
}

/** Focus the element with focus key `k` in the top layer, else `fallback`, else the first. */
export function focusKey(k, fallback) {
  const layer = topLayer();
  if (!layer) return;
  const pick = key => (key == null ? null : layer.querySelector('.f[data-k="' + cssEscape(key) + '"]'));
  const find = key => pick(key) || (key == null ? null : cardByKey(layer, key));
  focus(find(k) || find(fallback) || layer.querySelector(".f"));
}

function cssEscape(s) {
  return String(s).replace(/["\\]/g, "\\$&");
}

/** How far a track has been scrolled to, in px (it may still be on its way). */
export const scrolled = track => track.valoScroll || { x: 0, y: 0 };

/** Where `el` is on the screen once every scroll has arrived; focus's growing isn't in it. */
export function rect(el) {
  let left = 0, top = 0;
  for (let e = el; e && e.id !== "app"; e = e.offsetParent) {
    left += e.offsetLeft;
    top += e.offsetTop;
    if (e.valoScroll) {
      left -= e.valoScroll.x;
      top -= e.valoScroll.y;
    }
  }
  const width = el.offsetWidth, height = el.offsetHeight;
  return { left, top, width, height, right: left + width, bottom: top + height };
}

/** The row `el` is a card of: rows are [data-row] > .track > .f */
function rowOf(el) {
  const p = el.parentElement && el.parentElement.parentElement;
  return p && p.dataset.row ? p : null;
}

/** Move one step `dir` ("left", "right", "up", "down"). Returns whether focus moved. */
export function move(dir) {
  const layer = topLayer();
  if (!layer) return false;
  const cur = focused();
  if (!cur || !layer.contains(cur)) {
    focus(layer.querySelector(".f"));
    return true;
  }
  const sideways = dir === "left" || dir === "right";
  const curRow = rowOf(cur);
  // within a row, sideways moves stay in it
  if (sideways && curRow) {
    const by = dir === "right" ? 1 : -1;
    const to = curRow.valoRow ? (curRow.valoRow.cards[cur.valoIndex + by] ? cardAt(curRow, cur.valoIndex + by) : null)
      : by > 0 ? cur.nextElementSibling : cur.previousElementSibling;
    if (!to) return false;
    focus(to);
    return true;
  }
  const a = rect(cur);
  let candidates = [];
  const all = layer.querySelectorAll(".f");
  for (let i = 0; i < all.length; i++) {
    if (all[i] !== cur && !rowOf(all[i])) candidates.push(all[i]);
  }
  // of the rows only the next one that way, not every card of every row. They
  // come top to bottom on the page, so the first one past `cur` is it: a big
  // library has hundreds, and measuring them all took longer than drawing the move
  let near = null;
  const rows = Array.prototype.slice.call(layer.querySelectorAll("[data-row]"));
  const up = dir === "up", from = rows.indexOf(curRow);
  for (let i = from >= 0 ? from + (up ? -1 : 1) : up ? rows.length - 1 : 0; i >= 0 && i < rows.length && !near; i += up ? -1 : 1) {
    if (!(rows[i].valoRow ? rows[i].valoRow.cards.length : rows[i].firstElementChild.firstElementChild)) continue;
    const r = rect(rows[i]);
    if (sideways && r.top >= a.bottom) break;
    const inLine = Math.abs(r.top + r.height / 2 - a.top - a.height / 2) <= Math.max(a.height, r.height) / 2;
    if (sideways ? inLine : up ? r.top < a.top : r.top > a.top) near = rows[i];
  }
  if (near) {
    candidates = candidates.concat(near.valoRow ? enter(near, a) : Array.prototype.slice.call(near.firstElementChild.children));
  }
  const ax = a.left + a.width / 2, ay = a.top + a.height / 2;
  let best = null, bestScore = Infinity;
  for (const el of candidates) {
    if (el.offsetParent === null) continue;
    const b = rect(el);
    if (b.width === 0 && b.height === 0) continue;
    const bx = b.left + b.width / 2, by = b.top + b.height / 2;
    let main, side;
    // edges first, so long buttons and wide cards line up as they look
    if (dir === "right") { main = b.left - a.right; side = Math.abs(by - ay); if (bx <= ax) continue; }
    else if (dir === "left") { main = a.left - b.right; side = Math.abs(by - ay); if (bx >= ax) continue; }
    else if (dir === "down") { main = b.top - a.bottom; side = overlapX(a, b) ? 0 : Math.abs(bx - ax); if (by <= ay) continue; }
    else { main = a.top - b.bottom; side = overlapX(a, b) ? 0 : Math.abs(bx - ax); if (by >= ay) continue; }
    if (sideways && side > Math.max(a.height, b.height) / 2) continue;
    const score = Math.max(main, -4) + side * (sideways ? 4 : 1.5);
    if (score < bestScore) { bestScore = score; best = el; }
  }
  if (!best) return false;
  const row = rowOf(best);
  if (!sideways && row && !row.valoRow && row.dataset.last) {
    const last = row.querySelector('.f[data-k="' + cssEscape(row.dataset.last) + '"]');
    if (last && visibleIn(last, row)) best = last;
  }
  focus(best);
  return true;
}

/** The card of `row` to land on from `a`: the one focused there last if it shows, else the nearest across. */
function enter(row, a) {
  const r = row.valoRow;
  const last = r.grid ? -1 : r.cards.findIndex(c => c.k === row.dataset.last);
  if (last >= 0) {
    const el = cardAt(row, last);
    if (visibleIn(el, row)) return el;
  }
  return cardAt(row, indexNear(row, a.left + a.width / 2));
}

function overlapX(a, b) {
  return b.left < a.right && b.right > a.left;
}

function visibleIn(el, box) {
  const a = rect(el), b = rect(box);
  return a.left >= b.left - 1 && a.right <= b.right + 1;
}

/**
 * Scroll `el`'s rows and lists so it's in view: a row (class hscroll) keeps it
 * at least a card from its edges, a list (class vscroll) puts its section near
 * the top (`data-top`, in rem, how far down), or, with `data-pad`, only keeps
 * it that far from its edges.
 */
export function reveal(el) {
  let down = false;
  for (let p = el.parentElement; p && p.id !== "app"; p = p.parentElement) {
    const across = p.classList.contains("hscroll");
    if (!across && !p.classList.contains("vscroll")) continue;
    const track = p.firstElementChild;
    const at = scrolled(track), r = rect(p), e = rect(el);
    if (across) {
      const pad = rem(p.dataset.pad || 48);
      if (e.right > r.right - pad) scrollTo(p, "x", at.x + e.right - (r.right - pad));
      else if (e.left < r.left + pad) scrollTo(p, "x", at.x - (r.left + pad - e.left));
      if (p.dataset.row) p.dataset.last = el.dataset.k;
    } else if (p.dataset.pad) {
      // a menu, say: no further than it takes
      const pad = rem(p.dataset.pad);
      if (e.bottom > r.bottom - pad) scrollTo(p, "y", at.y + e.bottom - (r.bottom - pad));
      else if (e.top < r.top + pad) scrollTo(p, "y", at.y - (r.top + pad - e.top));
    } else {
      // the section the element is in (a direct child of the track)
      let sec = el;
      while (sec.parentElement && sec.parentElement !== track) sec = sec.parentElement;
      // the first section stays where it is, so nothing above it scrolls off
      scrollTo(p, "y", sec === track.firstElementChild ? 0 : at.y + rect(sec).top - r.top - rem(p.dataset.top || 0));
      if (scrolled(track).y !== at.y) down = true;
    }
  }
  // sideways only this row changes; after a scroll up or down any may
  const row = rowOf(el);
  if (row && row.valoRow && !down) fill(row, true);
  else if (down) fillRows(topLayer() || document);
}

/** px for `n` rem (1rem is a 960th of the screen's width). */
export function rem(n) {
  return (Number(n) * window.innerWidth) / 960;
}

/** Scroll `el` to `to` (px) on `axis` ("x" or "y"); `now`: without the glide. */
function scrollTo(el, axis, to, now) {
  const track = el.firstElementChild;
  const max = axis === "x" ? track.offsetWidth - el.clientWidth : track.offsetHeight - el.clientHeight;
  to = Math.max(0, Math.min(max, Math.round(to)));
  const at = scrolled(track);
  if (at[axis] === to && !now) return;
  const next = { x: at.x, y: at.y };
  next[axis] = to;
  track.valoScroll = next;
  // a key pressed on the way there glides on from where it is
  track.style.transition = now ? "none" : "";
  track.style.transform = "translate3d(" + -next.x + "px," + -next.y + "px,0)";
}

/** Scroll `el` to `to` (px) on `axis` ("x" or "y") at once, stopping any scroll on its way. */
export function scrollNow(el, axis, to) {
  scrollTo(el, axis, to, true);
}

/** Where everything scrolls to, by the element's `data-sk`, to put back after a redraw. */
export function saveScroll(root) {
  const out = {};
  root.querySelectorAll("[data-sk]").forEach(el => {
    out[el.dataset.sk] = [scrolled(el.firstElementChild), el.dataset.last];
  });
  return out;
}

export function restoreScroll(root, saved) {
  root.querySelectorAll("[data-sk]").forEach(el => {
    const s = saved[el.dataset.sk];
    if (!s) return;
    // a row can start further along than it was left
    if (s[0].x !== scrolled(el.firstElementChild).x) scrollNow(el, "x", s[0].x);
    if (s[0].y) scrollNow(el, "y", s[0].y);
    if (s[1]) el.dataset.last = s[1];
  });
}
