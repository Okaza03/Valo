// The screens before the library: loading, picking a server, signing in
// (apps/androidtv ui/Connect.kt).
import { h, button } from "../dom.js";
import { Page, field } from "../ui.js";
import { prefs } from "../store.js";

export function loadingScreen(s) {
  return new Page(() => h("div", { class: "layer center" }, h("div", { class: "muted", style: "font-size:18rem" }, s.message)));
}

function panel(title, lead, body, error) {
  return h("div", { class: "layer center" }, h("div", { class: "panel" },
    h("h1", null, title),
    h("div", { class: "lead" }, lead),
    body,
    error ? h("div", { class: "error" }, error) : null));
}

export function setupScreen(model, s) {
  let address = (prefs.server || "").replace(/^http:\/\//, "");
  const go = () => { if (!model.busy) model.connect(address); };
  return new Page(() => panel("Valo", "Enter your media server's address, like 192.168.1.20:8080 or nas.local:8080.", [
    field("address", () => address, v => { address = v.trim(); }, { label: "Server address", hint: "192.168.1.20:8080", onDone: go }),
    h("div", { class: "gap-lg" }),
    button("connect", model.busy ? "Connecting…" : "Connect", go, { primary: true, disabled: model.busy }),
  ], s.error), "address");
}

export function loginScreen(model, s) {
  let user = prefs.user || "";
  let password = "";
  const go = () => { if (!model.busy) model.login(user, password); };
  return new Page(() => panel("Sign in", "to " + (model.client ? model.client.name : "the server"), [
    field("user", () => user, v => { user = v.trim(); }, { label: "Username" }),
    h("div", { class: "gap" }),
    field("password", () => password, v => { password = v; }, { label: "Password", password: true, onDone: go }),
    h("div", { class: "gap-lg" }),
    h("div", { class: "btns" },
      button("signin", model.busy ? "Signing in…" : "Sign in", go, { primary: true, disabled: model.busy }),
      button("server", "Change server", () => model.changeServer())),
  ], s.error), () => (user ? "password" : "user"));
}
