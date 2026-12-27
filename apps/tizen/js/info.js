// The facts on title, person and profile pages (apps/androidtv ui/TitleInfo.kt).
import { bytes, dateLong, epCode, fmtRuntime, money } from "./dom.js";
import { started, inProgress, isWatched } from "./model.js";
import { episodesOf } from "./api.js";

const same = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
const uniq = l => Array.from(new Set(l));

/** Directors and creators, by name. */
export const makers = i => uniq((i.director ? i.director.split(",") : []).concat(i.creators).map(x => x.trim()).filter(Boolean));

/** Movies or series, filtered and sorted by `g`: {items, inGenre, count(filter)}. */
export function gridTitles(model, g, all) {
  const inGenre = all.filter(i => g.genre == null || i.genres.indexOf(g.genre) >= 0);
  const status = inGenre.map(i => model.status(i));
  const items = inGenre.filter((i, n) => g.filter === "all" || status[n] === g.filter);
  const key = {
    title: null, year: i => i.year, added: i => i.added,
    maker: i => (i.director || i.creators[0] || "").toLowerCase() || null,
  }[g.sort];
  let sorted = items;
  // the library comes A to Z; titles without the key go last either way
  if (!key) sorted = g.desc ? items.slice().reverse() : items;
  else {
    const by = g.desc ? -1 : 1;
    sorted = items.filter(i => key(i) != null).map((i, n) => [key(i), n, i])
      .sort((a, b) => (a[0] < b[0] ? -by : a[0] > b[0] ? by : a[1] - b[1])).map(x => x[2])
      .concat(items.filter(i => key(i) == null));
  }
  return { inGenre, items: sorted, count: f => status.filter(s => s === f).length };
}

/** Each sort both ways: [[sort, descending], label]. */
export function sortChoices(all, kind) {
  const maker = kind === "movie" ? "Director" : "Creator";
  const out = [[["title", false], "A – Z"], [["title", true], "Z – A"], [["year", true], "Newest first"], [["year", false], "Oldest first"]];
  if (all.some(i => i.added != null)) out.push([["added", true], "Recently added"], [["added", false], "Added first"]);
  if (all.some(i => i.director || i.creators.length)) out.push([["maker", false], maker + " A – Z"], [["maker", true], maker + " Z – A"]);
  return out;
}

const score = i => i.score.toFixed(1) + (i.scoreSource ? " · " + i.scoreSource : "");
const years = i => i.year + (i.endYear && i.endYear !== i.year ? "–" + i.endYear : "");

/** [label, value, gold: it's about the file] for a title's page. */
export function titleRows(i) {
  const out = [], add = (k, v, gold) => { if (v) out.push([k, v, gold]); };
  if (i.kind === "movie") {
    add("Director", i.director);
    add("Released", i.released && dateLong(i.released));
    add("Runtime", i.duration > 0 && fmtRuntime(i.duration));
    add("Score", i.score != null && score(i));
    add("Collection", i.collection);
    add("Budget", i.budget && money(i.budget));
    add("Box office", i.revenue && money(i.revenue));
    const f = i.file || {};
    add("Quality", f.quality, true);
    add("Container", [f.container, f.video_codec].filter(Boolean).join(" · "), true);
    add("Audio", f.audio_codec && f.audio_codec + (f.audio_channels ? " · " + f.audio_channels : ""), true);
    add("Bitrate", f.bitrate && (f.bitrate / 1e6).toFixed(1) + " Mbps", true);
    add("File size", f.size && bytes(f.size));
    add("File", f.name);
  } else {
    const n = episodesOf(i).length;
    add("Created by", i.creators.join(", "));
    add("Network", i.network);
    add("Status", i.status);
    add("Years", i.year && years(i));
    add("Score", i.score != null && score(i));
    add("In library", n + " episode" + (n === 1 ? "" : "s"));
  }
  return out;
}

/** The same for an addon's title. */
export function remoteRows(i) {
  const a = i.addon || { writers: [] };
  return [
    ["Created by", i.creators.join(", ")],
    ["Writers", i.kind === "movie" && a.writers.slice(0, 4).join(", ")],
    ["Released", i.released && dateLong(i.released)], ["Country", a.country], ["Awards", a.awards], ["Details from", a.source],
  ].filter(r => r[1]);
}

/** Directors or creators first, then the cast: {name, photo, role}. */
export function people(i) {
  const role = i.kind === "movie" ? "Director" : "Creator", seen = new Set();
  return makers(i).map(name => ({ name, photo: (i.cast.find(c => c.name === name) || {}).photo, role }))
    .concat(i.cast.slice(0, 20).map(c => ({ name: c.name, photo: c.photo, role: c.character })))
    .filter(p => p.name && !seen.has(p.name + "/" + p.role) && seen.add(p.name + "/" + p.role));
}

/** Everything one person did in the library, newest first: lists of {item, character}. */
export function personIn(lib, name) {
  const p = { movies: [], shows: [], directed: [], created: [], photo: null };
  for (const item of lib.all) {
    const c = item.cast.find(x => same(x.name, name));
    if (c) {
      p.photo = p.photo || c.photo;
      (item.kind === "movie" ? p.movies : p.shows).push({ item, character: c.character });
    }
    if (item.director && item.director.split(",").some(d => same(d, name))) p.directed.push({ item, character: null });
    if (item.creators.some(d => same(d, name))) p.created.push({ item, character: null });
  }
  const all = [p.movies, p.shows, p.directed, p.created];
  all.forEach(l => l.sort((a, b) => (b.item.year || 0) - (a.item.year || 0)));
  p.titles = uniq([].concat.apply([], all).map(c => c.item));
  p.roles = [p.movies.length || p.shows.length ? "Actor" : null, p.directed.length ? "Director" : null, p.created.length ? "Creator" : null].filter(Boolean);
  const others = [].concat.apply([], p.titles.map(i => uniq(i.cast.map(c => c.name).concat(makers(i))))).filter(n => n && !same(n, name));
  p.costars = top(others, 8).map(x => ({
    name: x[0], n: x[1], photo: p.titles.map(i => (i.cast.find(c => same(c.name, x[0])) || {}).photo).find(Boolean),
  }));
  return p;
}

/** "1999–2021", or one year. */
export function span(items) {
  const from = items.map(i => i.year).filter(Boolean), to = items.map(i => i.endYear || i.year).filter(Boolean);
  if (!from.length) return null;
  const lo = Math.min.apply(null, from), hi = Math.max.apply(null, to);
  return hi > lo ? lo + "–" + hi : String(lo);
}

/** The `n` most common of `names`: [name, count]. */
export function top(names, n) {
  const c = new Map();
  names.forEach(x => c.set(x, (c.get(x) || 0) + 1));
  return Array.from(c).sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).slice(0, n);
}

/** The profile page's numbers, counted from the watch history. */
export function watchStats(model, lib) {
  // a show opened for a few seconds isn't one you've watched
  const entries = model.history().filter(x => started(x[1]));
  const w = { started: entries.length, movieSecs: 0, epSecs: 0, moviesDone: 0, epsDone: 0, inProgress: 0, recent: [] };
  const genres = new Map(), shows = new Map();
  const add = (m, k, v) => m.set(k, (m.get(k) || 0) + v);
  for (const [id, e] of entries) {
    const secs = e.dur > 0 ? Math.min(e.pos, e.dur) : e.pos, done = isWatched(e) ? 1 : 0;
    const movie = id.indexOf("movie:") === 0 ? lib.find(id) : null, ep = movie ? null : lib.findEpisode(id);
    if (!movie && !ep) continue;
    const item = movie || ep[0];
    if (movie) {
      w.movieSecs += secs;
      w.moviesDone += done;
      w.recent.push({ id, item, e, sub: movie.year ? "Movie · " + movie.year : "Movie", art: movie.thumb || movie.backdrop || movie.poster });
    } else {
      w.epSecs += secs;
      w.epsDone += done;
      const s = shows.get(item) || { item, done: 0, secs: 0, of: episodesOf(item).length };
      s.done += done;
      s.secs += secs;
      shows.set(item, s);
      w.recent.push({ id, item, e, sub: epCode(ep[1], ep[2].number, true) + " · " + ep[2].title, art: ep[2].still || item.backdrop || item.poster });
    }
    if (inProgress(e)) w.inProgress++;
    item.genres.forEach(g => add(genres, g, secs));
  }
  w.showsDone = lib.series.filter(s => model.status(s) === "watched").length;
  w.onList = model.myList(lib).length;
  w.genres = Array.from(genres).sort((a, b) => b[1] - a[1]).slice(0, 6);
  w.shows = Array.from(shows.values()).sort((a, b) => b.secs - a.secs).slice(0, 6);
  return w;
}
