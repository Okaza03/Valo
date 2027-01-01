// Artwork, made small before it's shown. A server's poster can be 2000 × 3000
// and its backdrop 4K; the browser keeps such a picture whole while it's on
// the page, 24 and 33 MB each, and with a page of them a TV runs out of memory
// and closes the app. So one at a time a picture is loaded, drawn at the size
// it shows at, and only that is kept: some 20 kB.
import { rect, rem } from "./focus.js";
import { prefs } from "./store.js";

/** Nothing is loaded until the remote has rested this long: a held key passes many cards. */
const SETTLE_MS = 250;
/** Loading at the same time. The unpacking, which takes the memory, is one by one. */
const AT_ONCE = 3;
/** The small pictures kept may take this much memory together, in bytes: some 600 posters. */
const KEPT = 12 * 1024 * 1024;

/** Small pictures by address and width, the longest unused first. */
const small = new Map();
let keptBytes = 0;
let waiting = [];
let active = [];
let unpacking = Promise.resolve();
let movedAt = 0, timer = null;

/** The small picture for `key`, if it's kept. */
function kept(key) {
  const url = small.get(key);
  if (url) {
    small.delete(key);
    small.set(key, url);
  }
  return url;
}

function keep(key, url) {
  // one character of a data: address is a byte
  keptBytes += url.length - (small.get(key) || "").length;
  small.delete(key);
  small.set(key, url);
  const max = prefs.potato ? KEPT / 2 : KEPT;
  for (const k of small.keys()) {
    if (keptBytes <= max || k === key) break;
    keptBytes -= small.get(k).length;
    small.delete(k);
  }
}

/** An <img> showing `src` at `width` rem; `type` is "image/png" for one that's see-through. */
export function picture(img, src, width, type) {
  // potato mode: half the pixels
  const w = Math.round(rem(width) * (prefs.potato ? 0.7 : 1));
  // TMDB has its artwork in smaller sizes too
  if (w <= 1280) src = src.replace("//image.tmdb.org/t/p/original/", "//image.tmdb.org/t/p/" + (w <= 342 ? "w342" : w <= 780 ? "w780" : "w1280") + "/");
  const job = { img, src, w, type: type || "image/jpeg", key: w + " " + src, xhr: null };
  const have = kept(job.key);
  if (have) img.src = have;
  else {
    img.valoArt = job;
    waiting.push(job);
    soon();
  }
  return img;
}

/** `root` is back on the page: what it still waited for when it went is loaded after all. */
export function resume(root) {
  root.querySelectorAll("img").forEach(img => {
    const job = img.valoArt;
    if (job && !img.src && !job.failed && waiting.indexOf(job) < 0 && active.indexOf(job) < 0) waiting.push(job);
  });
  if (waiting.length) soon();
}

/** The remote moved: loading waits for it to rest. */
export function moved() {
  movedAt = Date.now();
}

function soon() {
  if (timer === null) timer = setTimeout(pump, Math.max(0, movedAt + SETTLE_MS - Date.now()));
}

function pump() {
  timer = null;
  // cards that have gone from the page don't need theirs any more
  const here = j => document.body.contains(j.img);
  active = active.filter(j => {
    if (here(j)) return true;
    j.xhr.abort();
    return false;
  });
  waiting = waiting.filter(here);
  if (!waiting.length) return;
  if (Date.now() - movedAt < SETTLE_MS) return soon();
  // what's on the screen first, then what's next to it
  const shows = j => {
    const r = rect(j.img);
    return r.right > 0 && r.left < window.innerWidth && r.bottom > 0 && r.top < window.innerHeight;
  };
  waiting = waiting.filter(shows).concat(waiting.filter(j => !shows(j)));
  while (active.length < AT_ONCE && waiting.length) load(waiting.shift());
}

function load(job) {
  const have = kept(job.key);
  if (have) {
    job.img.src = have;
    return;
  }
  const done = () => {
    active = active.filter(j => j !== job);
    if (waiting.length) soon();
  };
  // never as it is instead: a few full-size pictures close the app
  const fail = () => {
    job.failed = true;
    job.img.dispatchEvent(new Event("error"));
    done();
  };
  active.push(job);
  const x = job.xhr = new XMLHttpRequest();
  x.open("GET", job.src);
  x.responseType = "blob";
  x.timeout = 30000;
  x.onload = () => {
    // a file:// page (the installed app) gets 0 from some hosts that answered
    if (!x.response || !x.response.size || x.status >= 400) return fail();
    unpacking = unpacking.then(() => shrink(job, x.response)).then(done, fail);
  };
  x.onerror = x.ontimeout = fail;
  x.send();
}

async function shrink(job, blob) {
  // each takes the page some frames, which a move shouldn't have to wait for
  for (let rest; (rest = movedAt + SETTLE_MS - Date.now()) > 0;) await new Promise(r => setTimeout(r, rest));
  if (!document.body.contains(job.img)) return;
  const full = await createImageBitmap(blob);
  const scale = Math.min(1, job.w / full.width);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(full.width * scale));
  canvas.height = Math.max(1, Math.round(full.height * scale));
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingQuality = "medium";
  ctx.drawImage(full, 0, 0, canvas.width, canvas.height);
  full.close();
  const url = canvas.toDataURL(job.type, 0.85);
  // its memory goes now, not whenever the browser gets to it
  canvas.width = canvas.height = 0;
  keep(job.key, url);
  job.img.src = url;
}
