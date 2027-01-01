// What the app remembers between runs, in the TV's localStorage: the server,
// the sign-in, where each title was left off, and My list
// (apps/androidtv Store.kt, which keeps the same in files).

function load(name, fallback) {
  try {
    const v = JSON.parse(localStorage.getItem("valo." + name));
    return v == null ? fallback : v;
  } catch (e) {
    return fallback;
  }
}

function store(name, v) {
  try {
    localStorage.setItem("valo." + name, JSON.stringify(v));
  } catch (e) {
    // full: the server keeps it anyway
  }
}

export const prefs = {
  get server() { return load("server", null); },
  set server(v) { store("server", v); },
  get token() { return load("token", null); },
  set token(v) { store("token", v); },
  get user() { return load("user", null); },
  set user(v) { store("user", v); },
  /** Subtitles in this language are turned on by themselves; null = off. */
  get subtitleLanguage() { return load("subtitleLanguage", null); },
  set subtitleLanguage(v) { store("subtitleLanguage", v); },
  /** Potato mode: plainer and lighter, for TVs that struggle. */
  get potato() { return load("potato", false); },
  set potato(v) { store("potato", v); },
  /** The last version whose "What's new" was shown. */
  get seenVersion() { return load("seenVersion", null); },
  set seenVersion(v) { store("seenVersion", v); },
};

const now = () => Math.floor(Date.now() / 1000);

/** One title's resume point. */
export function entry(pos, dur, updated) {
  return { pos, dur, updated };
}

export const fraction = e => (e.dur > 0 ? Math.max(0, Math.min(1, e.pos / e.dur)) : 0);
/** Watched for more than a peek: a few seconds in doesn't count. */
export const started = e => e.pos > 30;
/** Started, not finished (90% counts as finished, which skips the end credits). */
export const inProgress = e => started(e) && (e.dur <= 0 || e.pos < e.dur * 0.9);
export const watched = e => e.dur > 0 && !inProgress(e) && started(e);

/**
 * Resume points keyed by "<server>|@<user>|<id>". An entry at position 0 is a
 * cleared one, kept so the clearing reaches the server.
 */
export class Progress {
  constructor() {
    const s = load("progress", {});
    this.entries = s.entries || {};
    this.unsentKeys = new Set(s.unsent || []);
  }

  get(key) {
    const e = this.entries[key];
    return e && e.pos > 0 ? e : null;
  }

  set(key, pos, dur) {
    this.entries[key] = entry(pos, dur, now());
    this.unsentKeys.add(key);
  }

  /** Entries for one server and user, newest first: [id, entry]. */
  recent(prefix) {
    return Object.keys(this.entries)
      .filter(k => k.indexOf(prefix) === 0 && this.entries[k].pos > 0)
      .map(k => [k.slice(prefix.length), this.entries[k]])
      .sort((a, b) => b[1].updated - a[1].updated);
  }

  /** Take the server's entries ([id, entry]) where they're newer. Returns whether anything changed. */
  merge(prefix, remote) {
    let changed = false;
    for (const [id, e] of remote) {
      const key = prefix + id;
      const have = this.entries[key];
      if (have && have.updated >= e.updated) continue;
      this.unsentKeys.delete(key);
      this.entries[key] = e;
      changed = true;
    }
    return changed;
  }

  unsent(prefix) {
    const out = [];
    this.unsentKeys.forEach(k => {
      if (k.indexOf(prefix) === 0 && this.entries[k]) out.push([k.slice(prefix.length), this.entries[k]]);
    });
    return out;
  }

  /** The server has `id` as it was in `sent`: stop sending it, and take the server's time. */
  sent(prefix, id, sent, serverUpdated) {
    const key = prefix + id;
    const local = this.entries[key];
    if (!local || local.updated !== sent.updated) return;
    if (serverUpdated) this.entries[key] = entry(local.pos, local.dur, serverUpdated);
    this.unsentKeys.delete(key);
  }

  flush() {
    store("progress", { entries: this.entries, unsent: Array.from(this.unsentKeys) });
  }
}

/**
 * My list, titles taken off Continue watching, and the titles each library
 * had when last seen (for New arrivals), keyed like Progress.
 */
export class Lists {
  constructor() {
    const s = load("lists", {});
    /** Newest first. */
    this.watchlist = s.watchlist || [];
    /** When each was taken off Continue watching. */
    this.hidden = s.hidden || {};
    this.knownIds = s.known || {};
    this.names = s.names || {};
    /** When each My list key was last added or taken off. */
    this.changed = s.changed || {};
    this.unsentListKeys = new Set(s.unsentList || []);
    this.unsentHiddenKeys = new Set(s.unsentHidden || []);
  }

  onList(key) {
    return this.watchlist.indexOf(key) >= 0;
  }

  toggle(key) {
    this.setListed(key, !this.onList(key), now());
    this.unsentListKeys.add(key);
    this.save();
  }

  setListed(key, on, at) {
    const i = this.watchlist.indexOf(key);
    if (i >= 0) this.watchlist.splice(i, 1);
    if (on) {
      // newest first; titles from before syncing count as oldest
      let at2 = this.watchlist.findIndex(k => (this.changed[k] || 0) <= at);
      if (at2 < 0) at2 = this.watchlist.length;
      this.watchlist.splice(at2, 0, key);
    }
    this.changed[key] = at;
  }

  /** Take the server's adds and removals ([id, on, when]) that are newer than ours. */
  mergeList(prefix, remote) {
    let any = false;
    for (const [id, on, at] of remote) {
      const key = prefix + id;
      if ((this.changed[key] != null ? this.changed[key] : -1) >= at) continue;
      this.unsentListKeys.delete(key);
      this.setListed(key, on, at);
      any = true;
    }
    if (any) this.save();
    return any;
  }

  /** My list changes still to be sent: [id, on the list]. */
  unsentList(prefix) {
    const out = [];
    this.unsentListKeys.forEach(k => {
      if (k.indexOf(prefix) === 0) out.push([k.slice(prefix.length), this.onList(k)]);
    });
    return out;
  }

  sentList(prefix, id, on, at) {
    const key = prefix + id;
    // changed again while this was on its way: that goes next
    if (this.onList(key) !== on) return;
    this.unsentListKeys.delete(key);
    this.changed[key] = at || this.changed[key] || now();
    this.save();
  }

  mergeHidden(prefix, remote) {
    let any = false;
    for (const [id, at] of remote) {
      const key = prefix + id;
      if ((this.hidden[key] != null ? this.hidden[key] : -1) >= at) continue;
      this.hidden[key] = at;
      any = true;
    }
    if (any) this.save();
    return any;
  }

  unsentHidden(prefix) {
    const out = [];
    this.unsentHiddenKeys.forEach(k => { if (k.indexOf(prefix) === 0) out.push(k.slice(prefix.length)); });
    return out;
  }

  sentHidden(prefix, id, at) {
    const key = prefix + id;
    this.unsentHiddenKeys.delete(key);
    if (at) this.hidden[key] = at;
    this.save();
  }

  /** Item ids on the list for one server and user. */
  listed(prefix) {
    return this.watchlist.filter(k => k.indexOf(prefix) === 0).map(k => k.slice(prefix.length));
  }

  hide(key) {
    this.hidden[key] = now();
    this.unsentHiddenKeys.add(key);
    this.save();
  }

  /** Whether `key`, last watched at `updated`, was taken off since; watching it again brings it back. */
  hides(key, updated) {
    const at = this.hidden[key];
    return at != null && updated <= at;
  }

  /** Null the first time a library is seen: nothing counts as new yet. */
  known(prefix) {
    return this.knownIds[prefix] ? new Set(this.knownIds[prefix]) : null;
  }

  setKnown(prefix, ids) {
    this.knownIds[prefix] = Array.from(ids);
    const n = this.names[prefix];
    if (n) {
      const keep = {};
      for (const id of Object.keys(n)) if (ids.has(id)) keep[id] = n[id];
      this.names[prefix] = keep;
    }
    this.save();
  }

  name(prefix, id) {
    return (this.names[prefix] || {})[id] || null;
  }

  nameAll(prefix, add) {
    const old = this.names[prefix] || {};
    if (Object.keys(add).every(id => old[id] === add[id])) return;
    this.names[prefix] = Object.assign({}, old, add);
    this.save();
  }

  save() {
    store("lists", {
      watchlist: this.watchlist, hidden: this.hidden, known: this.knownIds, names: this.names,
      changed: this.changed, unsentList: Array.from(this.unsentListKeys), unsentHidden: Array.from(this.unsentHiddenKeys),
    });
  }
}
