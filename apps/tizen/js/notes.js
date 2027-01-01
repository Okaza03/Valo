// The text of "What's new" (apps/androidtv ui/Notes.kt), for the Samsung app.

/** Newest last. Leave small fixes out, and admin features too. */
const NOTES = [
  ["0.15.1", [
    ["Movies and TV Shows", "Pages with every title, to filter by genre and by what you've watched, and to sort."],
    ["Search", "Finds titles on the server, and ones it doesn't have when your server's admin has added addons."],
    ["Streaming and requests", "With addons, Home has rows like Popular and Netflix, and the Streaming page shows what's on each service. Titles that aren't on the server can be requested."],
    ["Subtitles and sound", "Hold OK while watching to pick subtitles, move their timing, or pick another audio track."],
    ["Cast and more", "Details pages show the cast and crew: open anyone to see everything they've been in."],
    ["Your profile", "Profile in the top-right menu has your watching stats and the devices you're signed in on. Profiles can be added and changed under Who's watching."],
  ]],
  ["0.17.0", [
    ["Potato mode", "Makes Valo plainer and lighter, for TVs that struggle. It's a switch in Settings, in the top-right menu."],
  ]],
];

/** Whether version `a` is newer than `b` ("0.15.0"). */
export function newer(a, b) {
  const x = a.split("."), y = b.split(".");
  for (let i = 0; i < 3; i++) {
    const d = (parseInt(x[i], 10) || 0) - (parseInt(y[i], 10) || 0);
    if (d) return d > 0;
  }
  return false;
}

/** The notes for versions after `seen`, up to `version`. */
export function notesSince(seen, version) {
  return [].concat.apply([], NOTES.filter(n => newer(n[0], seen) && !newer(n[0], version)).map(n => n[1]));
}

const andList = p => (p.length < 2 ? p.join("") : p.slice(0, -1).join(", ") + " and " + p[p.length - 1]);

/** "2 new movies, 1 new series and 3 new seasons" */
export function summary(movies, series, seasons, removed) {
  const n = (k, one, many) => (k === 0 ? null : k === 1 ? "1 " + one : k + " " + many);
  return andList([n(movies, "new movie", "new movies"), n(series, "new series", "new series"),
    n(seasons, "new season", "new seasons"), n(removed, "title removed", "titles removed")].filter(Boolean));
}

/** "Season 2", "Seasons 1–3", "Seasons 1, 3 and 5", "Season 1 and Specials" */
export function seasonsLabel(nums) {
  const n = Array.from(new Set(nums)).filter(x => x > 0 && x !== 999).sort((a, b) => a - b);
  const numbered = !n.length ? null : n.length === 1 ? "Season " + n[0]
    : n[n.length - 1] - n[0] === n.length - 1 ? "Seasons " + n[0] + "–" + n[n.length - 1] : "Seasons " + andList(n.map(String));
  return andList([numbered, nums.indexOf(0) >= 0 ? "Specials" : null, nums.indexOf(999) >= 0 ? "Featurettes" : null].filter(Boolean));
}
