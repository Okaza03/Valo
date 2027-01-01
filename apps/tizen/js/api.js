// Talking to the media server: the Valo API from docs/api/ (apps/androidtv Api.kt).
// Folder-listing servers aren't supported here; the desktop app crawls those.
import { FEATURETTES } from "./dom.js";

/** The server rejected our token; the user has to sign in again. */
export class Unauthorized extends Error {
  constructor() {
    super("Your session expired. Please sign in again.");
    this.unauthorized = true;
  }
}

export class ServerError extends Error {}

/** Choosing a locked profile needs its PIN, or the PIN was wrong. */
export class PinNeeded extends Error {
  constructor(m) {
    super(m);
    this.pin = true;
  }
}

/** "192.168.1.5:8080/" -> "http://192.168.1.5:8080" */
export function normalize(input) {
  const s = input.trim().replace(/\/+$/, "");
  return s.indexOf("://") >= 0 ? s : "http://" + s;
}

function origin(url) {
  const i = url.indexOf("://");
  const start = i < 0 ? 0 : i + 3;
  const slash = url.indexOf("/", start);
  return slash < 0 ? url : url.slice(0, slash);
}

/** Resolve a possibly relative URL against the server base. */
export function join(base, rel) {
  if (rel.indexOf("://") >= 0) return rel;
  if (rel[0] === "/") return origin(base) + rel;
  return base.replace(/\/+$/, "") + "/" + rel;
}

/** A number in a string ("42") goes out as a number, as the Android app sends it. */
function idValue(raw) {
  return /^(0|[1-9][0-9]{0,15})$/.test(raw) ? Number(raw) : raw;
}

const str = v => (v == null ? "" : String(v));

/** "movie" or "series" items, sorted A to Z the way the desktop app does (api::title_key). */
function collectionOf(it) {
  const c = it.collection;
  let name = null;
  if (typeof c === "string") name = c;
  else if (c && typeof c === "object" && typeof c.name === "string") name = c.name;
  name = name ? name.trim() : "";
  return name || null;
}

function titleOrder(a, b) {
  const ka = (a.collection || a.title).toLowerCase(), kb = (b.collection || b.title).toLowerCase();
  if (ka !== kb) return ka < kb ? -1 : 1;
  const big = Number.MAX_SAFE_INTEGER;
  const ia = a.collection ? (a.collectionIndex != null ? a.collectionIndex : big) : 0;
  const ib = b.collection ? (b.collectionIndex != null ? b.collectionIndex : big) : 0;
  if (ia !== ib) return ia - ib;
  const ya = a.collection ? a.year || big : 0, yb = b.collection ? b.year || big : 0;
  if (ya !== yb) return ya - yb;
  const ta = a.collection ? a.title.toLowerCase() : "", tb = b.collection ? b.title.toLowerCase() : "";
  return ta < tb ? -1 : ta > tb ? 1 : 0;
}

/** The library as the server sent it, made ready: URLs resolved, ids tagged by kind, what can't play dropped. */
export function finishLibrary(raw, base) {
  const fix = u => (u ? join(base, String(u)) : null);
  const subs = l => (Array.isArray(l) ? l : [])
    .filter(s => s && s.url)
    .map(s => ({
      id: str(s.id), language: s.language || "und", label: s.label || null, format: s.format || null,
      forced: !!s.forced, sdh: !!s.sdh, url: join(base, s.url),
    }));
  const list = v => (Array.isArray(v) ? v : []);
  const num = v => (typeof v === "number" && isFinite(v) ? v : v != null && v !== "" && isFinite(Number(v)) ? Number(v) : null);

  function item(it, kind) {
    const stream = it.stream ? join(base, String(it.stream)) : null;
    const rawId = str(it.id) || stream || str(it.title);
    const tag = kind === "movie" ? "movie" : "series";
    const out = {
      id: tag + ":" + rawId, kind, title: str(it.title), year: num(it.year), overview: str(it.overview),
      poster: fix(it.poster), backdrop: fix(it.backdrop), thumb: fix(it.thumb), logo: fix(it.logo),
      genres: list(it.genres).map(String), rating: it.rating ? String(it.rating) : null,
      duration: num(it.duration), added: num(it.added), stream, subtitles: subs(it.subtitles),
      director: it.director || null, creators: list(it.creators).map(String),
      cast: list(it.cast).map(c => ({ name: str(c.name), character: c.character || null, photo: fix(c.photo) })),
      released: it.released ? String(it.released).slice(0, 10) : null,
      endYear: num(it.end_year), network: it.network || null, status: it.status || null,
      budget: num(it.budget), revenue: num(it.revenue), score: num(it.score), scoreSource: it.score_source || null,
      file: it.file || null, reviews: list(it.reviews), collection: collectionOf(it),
      collectionIndex: num(it.collection_index), imdbId: it.imdb_id || null, tmdbId: it.tmdb_id != null ? it.tmdb_id : null,
      unavailable: !!it.unavailable,
      seasons: [],
    };
    out.seasons = list(it.seasons)
      .map(s => ({ number: num(s.number) || 0, title: s.title || null, episodes: list(s.episodes) }))
      .sort((a, b) => a.number - b.number)
      .map(s => ({
        number: s.number, title: s.title,
        episodes: s.episodes.map(e => {
          const es = join(base, str(e.stream));
          return {
            id: "episode:" + (str(e.id) || es), number: num(e.number) || 0, title: str(e.title), overview: str(e.overview),
            still: fix(e.still), duration: num(e.duration), stream: es, aired: e.aired ? String(e.aired).slice(0, 10) : null,
            score: num(e.score), file: e.file || null, subtitles: subs(e.subtitles), markers: e.markers || null,
            unavailable: !!e.unavailable || out.unavailable,
          };
        }).sort((a, b) => a.number - b.number),
      }));
    return out;
  }

  const movies = list(raw && raw.movies).map(m => item(m, "movie")).filter(m => m.stream).sort(titleOrder);
  const series = list(raw && raw.series).map(s => item(s, "series"))
    .filter(s => s.seasons.some(x => x.episodes.length)).sort(titleOrder);
  return makeLibrary(movies, series);
}

export function makeLibrary(movies, series) {
  const byId = new Map();
  movies.concat(series).forEach(i => byId.set(i.id, i));
  const episodes = new Map();
  for (const s of series) for (const season of s.seasons) for (const e of season.episodes) episodes.set(e.id, [s, season, e]);
  return {
    movies, series, all: movies.concat(series),
    find: id => byId.get(id) || null,
    /** [series, season, episode] for an episode id. */
    findEpisode: id => episodes.get(id) || null,
    seriesOf: id => { const t = episodes.get(id); return t ? t[0] : null; },
    /** Genres, the most used first. */
    genres() {
      const n = new Map();
      for (const i of this.all) for (const g of i.genres) n.set(g, (n.get(g) || 0) + 1);
      return Array.from(n.keys()).sort((a, b) => n.get(b) - n.get(a) || (a < b ? -1 : a > b ? 1 : 0));
    },
    /** The artwork of everything being moved. */
    movingArt() {
      const out = new Set();
      for (const i of this.all) {
        if (i.unavailable) [i.poster, i.backdrop, i.thumb].forEach(u => { if (u) out.add(u); });
        for (const s of i.seasons) for (const e of s.episodes) if (e.unavailable && e.still) out.add(e.still);
      }
      return out;
    },
  };
}

/** All of a series' episodes in order. */
export function episodesOf(series) {
  const out = [];
  for (const s of series.seasons) for (const e of s.episodes) out.push(e);
  return out;
}

/** How many seasons a series has, its Featurettes not counted. */
export const seasonCount = s => s.seasons.filter(x => x.number !== FEATURETTES).length;

/** The id the rest of the app uses for a `/api/progress` entry: "movie:42". */
function watchedKey(w) {
  if (w.id == null || typeof w.id === "object") return null;
  return w.type === "movie" || w.type === "episode" ? w.type + ":" + w.id : null;
}

/** The id for a My list / Continue watching entry. */
function listedKey(l) {
  if (l.type !== "movie" && l.type !== "series") return null;
  if (l.addon_id) return "addon:" + l.type + ":" + l.addon_id;
  if (l.id == null || l.id === "" || typeof l.id === "object") return null;
  return l.type + ":" + l.id;
}

/** "Valo TV on Samsung QE55Q80T", as Android sends "Valo TV on SHIELD Android TV". */
function deviceName() {
  try {
    if (window.webapis && webapis.productinfo) return "Valo TV on Samsung " + webapis.productinfo.getRealModel();
  } catch (e) { /* no product info here */ }
  return "Valo TV on Samsung TV";
}

export class Client {
  constructor(base, info, token) {
    this.base = base;
    this.info = info;
    this.token = token || null;
  }

  get name() {
    return this.info.name || this.base.replace(/^[a-z]+:\/\//, "");
  }

  /**
   * A stream, image or subtitle URL with the sign-in on it: <video> and <img>
   * can't send the Authorization header. Other hosts (a CDN) get it as is.
   */
  media(url) {
    if (!url || !this.token || url.indexOf(this.base) !== 0) return url;
    return url + (url.indexOf("?") >= 0 ? "&" : "?") + "access_token=" + encodeURIComponent(this.token);
  }

  /** One request; resolves to the Response. Network trouble becomes a ServerError saying `what`. */
  async request(method, path, body, what) {
    const headers = { Accept: "application/json" };
    if (this.token) headers.Authorization = "Bearer " + this.token;
    if (body !== undefined) headers["Content-Type"] = "application/json";
    return fetchTimeout(this.base + path, {
      method, headers, body: body === undefined ? undefined : JSON.stringify(body),
    }, 30000, what);
  }

  async login(username, password) {
    const r = await this.request("POST", "/api/login", { username, password, device: deviceName() }, "Sign-in failed");
    if (r.status === 200) {
      const s = await r.json().catch(() => null);
      if (!s || !s.token) throw new ServerError("This server has no sign-in API (/api/login).");
      return s;
    }
    if ([400, 401, 403, 422].indexOf(r.status) >= 0) throw new ServerError("Wrong username or password");
    if ([404, 405, 501].indexOf(r.status) >= 0) throw new ServerError("This server has no sign-in API (/api/login).");
    throw new ServerError("Sign-in failed: the server answered " + r.status);
  }

  /** Best effort; the session is forgotten here either way. */
  logout() {
    if (!this.token) return;
    this.request("POST", "/api/logout", {}, "").catch(() => {});
  }

  fail(r, what) {
    if (r.status === 401 || r.status === 403) throw new Unauthorized();
    throw new ServerError(what + ": the server answered " + r.status);
  }

  async library() {
    const r = await this.request("GET", "/api/library", undefined, "Can't load the library");
    if ([404, 405, 501].indexOf(r.status) >= 0) throw new ServerError("This server has a Valo API but no library (/api/library).");
    if (!r.ok) this.fail(r, "Can't load the library");
    let raw;
    try {
      raw = await r.json();
    } catch (e) {
      throw new ServerError("The server sent a library this app doesn't understand: " + e.message);
    }
    return finishLibrary(raw, this.base);
  }

  /** The user's watch progress as [id, entry]; null when the server doesn't keep it. */
  async progress() {
    const r = await this.request("GET", "/api/progress", undefined, "Can't load watch progress");
    // 401 also covers servers without sign-in, which have no user to keep it for
    if ([401, 404, 405, 501].indexOf(r.status) >= 0) return null;
    if (!r.ok) this.fail(r, "Can't load watch progress");
    const list = await r.json();
    const out = [];
    for (const w of Array.isArray(list) ? list : []) {
      const key = watchedKey(w);
      if (!key) continue;
      let pos = Math.max(0, Number(w.position) || 0), dur = Math.max(0, Number(w.duration) || 0);
      // a title the server calls completed counts as watched here too
      if (w.completed) {
        dur = dur <= 0 ? Math.max(pos, 60) : dur;
        pos = dur;
      }
      out.push([key, { pos, dur, updated: Number(w.updated) || 0 }]);
    }
    return out;
  }

  /** Save one entry. Resolves to the server's time for it, or null; throws to try again later. */
  async saveProgress(key, pos, dur) {
    const i = key.indexOf(":");
    const body = { type: key.slice(0, i), id: idValue(key.slice(i + 1)), position: pos, duration: dur };
    const r = await this.request("POST", "/api/progress", body, "Can't save watch progress");
    if (r.status === 404 || r.status === 422) return null;
    if (!r.ok) this.fail(r, "Can't save watch progress");
    const w = await r.json().catch(() => null);
    return w && w.updated > 0 ? w.updated : null;
  }

  /** My list ("mylist") or Continue watching removals ("hidden"); null when the server doesn't keep them. */
  async lists(path) {
    const r = await this.request("GET", "/api/" + path, undefined, "Can't load your lists");
    if ([401, 404, 405, 501].indexOf(r.status) >= 0) return null;
    if (!r.ok) this.fail(r, "Can't load your lists");
    const list = await r.json();
    return (Array.isArray(list) ? list : []).map(l => ({ key: listedKey(l), on: !!l.on, updated: Number(l.updated) || 0 }))
      .filter(l => l.key);
  }

  /** One change for `key`: `on` for My list, null to take it off Continue watching. Resolves to the server's time, or null. */
  async saveListed(key, on) {
    const path = on == null ? "hidden" : "mylist";
    const parts = key.split(":");
    const remote = parts[0] === "addon";
    const kind = remote ? parts[1] : parts[0];
    if (kind !== "movie" && kind !== "series") return null;
    const body = { type: kind };
    if (remote) body.addon_id = parts.slice(2).join(":");
    else body.id = idValue(key.slice(kind.length + 1));
    if (on != null) body.on = on;
    const r = await this.request("POST", "/api/" + path, body, "Can't save your lists");
    if ([404, 405, 422, 501].indexOf(r.status) >= 0) return null;
    if (!r.ok) this.fail(r, "Can't save your lists");
    const l = await r.json().catch(() => null);
    return l && l.updated > 0 ? l.updated : null;
  }

  async me() {
    const r = await this.request("GET", "/api/me", undefined, "Can't load your account");
    return r.ok ? r.json().catch(() => null) : null;
  }

  /** The server's message: "error" (Python), or "message" (Laravel's validation). */
  async errorOf(r, fallback) {
    const o = await r.json().catch(() => null);
    const m = o && (o.error || o.message);
    return m ? m.charAt(0).toUpperCase() + m.slice(1) : fallback;
  }

  /** The account's profiles; null when the server has none. */
  async profiles() {
    if (!this.token) return null;
    const r = await this.request("GET", "/api/profiles", undefined, "Can't load the profiles");
    if ([404, 405, 501].indexOf(r.status) >= 0) return null;
    if (r.status === 401) throw new Unauthorized();
    if (!r.ok) this.fail(r, "Can't load the profiles");
    const p = await r.json().catch(() => null);
    if (!p) return null;
    return {
      profiles: (p.profiles || []).map(x => ({
        id: String(x.id), name: str(x.name), main: !!x.main, kid: !!x.kid,
        maxAge: x.max_age != null ? x.max_age : null, locked: !!x.locked,
      })),
      current: p.current != null ? String(p.current) : null,
      max: p.max || 5,
      canManage: !!p.can_manage,
    };
  }

  /** Watch as profile `id` from now on; a locked one needs `pin`, else throws PinNeeded. */
  async selectProfile(id, pin) {
    const body = pin != null ? { pin } : {};
    const r = await this.request("POST", "/api/profiles/" + encodeURIComponent(id) + "/select", body, "Can't open the profile");
    if (r.ok) return (await r.json().catch(() => null)) || {};
    if (r.status === 401) throw new Unauthorized();
    if (r.status === 403) throw new PinNeeded(await this.errorOf(r, "Wrong PIN"));
    throw new ServerError(await this.errorOf(r, "Can't open the profile: the server answered " + r.status));
  }

  async addons() {
    const r = await this.request("GET", "/api/addons", undefined, "Can't load the addons");
    return r.ok ? r.json() : [];
  }

  /** What users asked the admin for. */
  async myRequests() {
    const r = await this.request("GET", "/api/requests", undefined, "Can't load your requests");
    const l = r.ok ? await r.json().catch(() => null) : null;
    if ([404, 405, 501].indexOf(r.status) >= 0 || (r.ok && !Array.isArray(l))) throw new ServerError("This server doesn't take requests.");
    if (!r.ok) this.fail(r, "Can't load your requests");
    return l;
  }

  /** Ask the admin for a title that isn't on the server. */
  async requestTitle(item) {
    const body = { title: item.title, kind: item.kind, source: "app" };
    if (item.year) body.year = item.year;
    if (item.imdbId) body.imdb_id = item.imdbId;
    if (item.poster) body.poster = item.poster;
    const r = await this.request("POST", "/api/requests", body, "Couldn't send the request");
    if ([404, 405, 501].indexOf(r.status) >= 0) throw new ServerError("This server doesn't take requests.");
    if (!r.ok) this.fail(r, "Couldn't send the request");
    return Object.assign({ title: item.title, year: item.year, imdb_id: item.imdbId, status: "pending" }, await r.json().catch(() => null));
  }

  /** Where the signed-in user is signed in; null when the server doesn't list sessions. */
  async sessions() {
    const r = await this.request("GET", "/api/sessions", undefined, "Can't load your devices");
    if ([404, 405, 501].indexOf(r.status) >= 0) return null;
    if (!r.ok) this.fail(r, "Can't load your devices");
    return r.json();
  }

  async endSession(id) {
    const r = await this.request("DELETE", "/api/sessions/" + encodeURIComponent(id), undefined, "Can't sign that device out");
    if (!r.ok) this.fail(r, "Can't sign that device out");
  }

  /** Change the signed-in user's own password; this session stays signed in. */
  async changePassword(current, password) {
    const r = await this.request("POST", "/api/password", { current_password: current, password }, "Can't change the password");
    if (r.ok) return;
    if (r.status === 401) throw new Unauthorized();
    if (r.status === 403) throw new ServerError("Your current password isn't right");
    if ([404, 405, 501].indexOf(r.status) >= 0) throw new ServerError("This server can't change passwords from the app");
    throw new ServerError(await this.errorOf(r, "The server answered " + r.status));
  }

  /** Add (`id` null) or change a profile: `p` is {name, maxAge, pin, removePin}. */
  async saveProfile(id, p) {
    const body = { name: p.name.trim(), max_age: p.maxAge };
    if (id == null && p.maxAge == null) delete body.max_age;
    if (p.pin) body.pin = p.pin;
    else if (p.removePin) body.pin = null;
    const what = id == null ? "Can't add the profile" : "Can't save the profile";
    const r = await this.request(id == null ? "POST" : "PATCH", "/api/profiles" + (id == null ? "" : "/" + encodeURIComponent(id)), body, what);
    if (!r.ok) throw new ServerError(await this.errorOf(r, what));
  }

  /** Delete a profile with its progress and My list. */
  async deleteProfile(id) {
    const r = await this.request("DELETE", "/api/profiles/" + encodeURIComponent(id), undefined, "Can't delete the profile");
    if (!r.ok) throw new ServerError(await this.errorOf(r, "Can't delete the profile"));
  }

  /** The admin's home page; the usual one when the server has none. */
  async layout() {
    const r = await this.request("GET", "/api/layout", undefined, "");
    const l = r.ok ? await r.json().catch(() => null) : null;
    return { hidden: (l && l.home_hidden) || [], order: (l && l.home_order) || [] };
  }

  /** Find the Valo API at `address`. */
  static async connect(address) {
    const base = normalize(address);
    if (base.length <= "http://".length) throw new ServerError("Enter the server's address, e.g. 192.168.1.20:8080");
    let r;
    try {
      r = await fetchTimeout(base + "/api/info", { headers: { Accept: "application/json" } }, 8000, null);
    } catch (e) {
      throw new ServerError("No answer from " + base + ". Check the address and that the server is running.");
    }
    const info = r.ok ? await r.json().catch(() => null) : null;
    if (!info || typeof info !== "object") {
      throw new ServerError(base + " answered, but it has no Valo API (/api/info). Folder-listing servers only work in the desktop app.");
    }
    return new Client(base, { name: info.name || null, auth: !!info.auth });
  }
}

/** JSON from anywhere (an addon, Wikidata); null when the answer isn't a good one. */
export async function fetchJson(url, ms) {
  const r = await fetchTimeout(url, { headers: { Accept: "application/json" } }, ms, "No answer");
  return r.ok ? r.json() : null;
}

/** fetch that gives up after `ms`; trouble reaching the server becomes a ServerError saying `what`. */
async function fetchTimeout(url, opts, ms, what) {
  const ctl = typeof AbortController === "function" ? new AbortController() : null;
  let timer;
  // Chromium 63 can't abort a fetch: there it's left to finish on its own
  const late = new Promise((_, no) => {
    timer = setTimeout(() => {
      no(Object.assign(new Error("timeout"), { name: "AbortError" }));
      if (ctl) ctl.abort();
    }, ms);
  });
  try {
    return await Promise.race([fetch(url, Object.assign({}, opts, ctl ? { signal: ctl.signal } : {})), late]);
  } catch (e) {
    if (what === null) throw e;
    throw new ServerError((what || "No answer from the server") + ": " + (e.name === "AbortError" ? "it took too long" : "the server can't be reached"));
  } finally {
    clearTimeout(timer);
  }
}
