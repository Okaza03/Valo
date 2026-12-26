// The Movies and TV Shows grids with their filters, the Streaming page and
// search (apps/androidtv ui/Browse.kt).
import { h, scroller } from "../dom.js";
import { Page, topBar, choice, field, posterGrid, segmented } from "../ui.js";
import { fillRows } from "../rows.js";
import { focusKey, focused, topLayer } from "../focus.js";
import { gridTitles, sortChoices } from "../info.js";

/** `top`: how far down the line with focus stops, in rem. */
const layout = (model, tab, sections, top) => h("div", { class: "layer", style: "display:flex;flex-direction:column" },
  topBar(model, tab), scroller("vscroll rows", { "data-sk": tab, "data-top": String(top || 14), style: "flex:1" }, sections));

const nothing = text => h("div", { class: "mono muted nothing" }, text);

export function gridScreen(model, s) {
  const g = model.grids[s.kind];
  const set = change => { Object.assign(g, change); page.update(); };

  function build() {
    const all = s.kind === "movie" ? model.library.movies : model.library.series;
    const genres = Array.from(new Set([].concat.apply([], all.map(i => i.genres)))).sort();
    if (genres.indexOf(g.genre) < 0) g.genre = null;
    const t = gridTitles(model, g, all);
    const filters = [["all", "All", t.inGenre.length], ["started", "In progress", t.count("started")],
      ["unwatched", "Unwatched", t.count("unwatched")], ["watched", "Watched", t.count("watched")]];
    return layout(model, s.kind, [
      h("section", { class: "bar-row" }, segmented("filter", g.filter, filters, filter => set({ filter })), h("div", { style: "flex:1" }),
        choice("sort", "Sort", sortChoices(all, s.kind), v => v[0] === g.sort && v[1] === g.desc, v => set({ sort: v[0], desc: v[1] })),
        genres.length ? choice("genre", "Genre", [[null, "All genres"]].concat(genres.map(x => [x, x])), v => v === g.genre, genre => set({ genre })) : null),
      t.items.length ? posterGrid(model, "grid", t.items, g.sort === "maker" ? i => i.director || i.creators[0] || null : null) : nothing("Nothing here")], 64);
  }

  const page = new Page(build, () => {
    const first = page.el.querySelector(".rows .cards");
    return first ? first.valoRow.cards[0].k : "filter/" + g.filter;
  });
  return page;
}

export function streamingScreen(model) {
  const st = model.streaming, d = model.discover;
  const set = change => { Object.assign(st, change); page.update(); };

  function build() {
    const sources = d.sources();
    const pick = sources.indexOf(st.service) >= 0 ? st.service : sources[0];
    if (!pick) return layout(model, "streaming", [nothing(d.loading ? "Loading the catalogs" : "No catalogs yet")]);
    const ids = kind => Array.from(new Set([].concat.apply([], d.shown.filter(c => c.source === pick && c.kind === kind).map(c => c.ids))));
    const movies = ids("movie"), series = ids("series");
    if (st.kind && !(st.kind === "movie" ? movies : series).length) st.kind = null;
    const items = (st.kind === "movie" ? movies : st.kind === "series" ? series : movies.concat(series)).map(id => d.find(model.library, id)).filter(Boolean);
    return layout(model, "streaming", [
      h("section", { class: "about" },
        h("div", { class: "kicker mono" }, "Streaming"),
        h("h1", null, pick),
        h("div", { class: "muted" }, "Play what's already on your server, and request anything that isn't."),
        scroller("hscroll", { "data-sk": "services" }, segmented("service", pick, sources.map(x => [x, x]), service => set({ service }))),
        movies.length && series.length ? segmented("kind", st.kind || "all",
          [["all", "All", movies.length + series.length], ["movie", "Movies", movies.length], ["series", "TV shows", series.length]],
          k => set({ kind: k === "all" ? null : k })) : null),
      posterGrid(model, "grid", items)]);
  }

  const page = new Page(build, () => {
    const on = page.el.querySelector(".seg .selected");
    return on ? on.dataset.k : "bar/streaming";
  });
  return page;
}

export function searchScreen(model) {
  const d = model.discover;
  let results;

  function sections() {
    const q = model.query.trim();
    if (!q) return [nothing("Type a title, a genre or a year")];
    const hits = model.searchHits(model.library);
    // the addons' titles the server doesn't have, once they answer
    const found = d.results && d.results.q === q ? d.results : null;
    const more = found ? found.ids.map(id => d.remote.get(id)).filter(Boolean) : [];
    const title = (text, n, cls) => h("div", { class: "row-title mono" + (cls || "") }, text, h("span", { class: "count" }, n));
    return [
      h("section", { style: "margin-bottom:10rem" }, title("Results for “" + q + "”", String(hits.length))),
      hits.length ? posterGrid(model, "hit", hits) : nothing(more.length ? "Nothing on the server matches" : found && found.more ? "Searching…" : "Nothing matches"),
      more.length ? h("section", { style: "margin-bottom:10rem" },
        title("Not on the server", more.length + (found.more ? "…" : ""), " teal"),
        h("div", { class: "muted", style: "margin:-6rem var(--edge) 0;font-size:13rem" }, "Open one to request it.")) : null,
      posterGrid(model, "more", more, i => [i.year, i.kind === "movie" ? "Movie" : "Series"].filter(Boolean).join(" · ")),
    ];
  }

  /** The results alone: the field stays, with the TV's keyboard on it. */
  function redraw() {
    if (!page.el.parentNode) return;
    const f = focused(), k = f && results.contains(f) ? f.dataset.k : null;
    const list = scroller("vscroll rows", { "data-sk": "results", "data-top": "14", style: "position:absolute;top:0;left:0;right:0;bottom:0" }, sections());
    while (results.firstChild) results.removeChild(results.firstChild);
    results.appendChild(list);
    if (k && topLayer() === page.el) focusKey(k, "search");
    fillRows(page.el);
  }

  function search(q) {
    if (q === model.query) return;
    model.query = q;
    d.search(q, redraw);
    redraw();
  }

  function build() {
    d.search(model.query, redraw);
    results = h("div", { style: "position:relative;flex:1;overflow:hidden" });
    results.appendChild(scroller("vscroll rows", { "data-sk": "results", "data-top": "14", style: "position:absolute;top:0;left:0;right:0;bottom:0" }, sections()));
    return h("div", { class: "layer", style: "display:flex;flex-direction:column" },
      topBar(model, "search"),
      h("div", { style: "margin:14rem var(--edge) 18rem" }, field("search", () => model.query, search, { hint: "Search movies & shows", live: search })),
      results);
  }

  const page = new Page(build, "search");
  return page;
}
