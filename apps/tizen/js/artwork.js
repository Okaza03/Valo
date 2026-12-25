// Which cards have their picture loaded. A server's artwork can be 4K, and a
// home page has hundreds of cards: with all of it loaded a TV runs out of
// memory, crawls, and in the end closes the app. So only the cards on the
// screen and those just around it have their picture; the rest let go of it.
// Rows further off sleep: they keep their place, but their cards aren't laid
// out or drawn, which every move would otherwise pay for.
import { rect, scrolled, topLayer } from "./focus.js";

/** Cards loaded ahead to either side of the ones that show. */
const AHEAD = 2;
/** Cards this far off the screen let go of theirs (further, so going back and forth doesn't reload). */
const KEEP = 5;
/** Wait for the remote to settle: a held key passes many cards. */
const SETTLE_MS = 120;

let timer = null;

/** The picture of a card in a row, loaded once the card comes near the screen. */
export function lazy(img, src) {
  img.valoSrc = src;
  img.classList.add("lazy");
  return img;
}

function load(img) {
  if (img.valoSrc && !img.getAttribute("src")) img.src = img.valoSrc;
}

function unload(img) {
  if (img.getAttribute("src")) img.removeAttribute("src");
}

/** Bring the pictures in line with what's on the screen, soon. */
export function artworkSoon() {
  clearTimeout(timer);
  timer = setTimeout(() => {
    const layer = topLayer();
    if (layer) artwork(layer);
  }, SETTLE_MS);
}

/** Bring the pictures in `root` in line with what's on the screen, now. */
export function artwork(root) {
  const H = window.innerHeight, W = window.innerWidth;
  const rows = root.querySelectorAll("[data-row]");
  // all positions first, then the changes, so the page is laid out once
  const plan = [];
  for (let i = 0; i < rows.length; i++) {
    const r = rect(rows[i]);
    // the row above and the row below are next
    plan.push({
      row: rows[i], height: r.height,
      onScreen: r.bottom > 0 && r.top < H,
      shows: r.bottom > -r.height && r.top < H + r.height,
      near: r.bottom > -3 * r.height && r.top < H + 3 * r.height,
    });
  }
  const loads = [];
  plan.forEach(p => { if (p.near) wake(p.row); });
  for (const p of plan) {
    const track = p.row.firstElementChild, cards = track.children;
    if (!p.near) {
      if (p.row.valoAsleep) continue;
      for (let i = 0; i < cards.length; i++) each(cards[i], unload);
      p.row.style.height = p.height + "px";
      track.style.display = "none";
      p.row.valoAsleep = true;
      continue;
    }
    if (!cards.length || !cards[0].querySelector(".lazy, .placeholder")) continue;
    const step = cards.length > 1 ? cards[1].offsetLeft - cards[0].offsetLeft : W;
    const first = Math.floor((scrolled(track).x - cards[0].offsetLeft) / step), last = first + Math.ceil(W / step);
    for (let i = 0; i < cards.length; i++) {
      if (p.shows && i >= first - AHEAD && i <= last + AHEAD) {
        const now = p.onScreen && i >= first && i <= last;
        each(cards[i], img => loads.push([now ? 0 : 1, img]));
      } else if (!p.shows || i < first - KEEP || i > last + KEEP) each(cards[i], unload);
    }
  }
  // what's on the screen goes to the server first
  [0, 1].forEach(turn => loads.forEach(l => { if (l[0] === turn) load(l[1]); }));
}

function each(card, f) {
  const img = card.querySelector(".lazy");
  if (img) f(img);
}

/** Lay a sleeping row out again: before focus goes to it, or it comes near the screen. */
export function wake(row) {
  if (!row.valoAsleep) return;
  row.valoAsleep = false;
  row.style.height = "";
  row.firstElementChild.style.display = "";
}

/** Let go of every card's picture in `root`: a video needs the memory. */
export function releaseArtwork(root) {
  root.querySelectorAll(".lazy").forEach(unload);
}
