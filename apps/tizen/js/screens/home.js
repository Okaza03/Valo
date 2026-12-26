// The home page: the focused title's artwork and details on top, rows of
// titles below, in the order the server's admin picked. Hold OK on a card
// for its menu (apps/androidtv ui/Home.kt).
import { h, card, metaLine, art, logo, scroller, moving } from "../dom.js";
import { cardRow, cardHeight } from "../rows.js";
import { Page, topBar, menu } from "../ui.js";
import { focused, scrollNow } from "../focus.js";

/** Focus stays on a card this long before the page's top shows its title. */
const HERO_REST_MS = 250;

export function homeScreen(model) {
  let focusedItem = null;
  const media = u => model.client.media(u);

  // the hero and backdrop follow focus without redrawing the rows, once focus
  // rests on a title: a backdrop can be 4K, too much to load for each card passed
  let hero, backdrop, resting;
  function heroSoon(item) {
    clearTimeout(resting);
    resting = setTimeout(() => showHero(item), HERO_REST_MS);
  }
  function showHero(item) {
    if (!hero || item === focusedItem) return;
    focusedItem = item;
    while (hero.firstChild) hero.removeChild(hero.firstChild);
    while (backdrop.firstChild) backdrop.removeChild(backdrop.firstChild);
    if (!item) return;
    const bd = item.backdrop || item.poster;
    if (bd) [].concat(art(bd, media, 640)).forEach(n => backdrop.appendChild(n));
    hero.appendChild(item.logo
      ? logo(item.logo, media, item.title)
      : h("h1", { class: "clamp" }, item.title));
    hero.appendChild(h("div", { class: "meta" }, metaLine(item)));
    hero.appendChild(h("div", { class: "overview clamp" }, item.overview));
  }

  // what the page was last drawn from: coming back to it, or a sync that
  // changed nothing here, needn't make hundreds of cards again
  let rows = [], drawn = null;
  function same() {
    rows = model.homeRows(model.library);
    const now = {
      library: model.library, moving: moving.art,
      rest: JSON.stringify([model.shownName, model.client.name, rows], (k, v) => (k === "item" ? undefined : v)),
    };
    const is = !!drawn && drawn.library === now.library && drawn.moving === now.moving && drawn.rest === now.rest;
    drawn = now;
    return is;
  }

  function build() {
    clearTimeout(resting);
    hero = h("div", { class: "hero" });
    backdrop = h("div", { class: "backdrop" });
    const keep = focusedItem;
    focusedItem = null;
    const list = scroller("vscroll rows", { "data-sk": "home", style: "flex:1" }, [
      rows.length ? null : h("div", { class: "muted", style: "margin:0 var(--edge);font-size:18rem" }, "No movies or series were found on this server."),
      rows.map(row => h("section", null,
        h("div", { class: "row-title mono" }, row.title),
        titleRow(row)))]);
    const tree = h("div", { class: "layer", style: "display:flex;flex-direction:column" },
      backdrop, topBar(model, "home"), hero, list);
    showHero(keep || (rows[0] && rows[0].cards[0] ? rows[0].cards[0].item : null));
    return tree;
  }

  function titleRow(row) {
    const width = row.wide ? 200 : 112, ratio = row.wide ? 9 / 16 : 1.5;
    return cardRow({ "data-sk": "row/" + row.title }, row.cards.map(c => ({
      k: c.key,
      make: () => {
        const el = card(c.key, media, {
          title: c.title, sub: c.sub, art: c.art, progress: c.progress, watched: c.watched,
          width, ratio, plays: row.wide, onclick: () => model.push(c.open),
        });
        el.addEventListener("focus", () => heroSoon(c.item));
        el.hold = () => menu(cardMenu(c), el, el);
        return el;
      },
    })), { width, height: cardHeight(width, ratio) });
  }

  function cardMenu(c) {
    if (c.removable) {
      return [
        { text: "Remove from Continue watching", onclick: () => model.hide(c.item.id) },
        { text: "Open " + c.item.title, onclick: () => model.push({ name: "details", itemId: c.item.id }) },
      ];
    }
    return [listItem(model, c.item)];
  }

  const page = new Page(build, () => {
    return rows.length && rows[0].cards.length ? rows[0].cards[0].key : "bar/home";
  }, same);
  // opened before focus had rested: nothing more to load for this page now
  const hidden = page.hidden;
  page.hidden = () => {
    clearTimeout(resting);
    hidden.call(page);
  };
  page.destroy = () => clearTimeout(resting);
  // Continue watching shows up once progress arrives (or after watching
  // something). Focus stays on the row you were on, which puts the new row
  // out of view above it: the list goes back to the top to show it, as on Android.
  let firstRow = null;
  page.afterFocus = () => {
    const t = page.el.querySelector(".rows .row-title");
    const now = t ? t.textContent : null;
    const appeared = now === "Continue watching" && firstRow !== null && firstRow !== now;
    firstRow = now;
    if (!appeared) return;
    const list = page.el.querySelector(".rows");
    const second = list.firstElementChild.children[1];
    const f = focused();
    if (f && second && second.contains(f)) scrollNow(list, "y", 0);
  };
  return page;
}

/** "Add to My list" or "Remove from My list". */
export function listItem(model, i) {
  return { text: model.onList(i.id) ? "Remove from My list" : "Add to My list", onclick: () => model.toggleList(i.id) };
}
