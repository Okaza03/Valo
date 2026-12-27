// The boxes that show over Home, one at a time: What's new after an update,
// a new password when an admin asks for one, and titles added to or taken
// off the server (apps/androidtv ui/WhatsNew.kt and ui/Password.kt).
import { h, button } from "./dom.js";
import { field, modal, posterCard } from "./ui.js";
import { cardRow, cardHeight } from "./rows.js";
import { summary, seasonsLabel } from "./notes.js";

/** At most this many posters; the rest are counted. */
const SHOWN = 12;

const more = n => (n > 0 ? h("div", { class: "muted" }, "And " + n + " more.") : null);

/** What's waiting to be told, once the user is on Home or a grid. */
export function showPopups(model) {
  const s = model.screen.name;
  if (!model.library || (s !== "home" && s !== "grid")) return;
  const next = () => showPopups(model);
  if (s === "home" && model.whatsNew.length) whatsNew(model, next);
  else if (s === "home" && model.askPassword) password(model, next);
  else if (model.arrivals.length || Object.keys(model.departures).length) arrivals(model);
}

function whatsNew(model, next) {
  const box = modal(620, () => [
    h("div", { class: "kicker mono" }, "Valo " + window.VALO_VERSION),
    h("h1", null, "What's new"),
    model.whatsNew.map((n, i) => h("div", { k: "note" + i, class: "note" }, h("b", null, n[0]), h("div", { class: "muted" }, n[1]))),
    h("div", { class: "btns" }, button("ok", "Got it", () => box.close(), { primary: true })),
  ], "note0", () => { model.closeWhatsNew(); next(); });
}

function arrivals(model) {
  const lib = model.library, items = model.arrivals.map(id => lib.find(id)).filter(Boolean);
  const gone = Object.keys(model.departures).map(id => model.departures[id]).sort();
  if (!items.length && !gone.length) return model.closeArrivals();
  const server = model.client.name, seasons = model.newSeasons;
  const text = summary(items.filter(i => i.kind === "movie").length, items.filter(i => i.kind === "series" && !seasons[i.id]).length,
    Object.keys(seasons).reduce((n, id) => n + seasons[id].length, 0), gone.length);
  const sub = i => (i.kind === "movie" ? (i.year ? String(i.year) : null)
    : seasons[i.id] ? "New: " + seasonsLabel(seasons[i.id])
      : [seasonsLabel(i.seasons.map(s => s.number)), i.year].filter(Boolean).join(" · "));
  const box = modal(820, () => [
    h("div", { class: "kicker mono" }, text),
    h("h1", null, (items.length ? "New on " : "Removed from ") + server),
    items.length ? h("div", { style: "margin:16rem -48rem 0" }, cardRow({ "data-sk": "new" }, items.slice(0, SHOWN).map(i => ({
      k: "new/" + i.id,
      make: () => {
        const el = posterCard(model, "new/" + i.id, i, sub(i));
        // the box goes before the title's page opens
        el.addEventListener("click", () => box.close(), true);
        return el;
      },
    })), { width: 124, height: cardHeight(124, 1.5) })) : null,
    more(items.length - SHOWN),
    gone.length && items.length ? h("b", null, "No longer on the server") : null,
    gone.slice(0, SHOWN).map(n => h("div", { class: "muted" }, n)),
    more(gone.length - SHOWN),
    h("div", { class: "btns" }, button("ok", "Close", () => box.close(), { primary: true })),
  ], "ok", () => model.closeArrivals());
}

function password(model, next) {
  const v = { current: "", fresh: "", again: "" };
  let busy = false, error = null, done = false;
  const ready = () => v.current && v.fresh && v.fresh === v.again && !busy;
  const save = async () => {
    if (!ready()) return;
    const c = model.client;
    busy = true;
    box.draw("later");
    try {
      await c.changePassword(v.current, v.fresh);
      done = true;
    } catch (e) {
      if (e.unauthorized) return model.signedOut(e.message);
      error = e.message;
    }
    busy = false;
    if (document.body.contains(box)) box.draw(done ? "ok" : "current");
  };
  const ask = (k, label) => field(k, () => v[k], t => { v[k] = t; }, {
    label, password: true,
    // the button wakes up once all three are in
    onDone: () => { error = null; box.draw(k === "current" ? "fresh" : k === "fresh" ? "again" : ready() ? "save" : "current"); },
  });
  const box = modal(560, () => (done ? [
    h("h1", null, "Password changed"),
    h("div", { class: "muted" }, "Use it the next time you sign in. Your other devices were signed out."),
    h("div", { class: "btns" }, button("ok", "Close", () => box.close(), { primary: true })),
  ] : [
    h("div", { class: "kicker mono" }, "Your account"),
    h("h1", null, "Change your password"),
    h("div", { class: "muted" }, "An admin of " + model.client.name + " asked you to pick a new password. Until you do, this shows each time you open Valo."),
    ask("current", "Current password"), ask("fresh", "New password"), ask("again", "New password again"),
    v.again && v.fresh !== v.again ? h("div", { class: "error" }, "The new passwords don't match.") : null,
    error ? h("div", { class: "error" }, error) : null,
    h("div", { class: "btns" }, button("save", busy ? "Saving…" : "Change password", save, { primary: true, disabled: !ready() }),
      button("later", "Later", () => box.close())),
  ]), "current", () => { model.askPassword = false; next(); });
}
