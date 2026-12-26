// A movie's or series' page: artwork, details, play buttons and My list; for
// series the seasons and their episodes; then "You might also like"
// (apps/androidtv ui/Details.kt). Cast, crew and file details come later.
import { h, button, card, scroller, metaLine, art, logo, fmtRuntime, seasonLabel, epCode, dateLong } from "../dom.js";
import { cardRow, cardHeight } from "../rows.js";
import { Page, menu } from "../ui.js";
import { inProgress, isWatched, fraction } from "../model.js";
import { listItem } from "./home.js";

/** The play button's label while an admin moves a title's files. */
const MOVING_LABEL = "Unavailable — being moved";

export function detailsScreen(model, s) {
  const media = u => model.client.media(u);
  let season = null;
  let shownEp = null;

  function build() {
    const lib = model.library;
    const item = lib.find(s.itemId);
    if (!item) return h("div", { class: "layer center muted" }, "This title is no longer on the server.");
    const series = item.kind === "series";
    const next = series ? model.nextUp(item) : null;
    // start on the season of the episode that's up next
    if (season == null) season = Math.max(0, next ? item.seasons.indexOf(next.season) : 0);
    const sections = [];

    // ---- the top: title, details, buttons
    const actions = [];
    const play = (episodeId, fromStart) => model.push({ name: "player", itemId: item.id, episodeId, fromStart });
    if (item.unavailable) {
      // still focusable, so the page opens on it and says why
      actions.push(button("play", MOVING_LABEL, () => {}));
    } else if (!series) {
      const e = model.entry(item.id);
      const resume = e && inProgress(e) ? e : null;
      actions.push(button("play", resume ? "Resume  ·  " + fmtRuntime(resume.dur - resume.pos) + " left"
        : e && isWatched(e) ? "Watch Again" : "Play", () => play(null, false), { primary: true }));
      if (resume) actions.push(button("over", "Start over", () => play(null, true)));
    } else if (next) {
      const what = epCode(next.season, next.episode.number);
      actions.push(button("play", next.resume ? "Resume " + what : next.started ? "Play " + what : "Play",
        () => play(next.episode.id, false), { primary: true }));
      if (next.resume) actions.push(button("over", "Start over", () => play(next.episode.id, true)));
    }
    actions.push(button("list", model.onList(item.id) ? "✓ My list" : "+ My list", () => model.toggleList(item.id)));
    if (!series) {
      const e = model.entry(item.id);
      const status = e && isWatched(e) ? "Watched"
        : e && inProgress(e) ? "Ready to stream · " + Math.round(fraction(e) * 100) + "% watched" : "Ready to stream";
      actions.push(h("span", { class: "status" }, "●  " + status));
    }
    const makers = (item.director ? item.director.split(",") : []).concat(item.creators).map(x => x.trim()).filter(Boolean);
    sections.push(h("section", { class: "details-top" },
      h("div", { class: "kicker mono" }, [series ? "Series" : "Movie"].concat(item.genres.slice(0, 3)).join("  ·  ")),
      item.logo ? logo(item.logo, media, item.title) : h("h1", null, item.title),
      h("div", { class: "meta" }, metaLine(item)),
      h("div", { class: "overview clamp" }, item.overview),
      makers.length ? h("div", { class: "credit" }, (series ? "Created by  " : "Director  ") + unique(makers).join(", ")) : null,
      credits(item).map(c => h("div", { class: "credit one" }, c[0] + "  " + c[1])),
      h("div", { class: "actions" }, actions)));

    // ---- seasons and episodes
    if (series) {
      if (item.seasons.length > 1) {
        sections.push(h("section", null, scroller("hscroll", { "data-sk": "seasons", "data-row": "1" },
          item.seasons.map((x, i) => {
            const b = button("season/" + i, seasonLabel(x), () => { season = i; shownEp = null; page.update(); }, { selected: i === season });
            b.style.marginRight = "8rem";
            return b;
          }))));
      }
      const sn = item.seasons[season] || item.seasons[0];
      const info = h("div", { class: "ep-info" });
      const showEp = ep => {
        shownEp = ep;
        while (info.firstChild) info.removeChild(info.firstChild);
        const meta = [epCode(sn, ep.number, true) + " of " + sn.episodes.length];
        if (ep.duration > 0) meta.push(fmtRuntime(ep.duration));
        if (ep.aired) meta.push("Aired " + dateLong(ep.aired));
        if (ep.score != null) meta.push("★ " + Number(ep.score).toFixed(1));
        if (ep.file && ep.file.quality) meta.push(ep.file.quality);
        info.appendChild(h("div", { class: "m" }, meta.join("  ·  ")));
        info.appendChild(h("div", { class: "t one" }, ep.title || "Episode " + ep.number));
        if (ep.overview) info.appendChild(h("div", { class: "o clamp" }, ep.overview));
      };
      sections.push(h("section", null,
        h("div", { class: "row-title mono" }, seasonLabel(sn), h("span", { class: "count" }, String(sn.episodes.length))),
        cardRow({ "data-sk": "eps/" + season }, sn.episodes.map(ep => ({ k: "ep/" + ep.id, make: () => {
          const e = model.entry(ep.id);
          const sub = ["E" + ep.number];
          if (ep.duration > 0) sub.push(fmtRuntime(ep.duration));
          if (e && isWatched(e)) sub.push("Watched");
          const el = card("ep/" + ep.id, media, {
            title: ep.title || "Episode " + ep.number, sub: sub.join(" · "), art: ep.still || item.backdrop,
            width: 280, ratio: 9 / 16, progress: e ? (isWatched(e) ? 1 : fraction(e)) : null,
            onclick: () => play(ep.id, false),
          });
          el.addEventListener("focus", () => showEp(ep));
          // hold OK to play from the beginning
          el.hold = () => menu([
            { text: "Play from the beginning", onclick: () => play(ep.id, true) },
          ], el, el);
          return el;
        } })), { width: 280, height: cardHeight(280, 9 / 16) }),
        info));
      if (shownEp && sn.episodes.indexOf(shownEp) >= 0) showEp(shownEp);
    }

    // ---- you might also like
    const similar = model.similar(lib, item, series ? 20 : 10);
    if (similar.length) {
      sections.push(h("section", null,
        h("div", { class: "row-title mono" }, "You might also like"),
        cardRow({ "data-sk": "similar" }, similar.map(i => ({ k: "poster/" + i.id, make: () => posterCard(model, i, media) })),
          { width: 124, height: cardHeight(124, 1.5) })));
    }

    const bd = item.backdrop || item.poster;
    return h("div", { class: "layer" },
      bd ? h("div", { class: "backdrop" }, art(bd, media, 640)) : null,
      scroller("vscroll rows details", { "data-sk": "details", "data-top": "24" }, sections));
  }

  const page = new Page(build, () => {
    // the page opens on the play button, else the first episode
    return document.querySelector('#app [data-k="play"]') ? "play" : "list";
  });
  return page;
}

/** A poster that opens its title; hold OK for My list. */
export function posterCard(model, i, media) {
  const e = i.kind === "movie" ? model.entry(i.id) : null;
  const el = card("poster/" + i.id, media, {
    title: i.title, sub: i.year ? String(i.year) : null, art: i.poster, width: 124, ratio: 1.5,
    progress: e && inProgress(e) ? fraction(e) : null, watched: model.watched(i),
    onclick: () => model.push({ name: "details", itemId: i.id }),
  });
  el.hold = () => menu([listItem(model, i)], el, el);
  return el;
}

function unique(list) {
  return list.filter((x, i) => list.indexOf(x) === i);
}

/** Starring and network lines under the overview. */
function credits(item) {
  const out = [];
  const cast = item.cast.slice(0, 5).map(c => c.name).filter(Boolean);
  if (cast.length) out.push(["Starring", cast.join(", ")]);
  if (item.network) out.push(["Network", item.network]);
  return out;
}
