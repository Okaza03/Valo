// A movie's or series' page: artwork, details, play buttons and My list; for
// series the seasons and their episodes; then cast and crew, "You might also
// like", file details and critics. A title from the addons that isn't on the
// server has a Request button instead (apps/androidtv ui/Details.kt, Remote.kt).
import { h, button, card, scroller, metaLine, art, logo, fmtRuntime, seasonLabel, epCode, dateLong, panel, rowTitle, ago } from "../dom.js";
import { cardRow, cardHeight } from "../rows.js";
import { Page, menu, posterRow } from "../ui.js";
import { inProgress, isWatched, fraction } from "../model.js";
import { isRemote } from "../discover.js";
import { prefs } from "../store.js";
import { makers, people, remoteRows, titleRows } from "../info.js";
import { peopleRow } from "./people.js";

/** The play button's label while an admin moves a title's files. */
const MOVING_LABEL = "Unavailable — being moved";

export function detailsScreen(model, s) {
  const media = u => model.client.media(u);
  const d = model.discover;
  let season = null;
  let shownEp = null;
  // what the server's details are missing, from the addons; cast photos
  const opened = d.find(model.library, s.itemId);
  if (opened) d.wantItem(opened);

  function build() {
    const lib = model.library;
    const item = d.find(lib, s.itemId);
    if (!item) return h("div", { class: "layer center muted" }, "This title is no longer on the server.");
    const series = item.kind === "series", remote = isRemote(item);
    const next = series && !remote ? model.nextUp(item) : null;
    // start on the season of the episode that's up next
    if (season == null && item.seasons.length) {
      season = Math.max(0, next ? item.seasons.indexOf(next.season) : item.seasons.findIndex(x => x.number > 0));
    }
    const sections = [];

    // ---- the top: title, details, buttons
    const actions = [];
    const play = (episodeId, fromStart) => model.push({ name: "player", itemId: item.id, episodeId, fromStart });
    if (remote) actions.push(requestRow(item));
    else if (item.unavailable) {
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
    if (!remote) actions.push(button("list", model.onList(item.id) ? "✓ My list" : "+ My list", () => model.toggleList(item.id)));
    if (!series && !remote) {
      const e = model.entry(item.id);
      const status = e && isWatched(e) ? "Watched"
        : e && inProgress(e) ? "Ready to stream · " + Math.round(fraction(e) * 100) + "% watched" : "Ready to stream";
      actions.push(h("span", { class: "status" }, "●  " + status));
    }
    const by = makers(item), on = remote && d.streamingOn(item.id);
    sections.push(h("section", { class: "details-top" },
      h("div", { class: "kicker mono" }, [series ? "Series" : "Movie"].concat(item.genres.slice(0, 3)).join("  ·  ")),
      item.logo ? logo(item.logo, media, item.title) : h("h1", null, item.title),
      on ? h("div", { class: "teal", style: "margin-top:8rem;font-size:15rem" }, "Streaming on " + on) : null,
      h("div", { class: "meta" }, metaLine(item)),
      h("div", { class: "overview clamp" }, item.overview),
      by.length ? h("div", { class: "credit makers" }, series ? "Created by" : "Director",
        by.map((n, i) => h("div", { k: "maker/" + i, class: "link", onclick: () => model.push({ name: "person", person: n }) }, n))) : null,
      credits(item).map(c => h("div", { class: "credit one" }, c[0] + "  " + c[1])),
      h("div", { class: "actions" }, actions),
      remote && d.sendError ? h("div", { class: "error" }, "Couldn't send the request: " + d.sendError) : null));

    if (remote && item.cast.length) sections.push(h("section", null, rowTitle("Top billed"), peopleRow(model, "cast", people(item).filter(p => p.role !== "Director" && p.role !== "Creator").slice(0, 15))));

    // ---- seasons and episodes
    if (series && item.seasons.length) {
      if (item.seasons.length > 1) {
        sections.push(h("section", null, scroller("hscroll", { "data-sk": "seasons", "data-row": "1" },
          item.seasons.map((x, i) => {
            const b = button("season/" + i, seasonLabel(x), () => { season = i; shownEp = null; page.update(); }, { selected: i === season });
            b.style.marginRight = "8rem";
            return b;
          }))));
      }
      const sn = item.seasons[season] || item.seasons[0];
      const info = h("div", { class: "ep-info" + (!remote || sn.episodes.some(ep => ep.overview) ? " kept" : "") });
      // coming down from the play button lands on the episode it plays
      const start = next ? sn.episodes.indexOf(next.episode) : -1;
      const showEp = ep => {
        if (!ep) return;
        shownEp = ep;
        while (info.firstChild) info.removeChild(info.firstChild);
        const meta = [epCode(sn, ep.number, true) + " of " + sn.episodes.length];
        if (ep.duration > 0) meta.push(fmtRuntime(ep.duration));
        if (ep.aired) meta.push("Aired " + dateLong(ep.aired));
        if (ep.score != null) meta.push("★ " + Number(ep.score).toFixed(1));
        if (ep.file && ep.file.quality) meta.push(ep.file.quality);
        // the addon's episodes can't be played, only read about
        if (remote && !ep.overview) return;
        info.appendChild(h("div", { class: "m" }, meta.join("  ·  ")));
        info.appendChild(h("div", { class: "t one" }, ep.title || "Episode " + ep.number));
        if (ep.overview) info.appendChild(h("div", { class: "o clamp" }, ep.overview));
      };
      sections.push(h("section", null,
        h("div", { class: "row-title mono" }, seasonLabel(sn), h("span", { class: "count" }, String(sn.episodes.length))),
        cardRow({ "data-sk": "eps/" + season + (next ? "/" + next.episode.id : "") }, sn.episodes.map(ep => ({ k: "ep/" + ep.id, make: () => {
          const e = model.entry(ep.id);
          const sub = ["E" + ep.number];
          if (ep.duration > 0) sub.push(fmtRuntime(ep.duration));
          if (remote && ep.aired) sub.push(dateLong(ep.aired));
          if (e && isWatched(e)) sub.push("Watched");
          const el = card("ep/" + ep.id, media, {
            title: ep.title || "Episode " + ep.number, sub: sub.join(" · "), art: ep.still || item.backdrop,
            width: 280, ratio: 9 / 16, progress: e ? (isWatched(e) ? 1 : fraction(e)) : null,
            onclick: () => { if (!remote) play(ep.id, false); },
          });
          el.addEventListener("focus", () => showEp(ep));
          // hold OK to play from the beginning
          if (!remote) el.hold = () => menu([
            { text: "Play from the beginning", onclick: () => play(ep.id, true) },
          ], el, el);
          return el;
        } })), { width: 280, height: cardHeight(280, 9 / 16), start }),
        info));
      // always one of them, in a space that's kept: the page would jump as focus got here
      showEp(shownEp && sn.episodes.indexOf(shownEp) >= 0 ? shownEp : sn.episodes[start] || sn.episodes[0]);
    }

    // ---- cast and crew, and "You might also like"
    const cast = remote ? [] : people(item);
    if (cast.length) sections.push(h("section", null, rowTitle(series ? "Series cast & creators" : "Cast & crew"), peopleRow(model, "cast", cast)));
    const similar = model.similar(lib, item, series ? 20 : 10);
    if (similar.length) {
      sections.push(h("section", null, rowTitle(remote ? "On the server: like this, ready to watch" : "You might also like"), posterRow(model, "similar", similar)));
    }

    // ---- the facts, and critics
    const rows = remote ? remoteRows(item) : titleRows(item);
    const quotes = item.reviews.filter(r => r && r.quote).slice(0, 3);
    if (rows.length || quotes.length) {
      sections.push(h("section", { class: "panels" },
        rows.length ? panel("info", series || remote ? "Info" : "File · Metadata", rows) : null,
        quotes.length ? panel("critics", "From critics", null, quotes.map(r => h("div", null,
          h("div", { class: "quote clamp" }, "“" + r.quote + "”"),
          h("div", { class: "muted", style: "font-size:13rem" }, "— " + [r.source, r.score].filter(Boolean).join(" · "))))) : null));
    }

    const bd = !prefs.potato && (item.backdrop || item.poster);
    return h("div", { class: "layer" },
      bd ? h("div", { class: "backdrop" }, art(bd, media, 640)) : null,
      scroller("vscroll rows details", { "data-sk": "details", "data-top": "24" }, sections));
  }

  /** "Not on the server" and Request, or how the request is doing. */
  function requestRow(item) {
    const req = d.requestFor(item), failed = d.requests && d.requests.error;
    const status = !req ? null : { approved: ["teal", "approved, on its way"], available: ["ok", "now available"], denied: ["red", "denied"] }[req.status]
      || ["gold", "waiting for the admin"];
    const ask = !req && model.client.token && !failed;
    // the same focus key either way: Request turns into Back once it's sent
    return [
      ask ? button("play", d.sending ? "Requesting…" : "Request", () => d.request(item), { primary: true }) : button("play", "Back", () => model.back()),
      h("div", { class: status ? status[0] : "muted", style: "font-size:14rem" }, "●  " + (!req ? "Not on the server"
        : "Requested" + (req.requested_by ? " by " + req.requested_by : "") + (req.created ? " " + ago(req.created) : "") + " · " + status[1])),
      req && req.note ? h("div", { class: "muted", style: "font-size:14rem" }, "“" + req.note + "”") : null,
      !req && failed ? h("div", { class: "muted", style: "font-size:14rem" }, failed) : null];
  }

  const page = new Page(build, () => {
    // the page opens on the play button, else the first episode
    return document.querySelector('#app [data-k="play"]') ? "play" : "list";
  });
  return page;
}

/** Starring and network lines under the overview. */
function credits(item) {
  const out = [];
  const cast = item.cast.slice(0, 5).map(c => c.name).filter(Boolean);
  if (cast.length) out.push(["Starring", cast.join(", ")]);
  if (item.network) out.push(["Network", item.network]);
  return out;
}
