// What the admin's Stremio addons add to browsing (apps/androidtv Addons.kt,
// Discover.kt and Filmography.kt): catalog rows on Home and the Streaming
// page, details for titles that aren't on the server (with a Request button),
// details our own titles are missing (filled in, never replaced), search
// beyond the server, subtitles, and people's filmographies from Wikidata.
// Streams are never asked for: videos always come from our server.
import { fetchJson, makeLibrary } from "./api.js";
import { prefs } from "./store.js";

/** Titles kept per catalog (the home page shows fewer). */
const ROW_MAX = 100;
/** Search results per catalog. */
const SEARCH_MAX = 30;
/** Metadata lookups at a time: fewer than on Android, for a TV's sake. */
const BATCH = 8;
/** Search the addons once typing pauses this long. */
const TYPING_MS = 400;
/** Subtitles from the addons, at most this many. */
const ADDON_SUBS = 12;
/** What comes in from the addons is put on the page together, not one by one. */
const REDRAW_MS = 500;

const list = v => (Array.isArray(v) ? v : []);
const text = v => {
  const s = typeof v === "string" || typeof v === "number" ? String(v).trim() : "";
  return s || null;
};
const strings = v => list(v).filter(x => typeof x === "string" || typeof x === "number").map(String);
const uniq = l => Array.from(new Set(l));
const quiet = p => p.catch(() => null);

/** An IMDb id as "tt0111161", from "tt0111161", "111161" or an IMDb link; else null. */
export function imdbId(s) {
  const t = s == null ? "" : String(s).trim().toLowerCase();
  if (/^\d+$/.test(t)) return "tt" + ("0000000" + t).slice(-Math.max(7, t.length));
  const m = /tt(\d{5,})/.exec(t);
  return m ? "tt" + m[1] : null;
}

/** "The Backrooms!" and "backrooms" alike. */
export function titleKey(t) {
  // Chromium 63 has no \p{L}: everything but ASCII signs and spaces counts as a letter
  const words = t.toLowerCase().split(/[\u0000-\u002f\u003a-\u0040\u005b-\u0060\u007b-\u00bf\u2000-\u206f]+/).filter(Boolean);
  return words.slice(words.length > 1 && ["the", "a", "an"].indexOf(words[0]) >= 0 ? 1 : 0).join("");
}

/** An addon's title goes by "addon:movie:tt1375666" in the app. */
export const isRemote = item => item.id.indexOf("addon:") === 0;

function splitRemote(id) {
  const m = /^addon:([^:]*):(.*)$/.exec(id);
  return m ? [m[1], m[2]] : null;
}

const seg = encodeURIComponent;

function get(a, path, ms) {
  return quiet(fetchJson(a.url.replace(/\/manifest\.json$/, "").replace(/\/+$/, "") + "/" + path, ms || 15000));
}

const call = (a, resource, kind, id) => get(a, resource + "/" + kind + "/" + seg(id) + ".json");

/** The addon answers `resource` requests for this type and id. */
function serves(a, resource, kind, id) {
  const kinds = l => !list(l).length || l.indexOf(kind) >= 0;
  // older servers don't say what it offers: subtitles
  if (!list(a.resources).length) return resource === "subtitles" && kinds(a.types);
  return a.resources.some(r => r.name === resource && kinds(r.types)
    && (r.id_prefixes == null || r.id_prefixes.some(p => id.indexOf(p) === 0)));
}

/** A Stremio meta object as one of our items; null when it isn't one. */
export function toItem(m, kind, source) {
  if (!m || typeof m !== "object") return null;
  const id = text(m.id), title = text(m.name);
  if (!id || !title) return null;
  // newer addons put genres, cast and directors in "links"
  const links = cat => list(m.links).filter(l => l && l.category === cat).map(l => text(l.name)).filter(Boolean);
  const or = (v, cat) => (strings(v).length ? strings(v) : links(cat));
  const released = text(m.released) ? text(m.released).slice(0, 10) : null;
  const years = (String(text(m.releaseInfo) || text(m.year) || "").match(/\d+/g) || []).filter(y => y.length === 4).map(Number);
  const score = parseFloat(text(m.imdbRating));
  // the TMDB addon's cast has characters and photos
  const extras = list(m.app_extras && m.app_extras.cast).filter(c => c && text(c.name))
    .map(c => ({ name: text(c.name), character: text(c.character), photo: text(c.photo) }));
  const cast = (extras.length ? extras : or(m.cast, "Cast").map(name => ({ name, character: null, photo: null }))).slice(0, 30);
  const directors = or(m.director, "Directors"), writers = or(m.writer, "Writers");
  // "148 min", "2h 28min"
  let duration = 0;
  String(text(m.runtime) || "").toLowerCase().replace(/(\d+)\s*([a-z]?)/g, (_, n, u) => { duration += n * (u === "h" ? 3600 : 60); });
  const seasons = new Map();
  for (const e of list(m.videos)) {
    const s = e && e.season, n = e && (e.episode != null ? e.episode : e.number);
    if (typeof s !== "number" || typeof n !== "number") continue;
    if (!seasons.has(s)) seasons.set(s, []);
    seasons.get(s).push({
      id: "addon/" + s + "/" + n, number: n, title: text(e.name) || text(e.title) || "", overview: text(e.overview) || text(e.description) || "",
      still: text(e.thumbnail), aired: text(e.released) ? text(e.released).slice(0, 10) : null, duration: null, score: null,
      file: null, subtitles: [], stream: null, unavailable: false,
    });
  }
  const tmdb = m.moviedb_id != null ? m.moviedb_id : m.tmdb_id != null ? m.tmdb_id : id.indexOf("tmdb:") === 0 ? id.slice(5) : null;
  return {
    id: "addon:" + kind + ":" + id, kind, title, overview: text(m.description) || "",
    poster: text(m.poster), backdrop: text(m.background), thumb: null, logo: text(m.logo),
    genres: or(m.genres, "Genres").length ? or(m.genres, "Genres") : strings(m.genre),
    imdbId: imdbId(text(m.imdb_id)) || (id.indexOf("tt") === 0 ? imdbId(id) : null), tmdbId: tmdb,
    released, year: years.length ? years[0] : released ? parseInt(released, 10) || null : null, endYear: years[1] || null,
    score: isNaN(score) ? null : score, scoreSource: isNaN(score) ? null : "IMDb", cast,
    director: directors.join(", ") || null, creators: kind === "series" ? writers : [], duration: duration || null,
    seasons: Array.from(seasons.keys()).sort((a, b) => a - b)
      .map(n => ({ number: n, title: null, episodes: seasons.get(n).sort((a, b) => a.number - b.number) })),
    rating: null, added: null, stream: null, subtitles: [], network: null, status: null, budget: null, revenue: null,
    file: null, reviews: [], collection: null, collectionIndex: null, unavailable: false,
    addon: { writers, country: text(m.country), awards: text(m.awards), source },
  };
}

function betterCast(a, b) {
  const photos = c => c.filter(x => x.photo).length;
  return photos(a) > photos(b) || (photos(a) === photos(b) && a.length > b.length);
}

/** Fill what `dst` is missing from `src`, in place; anything `dst` has stays. */
export function fill(dst, src) {
  if (dst.score == null) dst.scoreSource = src.scoreSource;
  for (const k of ["overview", "poster", "backdrop", "logo", "year", "duration", "director", "released", "endYear", "imdbId", "tmdbId", "score"]) {
    if (dst[k] == null || dst[k] === "") dst[k] = src[k];
  }
  for (const k of ["genres", "creators"]) if (!dst[k].length) dst[k] = src[k];
  // an addon's own title: the full details beat the catalog's short ones
  if (!dst.cast.length || (isRemote(dst) && betterCast(src.cast, dst.cast))) dst.cast = src.cast;
  if (!dst.addon) dst.addon = src.addon;
  else if (src.addon) {
    const d = dst.addon, s = src.addon;
    dst.addon = { writers: d.writers.length ? d.writers : s.writers, country: d.country || s.country, awards: d.awards || s.awards, source: d.source };
  }
  if (isRemote(dst) && !dst.seasons.length) dst.seasons = src.seasons;
  else {
    for (const season of dst.seasons) {
      const from = src.seasons.find(s => s.number === season.number);
      if (!from || from === season) continue;
      for (const e of season.episodes) {
        const f = from.episodes.find(x => x.number === e.number);
        if (f) for (const k of ["title", "overview", "still", "aired"]) if (!e[k]) e[k] = f[k];
      }
    }
  }
  return dst;
}

/**
 * Full details from the metadata addons that have this title, the first
 * one's winning. Addons that only know TMDB ids are asked too, once another
 * addon has told us the TMDB id; their cast comes with photos.
 */
async function meta(addons, kind, id) {
  let found = null;
  const ask = async (a, i) => {
    const r = await call(a, "meta", kind, i);
    const m = r && toItem(r.meta, kind, a.name);
    if (!m) return;
    if (!found) found = m;
    else {
      if (betterCast(m.cast, found.cast)) found.cast = m.cast;
      fill(found, m);
    }
  };
  for (const a of addons) if (serves(a, "meta", kind, id)) await ask(a, id);
  if (found && found.tmdbId && id.indexOf("tmdb:") !== 0) {
    const tid = "tmdb:" + found.tmdbId;
    for (const a of addons) if (serves(a, "meta", kind, tid) && !serves(a, "meta", kind, id)) await ask(a, tid);
  }
  return found;
}

// ------------------------------------------------------------------ languages

const LANGS = ("en eng English,nb nob Norwegian,no nor Norwegian,sv swe Swedish,da dan Danish,fi fin Finnish,de ger German,"
  + "fr fre French,es spa Spanish,it ita Italian,pt por Portuguese,nl dut Dutch,pl pol Polish,ru rus Russian,tr tur Turkish,"
  + "ar ara Arabic,he heb Hebrew,el gre Greek,cs cze Czech,hu hun Hungarian,ro rum Romanian,ja jpn Japanese,ko kor Korean,"
  + "zh chi Chinese,hi hin Hindi,uk ukr Ukrainian,vi vie Vietnamese").split(",").map(l => l.split(" "));

/** "eng", "English" and "en" are all "en". */
export function langCode(lang) {
  const l = String(lang || "").trim().toLowerCase();
  const hit = LANGS.find(x => x[0] === l || x[1] === l || x[2].toLowerCase() === l);
  return hit ? hit[0] : l || "und";
}

export function langName(code) {
  const hit = LANGS.find(x => x[0] === code);
  return hit ? hit[2] : code;
}

// ------------------------------------------------------------------- Wikidata

async function sparql(query) {
  const r = await fetchJson("https://query.wikidata.org/sparql?format=json&query=" + seg(query), 40000);
  return list(r && r.results && r.results.bindings).map(b => {
    const out = {};
    Object.keys(b).forEach(k => { out[k] = b[k].value; });
    return out;
  });
}

/** A Commons file link, as a 400-pixel-wide image. */
const commons = url => "https://commons.wikimedia.org/wiki/Special:FilePath/" + url.slice(url.lastIndexOf("/") + 1) + "?width=400";
const quoted = name => "\"" + name.trim().replace(/[\\"\n]/g, "") + "\"@en";

/** {photo, credits}. Among people with that exact name, the one with the most titles wins (the actor, not a namesake). */
async function filmography(name) {
  const rows = await sparql(`SELECT ?p (SAMPLE(?img) AS ?photo) ?imdb (SAMPLE(?t) AS ?title) (MIN(?d) AS ?date) (MAX(?s) AS ?series) WHERE {
  ?p rdfs:label ${quoted(name)}; wdt:P31 wd:Q5.
  OPTIONAL { ?p wdt:P18 ?img }
  ?work wdt:P161|wdt:P57 ?p; wdt:P345 ?imdb.
  FILTER(STRSTARTS(?imdb, "tt"))
  FILTER NOT EXISTS { ?work wdt:P31 wd:Q21191270 }
  OPTIONAL { ?work wdt:P577|wdt:P580 ?d }
  OPTIONAL { ?work rdfs:label ?t FILTER(LANG(?t) = "en") }
  BIND(EXISTS { ?work wdt:P31/wdt:P279* wd:Q5398426 } AS ?s)
} GROUP BY ?p ?imdb`);
  const n = {};
  rows.forEach(r => { n[r.p] = (n[r.p] || 0) + 1; });
  const who = Object.keys(n).sort((a, b) => n[b] - n[a])[0];
  const mine = rows.filter(r => r.p === who);
  const photo = mine.map(r => r.photo).find(Boolean);
  return {
    photo: photo ? commons(photo) : null,
    credits: mine.filter(r => r.imdb && r.title)
      .map(r => ({ imdb: r.imdb, title: r.title, year: parseInt(r.date, 10) || null, kind: r.series === "true" ? "series" : "movie" }))
      .sort((a, b) => (b.year || -1e9) - (a.year || -1e9)),
  };
}

/** Photos for these people, by name; for a shared name, the best-known one's. */
async function photosOf(names) {
  const rows = await sparql(`SELECT ?name ?img ?links WHERE {
  VALUES ?name { ${names.map(quoted).join(" ")} }
  ?p rdfs:label ?name; wdt:P31 wd:Q5; wdt:P18 ?img; wikibase:sitelinks ?links.
}`);
  const best = {};
  rows.forEach(r => { if (!best[r.name] || best[r.name].links < +r.links) best[r.name] = { links: +r.links, url: commons(r.img) }; });
  const out = {};
  Object.keys(best).forEach(k => { out[k] = best[k].url; });
  return out;
}

// --------------------------------------------------------------------- ours

/**
 * Finds an addon's title among ours: by IMDb id; else by title and year (a
 * year apart is fine: release dates differ by country). Years further apart
 * are another film, even with the same IMDb id: the server may have looked
 * up the wrong one of a remake.
 */
export class Ours {
  constructor(lib) {
    this.byImdb = new Map();
    this.byTitle = new Map();
    for (const i of lib.all) {
      const imdb = imdbId(i.imdbId), t = i.kind + ":" + titleKey(i.title);
      if (imdb) this.byImdb.set(i.kind + ":" + imdb, i);
      if (!this.byTitle.has(t)) this.byTitle.set(t, []);
      this.byTitle.get(t).push(i);
    }
  }

  find(it) {
    const gap = i => (i.year != null && it.year != null ? Math.abs(i.year - it.year) : null);
    const imdb = imdbId(it.imdbId);
    const hit = imdb && this.byImdb.get(it.kind + ":" + imdb);
    if (hit && (gap(hit) || 0) <= 1) return hit.id;
    // no year to go by: different IMDb ids are different films
    const same = (this.byTitle.get(it.kind + ":" + titleKey(it.title)) || [])
      .filter(i => (gap(i) != null ? gap(i) <= 1 : !(imdb && imdbId(i.imdbId))));
    // the closest year wins, for remakes with the same name
    const near = i => (gap(i) != null ? gap(i) : 2);
    same.sort((a, b) => near(a) - near(b));
    return same.length ? same[0].id : null;
  }
}

// ----------------------------------------------------------------- discover

export class Discover {
  constructor(model) {
    this.model = model;
    this.reset();
  }

  /** Another server, account or profile: nothing carries over. */
  reset() {
    /** Bumped, so answers to an earlier session's questions are dropped. */
    this.run = (this.run || 0) + 1;
    this.addons = [];
    this.rows = [];
    this.searchable = [];
    /** The addon list has come in (possibly empty). */
    this.loaded = false;
    this.loading = false;
    /** Catalogs as {key, title, source, service, kind, ids}: ours where the title is on the server, else the addon's. */
    this.shown = [];
    /** Addon titles, by id. */
    this.remote = new Map();
    /** From metadata addons, by "movie:tt1375666" (null: none has it). */
    this.metas = new Map();
    this.want = [];
    this.asked = new Set();
    this.fetching = false;
    /** The user's requests: null while loading, a list, or {error}. */
    this.requests = null;
    this.requestsAsked = false;
    this.sending = false;
    this.sendError = null;
    /** By lower-case name: null while loading, {photo, credits}, or {error}. */
    this.films = new Map();
    this.photos = new Map();
    /** The last addon search: {q, ids, more}. */
    this.results = null;
    clearTimeout(this.typing);
  }

  /** Draw again soon, along with whatever else comes in meanwhile. */
  changed() {
    if (this.redraw) return;
    this.redraw = setTimeout(() => {
      this.redraw = null;
      if (this.model.library && this.model.screen.name !== "player") this.model.changed();
    }, REDRAW_MS);
  }

  hasMeta() {
    return this.addons.some(a => list(a.resources).some(r => r.name === "meta"));
  }

  // --------------------------------------------------------------- loading

  /** The library (re)loaded: reload the addons and their catalogs. */
  async reload(c) {
    const run = this.run;
    this.requestsAsked = false;
    this.requests = null;
    this.loading = true;
    const addons = list(await quiet(c.addons())).filter(a => a && typeof a.url === "string");
    const catalogs = [];
    addons.forEach(a => list(a.catalogs).forEach(k => { if (k.type === "movie" || k.type === "series") catalogs.push([a, k]); }));
    const rows = await Promise.all(catalogs.map(async ([a, k]) => {
      const r = await call(a, "catalog", k.type, k.id);
      // only what's kept: a catalog can be big
      const items = list(r && r.metas).slice(0, ROW_MAX).map(m => toItem(m, k.type, a.name)).filter(Boolean);
      // "Prime  Video" -> "Prime Video"
      const name = (text(k.name) || a.name || "").split(/\s+/).join(" ");
      return items.length ? {
        key: "catalog:" + a.id + ":" + k.type + ":" + k.id, title: name + " · " + (k.type === "movie" ? "Movies" : "TV shows"),
        source: name, kind: k.type, items,
        // from an addon that only lists titles: a streaming service's list
        service: !list(a.resources).some(x => x.name === "meta"),
      } : null;
    }));
    const search = await Promise.all(addons.map(searchableIn));
    if (run !== this.run) return;
    this.loading = false;
    this.loaded = true;
    this.addons = addons;
    this.rows = rows.filter(Boolean);
    this.searchable = [].concat.apply([], search);
    this.results = null;
    const lib = this.model.library;
    if (lib) this.onLibrary(lib);
    this.changed();
  }

  /** Fill a library from what's known, and ask for the rest of what its cards are missing. */
  onLibrary(lib) {
    lib.all.forEach(i => {
      const id = imdbId(i.imdbId), m = id && this.metas.get(i.kind + ":" + id);
      if (m) fill(i, m);
      this.fillPhotos(i);
    });
    if (!this.loaded) return;
    if (this.hasMeta()) {
      lib.all.forEach(i => { if (!i.poster || !i.backdrop || !i.overview) this.wantMeta(i.kind, imdbId(i.imdbId)); });
    }
    const ours = new Ours(lib);
    this.shown = this.rows.map(r => ({
      key: r.key, title: r.title, source: r.source, service: r.service, kind: r.kind, ids: r.items.map(i => this.keep(ours, i)),
    }));
    this.fetchMore();
  }

  /** Ask the metadata addons about this title (once); `now`: ahead of the rest. */
  wantMeta(kind, id, now) {
    if (!id || (this.loaded && !this.hasMeta())) return;
    const key = kind + ":" + id;
    if (this.metas.has(key)) return;
    const at = this.want.findIndex(w => w[0] === kind && w[1] === id);
    if (this.asked.has(key) && (at < 0 || !now)) return;
    this.asked.add(key);
    if (at >= 0) this.want.splice(at, 1);
    if (now) this.want.unshift([kind, id]);
    else this.want.push([kind, id]);
  }

  /** The full details for the title whose page just opened. */
  wantItem(item) {
    this.sendError = null;
    this.wantPhotos(item);
    const r = splitRemote(item.id);
    if (r) this.wantMeta(r[0], r[1], true);
    else this.wantMeta(item.kind, imdbId(item.imdbId), true);
    this.fetchMore();
    if (r && !this.requestsAsked) this.loadRequests();
  }

  async fetchMore() {
    if (this.fetching || !this.loaded || !this.want.length) return;
    this.fetching = true;
    const run = this.run;
    const batch = this.want.splice(0, BATCH);
    const found = await Promise.all(batch.map(w => quiet(meta(this.addons, w[0], w[1]))));
    if (run !== this.run) return;
    this.fetching = false;
    let any = false;
    const byKey = new Map();
    batch.forEach((w, n) => {
      const key = w.join(":"), m = found[n];
      this.metas.set(key, m);
      if (!m) return;
      any = true;
      byKey.set(key, m);
      // a remote title's page shows the full details
      const r = this.remote.get("addon:" + key);
      if (r) fill(r, m);
    });
    const lib = this.model.library;
    if (any && lib) {
      lib.all.forEach(i => { const m = byKey.get(i.kind + ":" + imdbId(i.imdbId)); if (m) fill(i, m); });
      this.replaceLibrary();
    }
    this.changed();
    this.fetchMore();
  }

  /** Titles changed in place: a new library object, so Home sees that it has to draw them again. */
  replaceLibrary() {
    const lib = this.model.library;
    this.model.library = makeLibrary(lib.movies, lib.series);
  }

  /** Our id for an addon's title, or its own once it's kept in `remote`. */
  keep(ours, it) {
    const id = ours && ours.find(it);
    if (id) return id;
    if (!this.remote.has(it.id)) {
      const m = this.metas.get(splitRemote(it.id).join(":"));
      this.remote.set(it.id, m ? fill(it, m) : it);
    }
    return it.id;
  }

  find(lib, id) {
    return lib.find(id) || this.remote.get(id) || null;
  }

  // ------------------------------------------------------------- streaming

  /** "Netflix", "HBO Max", … in the admin's order: the streaming services, or every catalog when none is one. */
  sources() {
    const services = this.shown.some(s => s.service);
    return uniq(this.shown.filter(s => s.service || !services).map(s => s.source));
  }

  /** "Netflix, Prime Video": the streaming services listing this title. */
  streamingOn(id) {
    return uniq(this.shown.filter(s => s.service && s.ids.indexOf(id) >= 0).map(s => s.source)).join(", ") || null;
  }

  // -------------------------------------------------------------- requests

  async loadRequests() {
    const c = this.model.client;
    if (!c || !c.token) return;
    const run = this.run;
    this.requestsAsked = true;
    let r;
    try { r = await c.myRequests(); } catch (e) { r = { error: e.message }; }
    if (run !== this.run) return;
    this.requests = r;
    this.changed();
  }

  /**
   * The request that stands for this title: anyone's that isn't denied
   * (nobody asks twice), else the user's own denied one. Someone else's
   * denied request doesn't count: the user can ask again.
   */
  requestFor(item) {
    if (!Array.isArray(this.requests)) return null;
    const imdb = imdbId(item.imdbId), me = (prefs.user || "").toLowerCase();
    const matches = this.requests.filter(r => {
      const id = imdbId(r.imdb_id);
      if (id && imdb) return id === imdb;
      // the years have to agree, or a request for one film would stand for its remake too
      return String(r.title).toLowerCase() === item.title.toLowerCase() && (r.year || null) === (item.year || null);
    }).reverse();
    return matches.find(r => r.status !== "denied")
      || matches.find(r => me && String(r.requested_by || "").toLowerCase() === me) || null;
  }

  async request(item) {
    const c = this.model.client;
    if (!c || this.sending) return;
    const run = this.run;
    this.sending = true;
    this.sendError = null;
    this.model.changed();
    try {
      const r = await c.requestTitle(item);
      if (run !== this.run) return;
      this.requests = list(this.requests).concat(r);
      this.loadRequests();
    } catch (e) {
      if (run !== this.run) return;
      this.sendError = e.message;
    }
    this.sending = false;
    this.model.changed();
  }

  // ---------------------------------------------------------------- search

  /** Search the addons for `q` once typing pauses; `done` hears each time more has come. Titles we have are left out. */
  search(q, done) {
    const t = q.trim();
    if (this.results && this.results.q === t) return;
    clearTimeout(this.typing);
    this.results = null;
    if (!this.searchable.length || t.length < 2) return;
    const mine = this.results = { q: t, ids: [], more: true };
    this.typing = setTimeout(() => {
      const parts = this.searchable.map(() => []);
      let left = parts.length;
      this.searchable.forEach(async (s, n) => {
        const r = await get(s.addon, "catalog/" + s.kind + "/" + seg(s.id) + "/search=" + seg(t) + ".json", 8000);
        if (this.results !== mine) return;
        parts[n] = list(r && r.metas).slice(0, SEARCH_MAX).map(m => toItem(m, s.kind, s.addon.name)).filter(Boolean);
        left--;
        const ours = this.model.library && new Ours(this.model.library);
        mine.ids = merge(parts).filter(i => !ours || !ours.find(i)).map(i => this.keep(null, i));
        mine.more = left > 0;
        done();
      });
    }, TYPING_MS);
  }

  // ---------------------------------------------------------------- people

  /** Load a person's filmography, the first time it's asked for. */
  async loadFilms(name) {
    const key = name.toLowerCase();
    if (this.films.has(key)) return;
    const run = this.run;
    this.films.set(key, null);
    let f;
    try { f = await filmography(name); } catch (e) { f = { error: e.message }; }
    if (run !== this.run) return;
    // the titles the server doesn't have open like any addon title
    list(f.credits).forEach(c => { const i = creditItem(c); if (!this.remote.has(i.id)) this.remote.set(i.id, i); });
    this.films.set(key, f);
    this.changed();
  }

  /** Their photo from Wikidata, once loaded. */
  personPhoto(name) {
    const f = this.films.get(name.toLowerCase());
    return (f && f.photo) || this.photos.get(name) || null;
  }

  /** A filmography's titles as [id, on the server]. */
  credits(lib, f) {
    const ours = new Ours(lib);
    return f.credits.map(c => {
      const i = creditItem(c), id = ours.find(i);
      return id ? [id, true] : [i.id, false];
    });
  }

  fillPhotos(i) {
    i.cast.forEach(c => { if (!c.photo && this.photos.get(c.name)) c.photo = this.photos.get(c.name); });
  }

  /** Photos for a title's cast members who have none. */
  async wantPhotos(item) {
    const names = item.cast.slice(0, 15).filter(c => !c.photo && !this.photos.has(c.name)).map(c => c.name);
    if (!names.length) return;
    const run = this.run;
    names.forEach(n => this.photos.set(n, null));
    const found = await quiet(photosOf(names));
    if (run !== this.run || !found) return;
    names.forEach(n => this.photos.set(n, found[n] || null));
    this.fillPhotos(item);
    this.changed();
  }

  // ------------------------------------------------------------- subtitles

  /** Subtitles from the addons for a movie ("tt1375666") or an episode ("tt0903747:1:2"), language `first` first. */
  async subtitles(kind, id, first) {
    const all = await Promise.all(this.addons.filter(a => serves(a, "subtitles", kind, id)).map(async a => {
      const r = await call(a, "subtitles", kind, id);
      return list(r && r.subtitles).filter(s => s && text(s.url)).map(s => {
        const language = langCode(s.lang);
        return { id: "addon:" + (s.id || s.url), language, label: langName(language) + " · " + a.name, format: null, forced: false, url: s.url };
      });
    }));
    const subs = [].concat.apply([], all);
    return subs.filter(s => s.language === first).concat(subs.filter(s => s.language !== first)).slice(0, ADDON_SUBS);
  }
}

/** One searchable catalog per type, from the addon's manifest (the server only lists the ones that make rows). */
async function searchableIn(addon) {
  const m = await get(addon, "manifest.json");
  const out = [];
  for (const c of list(m && m.catalogs)) {
    if (!c || (c.type !== "movie" && c.type !== "series") || !c.id || out.some(x => x.kind === c.type)) continue;
    const extra = list(c.extra).filter(Boolean);
    const required = extra.filter(x => x.isRequired).map(x => x.name).concat(strings(c.extraRequired));
    const searches = extra.some(x => x.name === "search") || strings(c.extraSupported).indexOf("search") >= 0;
    if (searches && required.every(x => x === "search")) out.push({ addon, kind: c.type, id: c.id });
  }
  return out;
}

/** Results from several catalogs as one list: they take turns, so the best movie and the best series both come first; no repeats. */
export function merge(parts) {
  const seen = new Set(), out = [];
  for (let n = 0; parts.some(p => n < p.length); n++) {
    for (const p of parts) {
      const i = p[n], key = i && i.kind + ":" + (i.imdbId || i.id);
      if (!i || seen.has(key)) continue;
      seen.add(key);
      out.push(i);
    }
  }
  return out;
}

function creditItem(c) {
  return toItem({
    id: c.imdb, name: c.title, year: c.year,
    poster: "https://images.metahub.space/poster/small/" + c.imdb + "/img",
    background: "https://images.metahub.space/background/medium/" + c.imdb + "/img",
  }, c.kind, "");
}
