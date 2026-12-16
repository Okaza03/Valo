// Getting around with the remote's arrows. Everything the remote can land on
// has the class "f" (see dom.h's `k`); the arrows move to the nearest one in
// that direction, within the topmost layer (a menu over a page, say). Rows
// and lists scroll by script so the focused card stays in view.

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
  el.focus({ preventScroll: true });
  reveal(el);
}

/** Focus the element with focus key `k` in the top layer, else `fallback`, else the first. */
export function focusKey(k, fallback) {
  const layer = topLayer();
  if (!layer) return;
  const pick = key => (key == null ? null : layer.querySelector('.f[data-k="' + cssEscape(key) + '"]'));
  focus(pick(k) || pick(fallback) || layer.querySelector(".f"));
}

function cssEscape(s) {
  return String(s).replace(/["\\]/g, "\\$&");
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
  const a = cur.getBoundingClientRect();
  const ax = a.left + a.width / 2, ay = a.top + a.height / 2;
  let best = null, bestScore = Infinity;
  const all = layer.querySelectorAll(".f");
  for (let i = 0; i < all.length; i++) {
    const el = all[i];
    if (el === cur || el.offsetParent === null) continue;
    const b = el.getBoundingClientRect();
    if (b.width === 0 && b.height === 0) continue;
    const bx = b.left + b.width / 2, by = b.top + b.height / 2;
    let main, side;
    // edges first, so long buttons and wide cards line up as they look
    if (dir === "right") { main = b.left - a.right; side = Math.abs(by - ay); if (bx <= ax) continue; }
    else if (dir === "left") { main = a.left - b.right; side = Math.abs(by - ay); if (bx >= ax) continue; }
    else if (dir === "down") { main = b.top - a.bottom; side = overlapX(a, b) ? 0 : Math.abs(bx - ax); if (by <= ay) continue; }
    else { main = a.top - b.bottom; side = overlapX(a, b) ? 0 : Math.abs(bx - ax); if (by >= ay) continue; }
    // within a row, sideways moves stay in it
    if ((dir === "left" || dir === "right") && side > Math.max(a.height, b.height) / 2) continue;
    const score = Math.max(main, -4) + side * (dir === "up" || dir === "down" ? 1.5 : 4);
    if (score < bestScore) { bestScore = score; best = el; }
  }
  if (!best) return false;
  // into another row: its card nearest the screen's left edge that's in view
  // would be a jump; land on the one that was focused there last, if it shows
  const row = best.closest("[data-row]");
  if ((dir === "up" || dir === "down") && row && !row.contains(cur) && row.dataset.last) {
    const last = row.querySelector('.f[data-k="' + cssEscape(row.dataset.last) + '"]');
    if (last && visibleIn(last, row)) best = last;
  }
  focus(best);
  return true;
}

function overlapX(a, b) {
  return b.left < a.right && b.right > a.left;
}

function visibleIn(el, box) {
  const a = el.getBoundingClientRect(), b = box.getBoundingClientRect();
  return a.left >= b.left - 1 && a.right <= b.right + 1;
}

/**
 * Scroll `el`'s rows and lists so it's in view: a row (class hscroll) keeps it
 * at least a card from its edges, a list (class vscroll) puts its section near
 * the top (`data-top`, in rem, how far down).
 */
export function reveal(el) {
  for (let p = el.parentElement; p && p.id !== "app"; p = p.parentElement) {
    if (p.classList.contains("hscroll")) {
      const r = p.getBoundingClientRect(), e = el.getBoundingClientRect();
      const pad = rem(p.dataset.pad || 48);
      if (e.right > r.right - pad) scrollTo(p, "x", p.scrollLeft + e.right - (r.right - pad));
      else if (e.left < r.left + pad) scrollTo(p, "x", p.scrollLeft - (r.left + pad - e.left));
      const row = p.closest("[data-row]");
      if (row) row.dataset.last = el.dataset.k;
    } else if (p.classList.contains("vscroll")) {
      const r = p.getBoundingClientRect();
      // the section the element is in (a direct child of the list)
      let sec = el;
      while (sec.parentElement && sec.parentElement !== p) sec = sec.parentElement;
      const s = sec.getBoundingClientRect();
      const mode = p.dataset.mode || "top";
      if (mode === "top") {
        const top = rem(p.dataset.top || 0);
        // the first sections stay where they are, so nothing above them scrolls off
        const target = sec === p.firstElementChild ? 0 : p.scrollTop + s.top - r.top - top;
        scrollTo(p, "y", Math.max(0, target));
      } else {
        const pad = rem(24);
        const e = el.getBoundingClientRect();
        if (e.bottom > r.bottom - pad) scrollTo(p, "y", p.scrollTop + e.bottom - (r.bottom - pad));
        else if (e.top < r.top + pad) scrollTo(p, "y", Math.max(0, p.scrollTop - (r.top + pad - e.top)));
      }
    }
  }
}

/** px for `n` rem (1rem is a 960th of the screen's width). */
export function rem(n) {
  return (Number(n) * window.innerWidth) / 960;
}

// smooth scrolling of our own: Chromium 69 has scroll-behavior, but a held
// arrow key would queue up animations
const anims = new WeakMap();
function scrollTo(el, axis, to) {
  const prop = axis === "x" ? "scrollLeft" : "scrollTop";
  const max = axis === "x" ? el.scrollWidth - el.clientWidth : el.scrollHeight - el.clientHeight;
  to = Math.max(0, Math.min(max, Math.round(to)));
  const from = el[prop];
  if (from === to) return;
  const prev = anims.get(el);
  if (prev) cancelAnimationFrame(prev.id);
  const start = performance.now(), dur = 160;
  const step = now => {
    const t = Math.min(1, (now - start) / dur);
    el[prop] = from + (to - from) * (1 - Math.pow(1 - t, 3));
    if (t < 1) anims.set(el, { id: requestAnimationFrame(step) });
    else anims.delete(el);
  };
  anims.set(el, { id: requestAnimationFrame(step) });
}

/** Scroll `el` to `to` (px) on `axis` ("x" or "y") at once, stopping any scroll on its way. */
export function scrollNow(el, axis, to) {
  const prev = anims.get(el);
  if (prev) cancelAnimationFrame(prev.id);
  anims.delete(el);
  el[axis === "x" ? "scrollLeft" : "scrollTop"] = to;
}

/** Where everything scrolls to, by the element's `data-sk`, to put back after a redraw. */
export function saveScroll(root) {
  const out = {};
  root.querySelectorAll("[data-sk]").forEach(el => {
    out[el.dataset.sk] = [el.scrollLeft, el.scrollTop, el.dataset.last];
  });
  return out;
}

export function restoreScroll(root, saved) {
  root.querySelectorAll("[data-sk]").forEach(el => {
    const s = saved[el.dataset.sk];
    if (!s) return;
    el.scrollLeft = s[0];
    el.scrollTop = s[1];
    if (s[2]) el.dataset.last = s[2];
  });
}
