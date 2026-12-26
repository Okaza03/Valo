// Subtitle files (the server's and the addons'), drawn by the app so their
// timing can be moved (apps/androidtv Subs.kt).

const seconds = t => {
  const p = t.trim().replace(",", ".").split(":").map(Number);
  return p.reduce((a, b) => a * 60 + b, 0);
};

/** SRT and WebVTT: [{start, end, text}] in seconds, by start. */
function timed(s) {
  const out = [];
  for (const block of s.split(/\n[ \t]*\n/)) {
    const lines = block.split("\n");
    const at = lines.findIndex(l => l.indexOf("-->") >= 0);
    if (at < 0) continue;
    const m = /([\d:.,]+)\s*-->\s*([\d:.,]+)/.exec(lines[at]);
    if (m) out.push({ start: seconds(m[1]), end: seconds(m[2]), text: lines.slice(at + 1).join("\n") });
  }
  return out;
}

/** ASS and SSA: the words and their times; the styling is left out. */
function ass(s) {
  const out = [];
  let format = null, events = false;
  for (const line of s.split("\n")) {
    if (line[0] === "[") events = /^\[events\]/i.test(line);
    else if (events && /^format:/i.test(line)) format = line.slice(7).split(",").map(x => x.trim().toLowerCase());
    else if (events && format && /^dialogue:/i.test(line)) {
      const p = line.slice(9).split(",");
      // the text comes last and may have commas of its own
      const text = p.slice(format.length - 1).join(",");
      // a drawing, not words
      if (/\{[^}]*\\p[1-9]/.test(text)) continue;
      out.push({ start: seconds(p[format.indexOf("start")]), end: seconds(p[format.indexOf("end")]), text: text.replace(/\\[Nn]/g, "\n") });
    }
  }
  return out;
}

const ENTITY = { "&amp;": "&", "&lt;": "<", "&gt;": ">", "&nbsp;": " ", "&lrm;": "", "&rlm;": "" };

/** Tags and ASS codes out of what's shown; lines stay. */
export function plain(t) {
  return t.replace(/\{[^}]*\}/g, "").replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]*>/g, "")
    .replace(/&(amp|lt|gt|nbsp|lrm|rlm);/g, e => ENTITY[e]).trim();
}

export function parseSubs(s) {
  const t = s.replace(/^\ufeff/, "").replace(/\r\n?/g, "\n");
  const cues = /^\s*\[script info\]/i.test(t) || /\n\[events\]/i.test(t) ? ass(t) : timed(t);
  return cues.map(c => ({ start: c.start, end: c.end, text: plain(c.text) }))
    .filter(c => c.text && c.end > c.start).sort((a, b) => a.start - b.start);
}

/** The words on screen at `sec`. */
export function textAt(cues, sec) {
  return cues.filter(c => c.start <= sec && sec < c.end).map(c => c.text).join("\n");
}

/** Download and read the file at `url`. */
export async function loadSubs(url) {
  const r = await fetch(url);
  if (!r.ok) throw new Error("Can't load the subtitles: the server answered " + r.status);
  const data = await r.arrayBuffer();
  let s;
  // older files are often in the Western European encoding
  try { s = new TextDecoder("utf-8", { fatal: true }).decode(data); } catch (e) { s = new TextDecoder("windows-1252").decode(data); }
  const cues = parseSubs(s);
  if (!cues.length) throw new Error("Can't read these subtitles");
  return cues;
}

/** "On time", "0.3 s later", "1.5 s earlier" */
export function delayText(ms) {
  return ms === 0 ? "On time" : (Math.abs(ms) / 1000).toFixed(1) + " s " + (ms > 0 ? "later" : "earlier");
}
