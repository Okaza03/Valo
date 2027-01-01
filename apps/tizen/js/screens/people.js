// Person pages (a cast member, director or creator: what the library knows
// about them, and everything they've been in from Wikidata) and the
// signed-in user's own page, with watching stats and "Your devices"
// (apps/androidtv ui/People.kt).
import { h, ago, art, button, card, colorFor, fmtRuntime, panel, personCard, round, rowTitle, scroller } from "../dom.js";
import { Page, posterGrid, posterRow, segmented } from "../ui.js";
import { cardRow, cardHeight } from "../rows.js";
import { isWatched, fraction } from "../model.js";
import { prefs } from "../store.js";
import { personIn, span, top, watchStats } from "../info.js";

const plural = (n, what) => n + " " + what + (n === 1 ? "" : "s");

/** People in a row that scrolls sideways: [{name, photo, role}]. */
export function peopleRow(model, k, people) {
  return cardRow({ "data-sk": k }, people.map((p, n) => ({
    k: k + n,
    make: () => personCard(k + n, u => model.client.media(u), p.name, p.photo, p.role, () => model.push({ name: "person", person: p.name })),
  })), { width: 120, gap: 12, height: 96 + 44 });
}

export function personScreen(model, s) {
  const d = model.discover, name = s.person;
  let filter = "all";
  d.loadFilms(name);

  function films() {
    const f = d.films.get(name.toLowerCase());
    const note = !f ? "Looking them up…" : f.error ? "Couldn't look them up: " + f.error
      : !f.credits.length ? "Wikidata doesn't list any titles for them." : null;
    const ids = note ? [] : d.credits(model.library, f), on = ids.filter(x => x[1]).length;
    const shown = ids.filter(x => filter === "all" || x[1] === (filter === "on")).map(x => d.find(model.library, x[0])).filter(Boolean);
    return [
      h("section", { class: "about" },
        h("div", { class: "kicker mono" }, "Everything they've been in"),
        h("h1", null, "Filmography"),
        note ? h("div", { class: "muted" }, note) : segmented("films", filter,
          [["all", "All", ids.length], ["on", "On the server", on], ["off", "Not on the server", ids.length - on]],
          v => { filter = v; page.update(); })),
      posterGrid(model, "film", shown)];
  }

  function build() {
    const p = personIn(model.library, name);
    const media = u => model.client.media(u);
    const known = p.movies.concat(p.shows).sort((a, b) => (b.item.score || 0) - (a.item.score || 0))[0];
    const bd = !prefs.potato && p.titles.filter(i => i.backdrop).sort((a, b) => (b.year || 0) - (a.year || 0))[0];
    const scores = p.titles.map(i => i.score).filter(x => x != null);
    const rows = [["Roles", p.roles.join(", ")], ["Movies", p.movies.length], ["TV shows", p.shows.length], ["Directed", p.directed.length],
      ["Created", p.created.length], ["Years", span(p.titles)], ["Genres", top([].concat.apply([], p.titles.map(i => i.genres)), 4).map(x => x[0]).join(", ")],
      ["Average score", scores.length && (scores.reduce((a, b) => a + b, 0) / scores.length).toFixed(1)],
      ["You've watched", p.titles.filter(i => model.status(i) === "watched").length + " of " + p.titles.length]]
      .filter(r => r[1]).map(r => [r[0], String(r[1])]);
    const sections = [h("section", { class: "person-top" },
      round(name, p.photo || d.personPhoto(name), media, 150),
      h("div", { style: "margin-left:32rem;max-width:620rem" },
        h("div", { class: "kicker mono teal" }, (p.roles.length ? p.roles : ["Person"]).join("  ·  ")),
        h("h1", null, name),
        h("div", { class: "muted", style: "margin:6rem 0 14rem" }, [plural(p.titles.length, "title") + " in your library", span(p.titles)].filter(Boolean).join("  ·  ")),
        known ? button("known", "Known for " + known.item.title + (known.character ? " as " + known.character : ""), () => model.push({ name: "details", itemId: known.item.id }), { cls: "long" })
          : button("known", "Back", () => model.back())))];
    [["Movies", p.movies], ["TV shows", p.shows], ["Directed", p.directed], ["Created", p.created]].forEach(([title, list]) => {
      if (!list.length) return;
      const as = new Map(list.map(c => [c.item, c.character]));
      sections.push(h("section", null, rowTitle(title, list.length), posterRow(model, title, list.map(c => c.item),
        i => [as.get(i) ? "as " + as.get(i) : null, i.year].filter(Boolean).join(" · ") || null)));
    });
    if (p.costars.length) {
      sections.push(h("section", null, rowTitle("Often works with"),
        peopleRow(model, "with", p.costars.map(c => ({ name: c.name, photo: c.photo, role: plural(c.n, "title") })))));
    }
    if (p.titles.length) sections.push(h("section", { class: "panels" }, panel("about", "About", rows)));
    return h("div", { class: "layer" },
      bd ? h("div", { class: "backdrop" }, art(bd.backdrop, media, 640)) : null,
      scroller("vscroll rows details", { "data-sk": "person", "data-top": "24" }, sections.concat(films())));
  }

  const page = new Page(build, "known");
  return page;
}

export function profileScreen(model) {
  const signedIn = !!model.client.token;
  if (signedIn) model.loadDevices();
  const time = s => (s > 0 ? fmtRuntime(s) : "—");

  function devices() {
    const d = model.devices;
    const note = !d ? "Loading…" : d.unsupported ? "This server doesn't list the devices you're signed in on." : d.error || (d.length ? null : "No devices.");
    return note ? h("div", { class: "muted" }, note) : d.map(x => h("div", { class: "device" },
      h("div", { style: "flex:1;min-width:0" },
        h("div", { class: "one" }, x.device || "Unknown device", x.current ? h("span", { class: "kicker mono teal", style: "margin-left:10rem" }, "This TV") : null),
        h("div", { class: "mono muted", style: "font-size:10rem" }, [x.ip, x.last_used ? "Last used " + ago(x.last_used) : null, x.created ? "Signed in " + ago(x.created) : null].filter(Boolean).join("  ·  "))),
      button("device/" + x.id, "Sign out", () => model.signOutDevice(x))));
  }

  function build() {
    const c = model.client, name = (signedIn && model.shownName) || "Guest", media = u => c.media(u);
    const w = watchStats(model, model.library), recent = w.recent.slice(0, 15);
    const max = w.genres.length ? Math.max(1, w.genres[0][1]) : 1;
    return h("div", { class: "layer", style: "background:linear-gradient(" + colorFor(name) + " -60%,var(--bg) 40%)" },
      scroller("vscroll rows details", { "data-sk": "profile", "data-top": "24" }, [
        h("section", { class: "person-top" },
          h("div", { class: "avatar", style: "width:120rem;height:120rem;font-size:62rem;flex:none" }, name.charAt(0).toUpperCase()),
          h("div", { style: "margin-left:28rem" },
            h("div", { class: "kicker mono teal" }, "Profile"),
            h("h1", null, name),
            h("div", { class: "mono muted", style: "font-size:11rem;margin:4rem 0 14rem" }, (signedIn ? "Signed in to " : "Connected to ") + c.name + "  ·  " + c.base),
            h("div", { class: "btns" },
              model.profile ? button("switch", "Switch profile", () => model.switchProfile()) : null,
              signedIn ? button("signout", "Sign out", () => model.signOut()) : null,
              button("server", "Change server", () => model.changeServer())))),
        h("section", { class: "stats" }, [[time(w.movieSecs + w.epSecs), "Time watched"], [w.moviesDone, "Movies finished"], [w.epsDone, "Episodes finished"],
          [w.showsDone, "Shows completed"], [w.inProgress, "In progress"], [w.onList, "On My list"]]
          .map(x => h("div", null, h("b", null, String(x[0])), h("div", { class: "muted" }, x[1])))),
        h("section", null, rowTitle("Recently watched", recent.length),
          recent.length ? cardRow({ "data-sk": "recent" }, recent.map(r => ({
            k: "recent/" + r.id,
            make: () => card("recent/" + r.id, media, {
              title: r.item.title, art: r.art, width: 240, ratio: 9 / 16, progress: isWatched(r.e) ? 1 : fraction(r.e),
              sub: [r.sub, isWatched(r.e) ? "Watched" : Math.round(fraction(r.e) * 100) + "%", ago(r.e.updated)].join("  ·  "),
              onclick: () => model.push({ name: "details", itemId: r.item.id }),
            }),
          })), { width: 240, height: cardHeight(240, 9 / 16) }) : h("div", { class: "muted", style: "margin:0 var(--edge)" }, "Nothing watched yet.")),
        h("section", { class: "panels" },
          w.genres.length ? panel("genres", "Favorite genres", null, w.genres.map(g => h("div", { class: "genre" },
            h("div", null, g[0], h("span", { class: "muted" }, fmtRuntime(g[1]))), h("i", { style: "width:" + (g[1] / max) * 100 + "%" })))) : null,
          panel("watching", "Watching", [["Movies", time(w.movieSecs)], ["TV shows", time(w.epSecs)], ["Started", w.started + " movies & episodes"]]
            .concat(w.shows.map(s => [s.item.title, s.done + " of " + s.of + " episodes · " + fmtRuntime(s.secs)])),
          h("div", { class: "muted", style: "font-size:12rem" }, "Counted from your watch history on this server."))),
        signedIn ? h("section", { style: "margin-left:var(--edge);margin-right:var(--edge)" }, h("div", { class: "mono", style: "font-size:13rem;margin-bottom:10rem" }, "Your devices"), devices()) : null]));
  }

  return new Page(build, () => (model.profile ? "switch" : signedIn ? "signout" : "server"));
}
