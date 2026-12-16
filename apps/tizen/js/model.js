// App state: which screen is up, the server session, the library, and
// keeping watch progress and My list in step with the server
// (apps/androidtv Model.kt and ui/HomeRows.kt).
import { Client, normalize, episodesOf } from "./api.js";
import { prefs, Progress, Lists, inProgress, watched as isWatched, started, fraction } from "./store.js";
import { moving, fmtRuntime, epCode } from "./dom.js";

/** Send our changes at most this often; playback saves every few seconds. */
const PUSH_EVERY_MS = 15000;
/** Look for changes made elsewhere this often (not during playback). */
const PULL_EVERY_MS = 60000;

/**
 * Screens: {name: "loading", message} | {name: "setup", error} | {name: "login", error}
 * | {name: "profiles", error} | {name: "home"} | {name: "details", itemId}
 * | {name: "player", itemId, episodeId, fromStart}
 */
export class Model {
  constructor() {
    this.progress = new Progress();
    this.lists = new Lists();
    this.stack = [{ name: "loading", message: "Starting…" }];
    this.client = null;
    this.library = null;
    this.busy = false;
    this.profiles = null;
    this.profile = null;
    this.layout = { hidden: [], order: [] };
    this.listeners = [];
    /** Orders the home rows: random, but the same all session. */
    this.seed = (Math.random() * 0x7fffffff) | 0;
    this.syncOff = false;
    this.listsOff = false;
    this.lastPull = 0;
    this.loadedAt = 0;
    this.timer = null;
    this.syncing = false;
  }

  start() {
    const saved = prefs.server;
    if (saved == null) this.replace({ name: "setup" });
    else this.connect(saved, true);
    this.wake(PUSH_EVERY_MS);
  }

  /** Something changed: redraw. */
  changed() {
    this.listeners.forEach(f => f());
  }

  get screen() {
    return this.stack[this.stack.length - 1];
  }

  // ------------------------------------------------------------ navigation

  push(s) {
    this.stack.push(this.playable(s));
    this.changed();
  }

  /** Returns false when there's nothing to go back to. */
  back() {
    if (this.stack.length <= 1) return false;
    this.stack.pop();
    this.changed();
    return true;
  }

  replace(s) {
    this.stack = [s];
    this.changed();
  }

  /** Swap the top screen, e.g. the player moving on to the next episode. */
  swap(s) {
    this.stack[this.stack.length - 1] = this.playable(s);
    this.changed();
  }

  /** A title an admin is moving can't play: its page, which says why, instead. */
  playable(s) {
    if (s.name !== "player" || !this.library) return s;
    const ep = s.episodeId ? this.library.findEpisode(s.episodeId) : null;
    const item = this.library.find(s.itemId);
    const movingNow = (item && item.unavailable) || (ep && ep[2].unavailable);
    return movingNow ? { name: "details", itemId: s.itemId } : s;
  }

  // --------------------------------------------------------------- session

  async connect(address, startup) {
    this.busy = true;
    if (startup) this.replace({ name: "loading", message: "Connecting to " + normalize(address).replace(/^[a-z]+:\/\//, "") + "…" });
    else this.changed();
    let c;
    try {
      c = await Client.connect(address);
    } catch (e) {
      this.busy = false;
      this.replace({ name: "setup", error: e.message });
      return;
    }
    this.busy = false;
    if (prefs.server !== c.base) {
      prefs.server = c.base;
      prefs.token = null;
      prefs.user = null;
    }
    c.token = prefs.token;
    this.client = c;
    this.resetSync();
    if (c.info.auth && !c.token) this.replace({ name: "login" });
    // every start asks who's watching, like a streaming service
    else if (c.token) this.chooseProfile();
    else this.loadLibrary();
  }

  async login(user, password) {
    const c = this.client;
    if (!c || this.busy) return;
    this.busy = true;
    this.changed();
    let s;
    try {
      s = await c.login(user, password);
    } catch (e) {
      this.busy = false;
      this.replace({ name: "login", error: e.message });
      return;
    }
    this.busy = false;
    c.token = s.token;
    prefs.token = s.token;
    prefs.user = s.name || user;
    this.resetSync();
    this.chooseProfile();
  }

  async loadLibrary() {
    const c = this.client;
    if (!c) return;
    if (!this.library) this.replace({ name: "loading", message: "Loading " + c.name + "…" });
    this.busy = true;
    let lib;
    try {
      lib = await c.library();
    } catch (e) {
      this.busy = false;
      if (e.unauthorized) this.signedOut(e.message);
      else if (!this.library) this.replace({ name: "setup", error: e.message });
      return;
    }
    this.busy = false;
    const first = !this.library;
    this.loadedAt = Date.now();
    this.library = lib;
    moving.art = lib.movingArt();
    if (first) this.replace({ name: "home" });
    else this.changed();
    this.pullNow();
    c.layout().then(l => { this.layout = l; this.changed(); }).catch(() => {});
  }

  // -------------------------------------------------------------- profiles

  /** "Who's watching?". Straight on to the library when the server has no profiles. */
  async chooseProfile(error) {
    const c = this.client;
    if (!c) return;
    this.library = null;
    this.profile = null;
    this.profiles = null;
    this.replace({ name: "profiles", error });
    this.busy = true;
    try {
      const p = await c.profiles();
      this.busy = false;
      if (p == null) this.loadLibrary();
      else {
        this.profiles = p;
        this.changed();
      }
    } catch (e) {
      this.busy = false;
      if (e.unauthorized) this.signedOut(e.message);
      else this.replace({ name: "profiles", error: e.message });
    }
  }

  /** Watch as `p`. A locked one needs `pin`: `onPin` hears when it's missing or wrong. */
  async pickProfile(p, pin, onPin) {
    const c = this.client;
    if (!c || this.busy) return;
    this.busy = true;
    this.changed();
    try {
      const me = await c.selectProfile(p.id, pin);
      this.busy = false;
      this.profile = (me && me.profile && { id: String(me.profile.id), name: me.profile.name, main: !!me.profile.main,
        kid: !!me.profile.kid, maxAge: me.profile.max_age, locked: !!me.profile.locked }) || p;
      this.resetSync();
      this.loadLibrary();
    } catch (e) {
      this.busy = false;
      if (e.pin && onPin) onPin(e.message || "Enter the PIN");
      else if (e.unauthorized) this.signedOut(e.message);
      else this.replace({ name: "profiles", error: e.message });
    }
  }

  /** Back to "Who's watching?", still signed in. */
  async switchProfile() {
    const c = this.client;
    if (!c) return;
    const prefix = this.prefix(c);
    // this profile's unsent progress first, under its own key
    if (!this.syncOff) await this.pushProgress(c, prefix).catch(() => {});
    if (!this.listsOff) await this.pushLists(c, prefix).catch(() => {});
    this.chooseProfile();
  }

  /** The name the app shows: the profile's, or the account's. */
  get shownName() {
    return (this.profile && this.profile.name) || prefs.user;
  }

  signedOut(message) {
    if (this.client) this.client.token = null;
    prefs.token = null;
    this.library = null;
    this.profile = null;
    this.profiles = null;
    this.replace({ name: "login", error: message });
  }

  signOut() {
    const c = this.client;
    if (!c) return;
    c.logout();
    if (c.info.auth) this.signedOut(null);
    else this.changeServer();
  }

  changeServer() {
    if (this.client) this.client.logout();
    this.client = null;
    this.library = null;
    this.profile = null;
    this.profiles = null;
    prefs.token = null;
    this.replace({ name: "setup" });
  }

  /** Back on the TV after a while: titles may have come or gone. */
  resumed() {
    const stale = Date.now() - this.loadedAt > 60000;
    if (this.library && stale && !this.busy && this.screen.name !== "player") this.loadLibrary();
  }

  // -------------------------------------------------------------- progress

  /**
   * Where one user's progress lives: keys are this plus the item id. Each
   * signed-in user of a server gets their own, and each profile but the
   * account's own its own ("<user>#p:<profile id>"), as on Android.
   */
  prefix(c) {
    const cl = c || this.client;
    const user = cl && cl.info.auth ? (prefs.user || "").toLowerCase() : "";
    const who = this.profile && !this.profile.main ? user + "#p:" + this.profile.id : user;
    return (cl ? cl.base : "") + "|@" + who + "|";
  }

  entry(id) {
    return this.progress.get(this.prefix() + id);
  }

  save(id, pos, dur) {
    this.progress.set(this.prefix() + id, pos, dur);
    this.progress.flush();
  }

  /** Progress was saved by the player: send it now. */
  playerClosed() {
    this.pushNow();
  }

  /** A movie that's been watched to the end gets the "WATCHED" sash. */
  watched(item) {
    const e = item.kind === "movie" ? this.entry(item.id) : null;
    return !!e && isWatched(e);
  }

  /** What to play next in a series: {episode, season, resume, started}. */
  nextUp(series) {
    const eps = [];
    for (const s of series.seasons) for (const e of s.episodes) eps.push([s, e]);
    if (!eps.length) return null;
    let seen = null;
    eps.forEach((se, i) => {
      const e = this.entry(se[1].id);
      if (e && (!seen || e.updated > seen[1].updated)) seen = [i, e];
    });
    const at = (i, resume, st) => ({ season: eps[i][0], episode: eps[i][1], resume, started: st });
    if (!seen) return at(0, null, false);
    if (inProgress(seen[1])) return at(seen[0], seen[1], true);
    // opened and left within its first seconds: that one again, not the next
    if (!isWatched(seen[1])) return at(seen[0], null, true);
    if (seen[0] + 1 < eps.length) return at(seen[0] + 1, null, true);
    return at(0, null, true);
  }

  /** The episode after `episodeId`, across seasons. */
  episodeAfter(series, episodeId) {
    const eps = episodesOf(series);
    const i = eps.findIndex(e => e.id === episodeId);
    return i >= 0 && i + 1 < eps.length ? eps[i + 1] : null;
  }

  /** Continue watching: unfinished movies, and the next episode of each series: [item, nextUp | null]. */
  continueWatching(lib) {
    const prefix = this.prefix();
    const seenSeries = new Set();
    const out = [];
    for (const [id, e] of this.progress.recent(prefix)) {
      if (out.length >= 20) break;
      const movie = id.indexOf("movie:") === 0 ? lib.find(id) : null;
      if (movie) {
        if (inProgress(e) && !this.lists.hides(prefix + movie.id, e.updated)) out.push([movie, null]);
        continue;
      }
      const s = lib.seriesOf(id);
      if (!s || seenSeries.has(s.id)) continue;
      seenSeries.add(s.id);
      // newest first, so `e` is the series' latest watch
      if (this.lists.hides(prefix + s.id, e.updated)) continue;
      const next = this.nextUp(s);
      if (next) out.push([s, next]);
    }
    return out;
  }

  // --------------------------------------------------------------- my list

  onList(id) {
    return this.lists.onList(this.prefix() + id);
  }

  toggleList(id) {
    this.lists.toggle(this.prefix() + id);
    this.changed();
    this.pushNow();
  }

  /** My list, newest first. */
  myList(lib) {
    return this.lists.listed(this.prefix()).map(id => lib.find(id)).filter(Boolean);
  }

  /** Take a movie or series off Continue watching, until it's watched again. */
  hide(id) {
    this.lists.hide(this.prefix() + id);
    this.changed();
    this.pushNow();
  }

  // ------------------------------------------------------------- home rows

  /** `items` in a random order that stays the same all session; `salt` gives each row its own. */
  shuffled(items, salt) {
    const key = i => mix(hash(salt + "\u0000" + i.id) ^ this.seed);
    return items.map(i => [key(i), i]).sort((a, b) => a[0] - b[0]).map(p => p[1]);
  }

  /** Up to `n` titles sharing a genre with `item`, the same ones each time. */
  similar(lib, item, n) {
    return this.shuffled(lib.all.filter(i => i.id !== item.id && i.genres.some(g => item.genres.indexOf(g) >= 0)), item.id).slice(0, n);
  }

  /** Best scored first; empty when too few titles have a score for the row to mean much. */
  topRated(lib) {
    const rated = lib.all.filter(i => i.score != null);
    if (rated.length < 5) return [];
    return this.shuffled(rated, "top").sort((a, b) => b.score - a.score);
  }

  /**
   * The home page's rows in the admin's order: [{title, wide, cards}], each
   * card {key, item, title, sub, art, progress, open, watched, removable}.
   */
  homeRows(lib) {
    const out = [];
    const posters = (title, items) => ({
      title, wide: false,
      cards: items.map(i => {
        const e = i.kind === "movie" ? this.entry(i.id) : null;
        return {
          key: title + "/" + i.id, item: i, title: i.title, sub: i.year ? String(i.year) : null, art: i.poster,
          progress: e && inProgress(e) ? fraction(e) : null, open: { name: "details", itemId: i.id }, watched: this.watched(i),
        };
      }),
    });
    const layout = this.layout;
    const shows = k => layout.hidden.indexOf(k) < 0;
    for (const key of ordered(layout.order, HOME_ROWS)) {
      if (!shows(key)) continue;
      if (key === "continue") {
        const cont = this.continueWatching(lib).map(([item, next]) => {
          if (!next) {
            const e = this.entry(item.id);
            return {
              key: "cont/" + item.id, item, title: item.title, sub: e ? fmtRuntime(e.dur - e.pos) + " left" : null,
              art: item.thumb || item.backdrop || item.poster, progress: e ? fraction(e) : null,
              open: { name: "player", itemId: item.id }, removable: true,
            };
          }
          const ep = next.episode;
          return {
            key: "cont/" + item.id, item, title: item.title, sub: epCode(next.season, ep.number) + " · " + ep.title,
            art: ep.still || item.thumb || item.backdrop || item.poster, progress: next.resume ? fraction(next.resume) : 0,
            open: { name: "player", itemId: item.id, episodeId: ep.id }, removable: true,
          };
        });
        if (cont.length) out.push({ title: "Continue watching", wide: true, cards: cont });
      } else if (key === "mylist") {
        const l = this.myList(lib);
        if (l.length) out.push(posters("My list", l));
      } else if (key === "recent") {
        const r = lib.all.filter(i => i.added != null).sort((a, b) => b.added - a.added).slice(0, 24);
        if (r.length) out.push(posters("Recently added", r));
      } else if (key === "top") {
        const t = this.topRated(lib);
        if (t.length) out.push(posters("Top rated", t.slice(0, 24)));
      } else if (key === "movies") {
        if (lib.movies.length) out.push(posters("Movies", this.shuffled(lib.movies, "movies").slice(0, 30)));
      } else if (key === "series") {
        if (lib.series.length) out.push(posters("TV shows", this.shuffled(lib.series, "series").slice(0, 30)));
      } else if (key === "genres") {
        for (const g of lib.genres().filter(x => shows("genre:" + x)).slice(0, 8)) {
          const items = this.shuffled(lib.all.filter(i => i.genres.indexOf(g) >= 0), g).slice(0, 30);
          if (items.length >= 2) out.push(posters(g, items));
        }
      }
    }
    return out;
  }

  // ------------------------------------------------------------------ sync

  resetSync() {
    this.syncOff = false;
    this.listsOff = false;
    this.lastPull = 0;
  }

  pullNow() {
    this.lastPull = 0;
    this.wake(0);
  }

  pushNow() {
    this.wake(0);
  }

  wake(ms) {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.syncOnce(), ms);
  }

  async syncOnce() {
    if (this.syncing) return this.wake(1000);
    this.syncing = true;
    try {
      const c = this.client;
      if (c && this.library) {
        const prefix = this.prefix(c);
        if (!this.listsOff) await this.pushLists(c, prefix);
        if (!this.syncOff) await this.pushProgress(c, prefix);
        const playing = this.screen.name === "player";
        if (!playing && Date.now() - this.lastPull >= PULL_EVERY_MS) {
          this.lastPull = Date.now();
          let changed = false;
          if (!this.syncOff) changed = (await this.pull(c, prefix)) || changed;
          if (!this.listsOff) changed = (await this.pullLists(c, prefix)) || changed;
          // only the profile it was fetched for
          if (changed && this.prefix(c) === prefix && this.screen.name !== "player") this.changed();
        }
      }
    } catch (e) {
      // offline or the server hiccuped: next time
    }
    this.syncing = false;
    this.wake(PUSH_EVERY_MS);
  }

  async pushProgress(c, prefix) {
    for (const [id, e] of this.progress.unsent(prefix)) {
      const at = await c.saveProgress(id, e.pos, e.dur);
      this.progress.sent(prefix, id, e, at);
    }
    this.progress.flush();
  }

  async pushLists(c, prefix) {
    const changes = this.lists.unsentList(prefix).concat(this.lists.unsentHidden(prefix).map(id => [id, null]));
    for (const [id, on] of changes) {
      const at = await c.saveListed(id, on);
      if (on == null) this.lists.sentHidden(prefix, id, at);
      else this.lists.sentList(prefix, id, on, at);
    }
  }

  async pull(c, prefix) {
    const remote = await c.progress();
    if (remote == null) {
      this.syncOff = true;
      return false;
    }
    if (!this.progress.merge(prefix, remote)) return false;
    this.progress.flush();
    return true;
  }

  async pullLists(c, prefix) {
    const mine = await c.lists("mylist");
    if (mine == null) {
      this.listsOff = true;
      return false;
    }
    const gone = (await c.lists("hidden")) || [];
    const a = this.lists.mergeList(prefix, mine.map(l => [l.key, l.on, l.updated]));
    const b = this.lists.mergeHidden(prefix, gone.map(l => [l.key, l.updated]));
    return a || b;
  }
}

export { inProgress, isWatched, started, fraction };

/** The home page's own rows in their usual order (their layout keys). */
const HOME_ROWS = ["continue", "mylist", "recent", "top", "movies", "series", "genres"];

/** `keys` in the admin's order; a row the admin never placed goes after the row it follows. */
function ordered(order, keys) {
  const out = [];
  order.forEach(k => { if (keys.indexOf(k) >= 0 && out.indexOf(k) < 0) out.push(k); });
  keys.forEach((k, i) => {
    if (out.indexOf(k) >= 0) return;
    let at = -1;
    for (let j = i - 1; j >= 0 && at < 0; j--) at = out.indexOf(keys[j]);
    out.splice(at < 0 ? 0 : at + 1, 0, k);
  });
  return out;
}

function hash(s) {
  let x = 0;
  for (let i = 0; i < s.length; i++) x = (Math.imul(x, 31) + s.charCodeAt(i)) | 0;
  return x;
}

/** Scrambles a hash so a different seed gives a different order. */
function mix(x) {
  x = Math.imul(x ^ (x >>> 16), 0x45d9f3b);
  x = Math.imul(x ^ (x >>> 16), 0x45d9f3b);
  return (x ^ (x >>> 16)) >>> 0;
}
