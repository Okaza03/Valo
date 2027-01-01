// Rows of cards that exist only where they show. A library has hundreds of
// cards per page, and every one costs a TV memory and time on each move, so
// a row knows all its cards but makes only those on the screen and next to
// it, and takes the others off the page again.
import { scroller } from "./dom.js";
import { rect, scrolled, rem } from "./focus.js";

/** Cards made ahead to either side of the ones that show. */
const AHEAD = 2;

/**
 * A row of `cards`: [{k: its focus key, make: () => its element}], each `o.width`
 * rem wide with `o.gap` between, `o.height` tall. `o.grid`: a line of a grid,
 * where up and down stay in the same column. `o.start`: the number of the card
 * it starts at, which is also where coming down to it lands.
 */
export function cardRow(props, cards, o) {
  const el = scroller("hscroll cards" + (o.grid ? " still" : ""), Object.assign({ "data-row": "1" }, props), null);
  const gap = o.gap || 16, step = o.width + gap;
  el.valoRow = { cards, els: new Map(), step, width: o.width, grid: !!o.grid };
  el.style.height = o.height + 10 + "rem";
  const wide = 96 + cards.length * step - gap, track = el.firstElementChild;
  track.style.width = wide + "rem";
  if (o.start > 0) {
    const x = Math.round(rem(Math.max(0, Math.min(wide - 960, o.start * step))));
    track.valoScroll = { x, y: 0 };
    track.style.transform = "translate3d(" + -x + "px,0,0)";
    el.dataset.last = cards[o.start].k;
  }
  return el;
}

/** How tall a card with a caption is, in rem. */
export const cardHeight = (width, ratio) => width * ratio + 44;

/** Card `i` of `row`, made if it isn't there. */
export function cardAt(row, i) {
  const r = row.valoRow;
  let el = r.els.get(i);
  if (!el) {
    el = r.cards[i].make();
    el.style.left = 48 + i * r.step + "rem";
    el.valoIndex = i;
    r.els.set(i, el);
    row.firstElementChild.appendChild(el);
  }
  return el;
}

/** The card of `row` nearest `x` px across the screen, by number. */
export function indexNear(row, x) {
  const r = row.valoRow;
  const at = (x + scrolled(row.firstElementChild).x - rem(48 + r.width / 2)) / rem(r.step);
  return Math.max(0, Math.min(r.cards.length - 1, Math.round(at)));
}

/** Make the cards of `row` that show (none: `shows` false), and take the others away. */
export function fill(row, shows) {
  const r = row.valoRow;
  const step = rem(r.step), x = scrolled(row.firstElementChild).x - rem(48);
  const first = shows ? Math.max(0, Math.floor(x / step) - AHEAD) : 0;
  const last = shows ? Math.min(r.cards.length - 1, Math.floor((x + window.innerWidth) / step) + AHEAD) : -1;
  r.els.forEach((el, i) => {
    if ((i >= first && i <= last) || el === document.activeElement) return;
    el.remove();
    r.els.delete(i);
  });
  for (let i = first; i <= last; i++) cardAt(row, i);
}

/** Every row in `root`: filled on the screen and one row above and below it, empty elsewhere. */
export function fillRows(root) {
  const H = window.innerHeight;
  const rows = root.querySelectorAll(".cards");
  // they come top to bottom: halving finds the first that shows, without
  // measuring a whole library. All positions first, then the changes, so the
  // page is laid out once
  let first = 0, end = rows.length;
  while (first < end) {
    const mid = (first + end) >> 1, r = rect(rows[mid]);
    if (r.bottom > -r.height) end = mid;
    else first = mid + 1;
  }
  for (let r; end < rows.length && (r = rect(rows[end])).top < H + r.height;) end++;
  rows.forEach((row, i) => {
    const shows = i >= first && i < end;
    if (shows || row.valoRow.els.size) fill(row, shows);
  });
}

/** The card with focus key `k` in any row of `root`, made if need be; null: none has it. */
export function cardByKey(root, k) {
  const rows = root.querySelectorAll(".cards");
  for (let i = 0; i < rows.length; i++) {
    const at = rows[i].valoRow.cards.findIndex(c => c.k === k);
    if (at >= 0) return cardAt(rows[i], at);
  }
  return null;
}

/** Take every card in `root` off the page: a video needs the memory. */
export function emptyRows(root) {
  root.querySelectorAll(".cards").forEach(row => fill(row, false));
}
