// "Who's watching?": a tile per profile, and the PIN of a locked one
// (apps/androidtv ui/Profiles.kt). Manage profiles adds and changes them.
import { h, button } from "../dom.js";
import { Page, field } from "../ui.js";
import { prefs } from "../store.js";

/** A profile tile's color, by its place in the list (the desktop's). */
const COLORS = ["#4a7cf7", "#e58e26", "#2ea06a", "#d63c5a", "#915cd6"];

/** The age limits on offer for a kids profile, and the one it starts on. */
const AGES = [3, 7, 10, 12, 13, 15, 16, 18], DEFAULT_AGE = 7;

/** "Kids · 7  ·  PIN" under a tile; empty for a plain profile. */
function tags(p) {
  const out = [];
  if (p.kid) out.push(p.maxAge != null ? "Kids · " + p.maxAge : "Kids");
  if (p.locked) out.push("PIN");
  return out.join("  ·  ");
}

export function profilesScreen(model, s) {
  // the profile whose PIN is being entered, the digits so far, and what went wrong
  let locked = null;
  let pin = "";
  let pinError = null;
  // changing profiles: the tiles edit, and the profile being added or edited
  let manage = false;
  let draft = null;

  const edit = p => {
    draft = p ? { id: p.id, main: p.main, name: p.name, kid: p.kid, age: AGES.indexOf(p.maxAge) >= 0 ? p.maxAge : DEFAULT_AGE, locked: p.locked }
      : { id: null, main: false, name: "", kid: false, age: DEFAULT_AGE, locked: false };
    Object.assign(draft, { pin: "", removePin: false, confirm: false, error: null });
    page.focusOn("name");
  };

  const leaveEdit = () => {
    const k = draft.id ? "p/" + draft.id : "add";
    draft = null;
    page.focusOn(k);
  };

  const saved = error => {
    draft.error = error;
    if (error) page.focusOn("save");
    else leaveEdit();
  };

  function editPanel() {
    const d = draft, ok = d.name.trim() && (!d.pin || d.pin.length === 4) && !model.busy;
    const set = (k, v) => { Object.assign(d, k); page.focusOn(v); };
    return h("div", { class: "layer center" }, h("div", { class: "panel" },
      h("h1", { style: "margin-bottom:24rem" }, d.id ? "Edit profile" : "Add profile"),
      field("name", () => d.name, v => { d.name = v.slice(0, 32); }, { label: "Name", onDone: () => page.focusOn("kid") }),
      h("div", { class: "gap" }),
      button("kid", d.kid ? "Kids profile: on" : "Kids profile: off", () => set({ kid: !d.kid }, "kid"), { selected: d.kid }),
      d.kid ? [h("div", { class: "field-label mono", style: "margin:14rem 0 8rem" }, "Only titles rated for this age or younger"),
        h("div", { class: "btns ages" }, AGES.map(a => button("age" + a, String(a), () => set({ age: a }, "age" + a), { selected: d.age === a })))] : null,
      h("div", { class: "gap" }),
      field("pin", () => d.pin, v => { d.pin = v.replace(/\D/g, "").slice(0, 4); d.removePin = false; },
        { label: d.locked ? "New PIN (leave empty to keep it)" : "PIN (optional, 4 digits)", password: true, onDone: () => page.focusOn("save") }),
      d.locked ? [h("div", { class: "gap" }), button("unpin", d.removePin ? "The PIN will be removed" : "Remove the PIN",
        () => set({ removePin: !d.removePin, pin: "" }, "unpin"), { selected: d.removePin })] : null,
      h("div", { class: "gap-lg" }),
      h("div", { class: "btns" },
        button("save", model.busy ? "Saving…" : "Save", () => { model.saveProfile(d.id, { name: d.name, maxAge: d.kid ? d.age : null, pin: d.pin, removePin: d.removePin }, saved); },
          { primary: true, disabled: !ok }),
        button("cancel", "Cancel", leaveEdit),
        d.id && !d.main ? button("delete", d.confirm ? "Really delete?" : "Delete profile", () => {
          if (d.confirm) model.saveProfile(d.id, null, saved);
          else set({ confirm: true }, "delete");
        }) : null),
      d.confirm ? h("div", { class: "muted", style: "margin-top:12rem;font-size:14rem" }, "Their progress and My list go with it, and devices on this profile are signed out.") : null,
      d.error ? h("div", { class: "error" }, d.error) : null));
  }

  const askPin = (p, msg) => {
    locked = p;
    pin = "";
    pinError = msg || null;
    page.focusOn("d1");
  };

  /** Off the PIN pad, back on the profile's tile. */
  const leavePin = () => {
    const id = locked.id;
    locked = null;
    page.focusOn("p/" + id);
  };

  const digit = d => {
    if (!locked || model.busy || pin.length >= 4) return;
    pin += d;
    pinError = null;
    if (pin.length === 4) {
      const p = locked;
      model.pickProfile(p, pin, msg => askPin(p, msg));
    }
    page.update();
  };

  function grid() {
    const list = model.profiles;
    const body = [];
    if (!list) {
      body.push(h("div", { class: "muted", style: "margin:40rem 0;font-size:16rem;height:20rem" }, model.busy ? "Loading profiles…" : ""));
    } else {
      body.push(h("div", { class: "tiles" }, list.profiles.map((p, i) => {
        const t = manage ? "Edit" : tags(p);
        return h("div", {
          k: "p/" + p.id, class: "tile",
          onclick: () => {
            if (manage) edit(p);
            else if (p.locked && p.id !== list.current) askPin(p, null);
            else model.pickProfile(p, null, msg => askPin(p, msg));
          },
        },
        h("div", { class: "sq", style: "background:" + COLORS[i % COLORS.length] }, p.name.charAt(0).toUpperCase() || "?"),
        h("div", { class: "nm one" }, p.name),
        t ? h("div", { class: "tags mono" + (p.kid && !manage ? " kids" : "") }, t) : null);
      }), manage && list.profiles.length < list.max ? h("div", { k: "add", class: "tile", onclick: () => edit(null) },
        h("div", { class: "sq add" }, "+"), h("div", { class: "nm one" }, "Add profile")) : null));
      if (manage) {
        body.push(h("div", { class: "muted", style: "width:560rem;margin:-10rem auto 30rem;font-size:14rem" }, "Up to " + list.max
          + " profiles, each with its own progress and My list. A kids profile only sees titles rated for its age; a PIN keeps others out of a profile."));
      }
    }
    return h("div", { class: "layer center" }, h("div", { class: "profiles" },
      h("h1", null, manage ? "Manage profiles" : "Who's watching?"),
      h("div", { class: "mono muted", style: "font-size:12rem;margin-top:8rem" }, prefs.user || ""),
      body,
      h("div", { class: "btns" },
        !list && s.error ? button("retry", "Try again", () => model.chooseProfile()) : null,
        list && list.canManage ? button("manage", manage ? "Done" : "Manage profiles", () => { manage = !manage; page.focusOn(manage ? "p/" + list.profiles[0].id : "manage"); }, { primary: manage }) : null,
        button("signout", "Sign out", () => model.signOut())),
      s.error ? h("div", { class: "error" }, s.error) : null));
  }

  function pinPanel() {
    const boxes = [0, 1, 2, 3].map(i => h("div", { class: i === pin.length ? "on" : "" }, i < pin.length ? "•" : ""));
    const key = d => button("d" + d, String(d), () => digit(String(d)));
    return h("div", { class: "layer center" }, h("div", { class: "profiles" },
      h("h1", { style: "font-size:32rem" }, "Profile lock"),
      h("div", { class: "muted", style: "margin-top:8rem" }, "Enter the PIN for " + locked.name + "."),
      h("div", { class: "pin" }, boxes),
      h("div", { class: "keypad" },
        [1, 2, 3, 4, 5, 6, 7, 8, 9].map(key),
        button("del", "⌫", () => { pin = pin.slice(0, -1); page.update(); }),
        key(0),
        button("back", "Back", () => leavePin())),
      model.busy ? h("div", { class: "muted", style: "margin-top:16rem" }, "Opening…") : null,
      pinError ? h("div", { class: "error" }, pinError) : null));
  }

  const page = new Page(() => (locked ? pinPanel() : draft ? editPanel() : grid()), () => {
    if (locked) return "d1";
    if (draft) return "name";
    const list = model.profiles;
    return list && list.profiles.length ? "p/" + list.profiles[0].id : "retry";
  });

  page.onKey = e => {
    // the remote's number keys type the PIN
    if (locked && e.keyCode >= 48 && e.keyCode <= 57) {
      digit(String(e.keyCode - 48));
      return true;
    }
    return false;
  };

  // Back leaves the PIN before the screen
  page.back = () => {
    if (locked) leavePin();
    else if (draft) leaveEdit();
    else if (manage) {
      manage = false;
      page.focusOn("manage");
    } else return false;
    return true;
  };
  return page;
}
