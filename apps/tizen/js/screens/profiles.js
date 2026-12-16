// "Who's watching?": a tile per profile, and the PIN of a locked one
// (apps/androidtv ui/Profiles.kt). Adding and changing profiles comes later.
import { h, button } from "../dom.js";
import { Page } from "../ui.js";
import { prefs } from "../store.js";

/** A profile tile's color, by its place in the list (the desktop's). */
const COLORS = ["#4a7cf7", "#e58e26", "#2ea06a", "#d63c5a", "#915cd6"];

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
        const t = tags(p);
        return h("div", {
          k: "p/" + p.id, class: "tile",
          onclick: () => {
            if (p.locked && p.id !== list.current) askPin(p, null);
            else model.pickProfile(p, null, msg => askPin(p, msg));
          },
        },
        h("div", { class: "sq", style: "background:" + COLORS[i % COLORS.length] }, p.name.charAt(0).toUpperCase() || "?"),
        h("div", { class: "nm one" }, p.name),
        t ? h("div", { class: "tags mono" + (p.kid ? " kids" : "") }, t) : null);
      })));
    }
    return h("div", { class: "layer center" }, h("div", { class: "profiles" },
      h("h1", null, "Who's watching?"),
      h("div", { class: "mono muted", style: "font-size:12rem;margin-top:8rem" }, prefs.user || ""),
      body,
      h("div", { class: "btns" },
        !list && s.error ? button("retry", "Try again", () => model.chooseProfile()) : null,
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

  const page = new Page(() => (locked ? pinPanel() : grid()), () => {
    if (locked) return "d1";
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
    if (!locked) return false;
    leavePin();
    return true;
  };
  return page;
}
