// Checks for the parts that work without a TV: node apps/tizen/tests/check.mjs
import assert from "node:assert";

globalThis.window = globalThis;
const { parseSubs, textAt, delayText } = await import("../js/subs.js");
const { newer, seasonsLabel, summary } = await import("../js/notes.js");
const { langCode, merge } = await import("../js/discover.js");
const { gridTitles, personIn } = await import("../js/info.js");

const srt = parseSubs("\ufeff1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hi</i> &amp; bye\r\nyou\r\n\r\n2\r\n01:00:00,000 --> 01:00:01,000\r\n{\\an8}Late\r\n");
assert.deepStrictEqual(srt, [{ start: 1.5, end: 3, text: "Hi & bye\nyou" }, { start: 3600, end: 3601, text: "Late" }]);
assert.equal(textAt(srt, 2), "Hi & bye\nyou");
assert.equal(textAt(srt, 3), "");
assert.equal(parseSubs("WEBVTT\n\n00:01.000 --> 00:02.000 align:start\nHey\n")[0].start, 1);
assert.deepStrictEqual(parseSubs("[Script Info]\n[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:01.00,0:00:02.00,{\\b1}One, two\\Nthree\n"),
  [{ start: 1, end: 2, text: "One, two\nthree" }]);
assert.equal(delayText(-1500), "1.5 s earlier");

assert(newer("0.16.0", "0.15.9") && !newer("0.15.0", "0.15.0"));
assert.equal(seasonsLabel([1, 2, 3]), "Seasons 1–3");
assert.equal(summary(2, 1, 0, 0), "2 new movies and 1 new series");
assert.equal(langCode("eng"), "en");
assert.deepStrictEqual(merge([["a", "b"], ["b", "c"]].map(l => l.map(id => ({ id })))).map(i => i.id || i), ["a", "b", "c"]);

const film = (id, year, maker, status) => ({ id, year, kind: "movie", title: id, genres: ["Drama"], director: maker, creators: [], cast: [{ name: "Ann", character: id }], status });
const all = [film("a", 2001, null, "watched"), film("b", null, "Zed", "unwatched"), film("c", 1999, "Bo", "unwatched")];
const ids = g => gridTitles({ status: i => i.status }, Object.assign({ filter: "all", sort: "title", desc: false, genre: null }, g), all).items.map(i => i.id).join("");
assert.equal(ids({}), "abc");
assert.equal(ids({ sort: "year", desc: true }), "acb");
assert.equal(ids({ sort: "maker" }), "cba");
assert.equal(ids({ filter: "unwatched" }), "bc");
assert.equal(personIn({ all }, "ann").movies.length, 3);
// leaving while the TV is still on its way to the resume point keeps that point
globalThis.document = { body: { classList: { add() {}, remove() {} } } };
let prepared;
globalThis.webapis = { avplay: new Proxy({}, { get: (_, k) => k === "prepareAsync" ? f => { prepared = f; } : () => k === "getDuration" ? 100000 : 0 }) };
const { makePlayer } = await import("../js/video.js");
const quiet = new Proxy({}, { get: () => () => {} });
const film1 = await makePlayer(null, quiet);
film1.load("http://tv/film.mkv", 42);
prepared();
assert.deepStrictEqual([film1.position(), film1.duration()], [42, 100]);
// holding an arrow skips further and further; the next episode's card comes at the credits, or near the end
const { stride, endingAt } = await import("../js/screens/player.js");
assert.deepStrictEqual([0, 7, 8, 20].map(stride), [10, 10, 30, 60]);
assert(endingAt(1310, 1400, [1300, 1380]) && !endingAt(1390, 1400, [1300, 1380]));
assert(endingAt(1371, 1400, null) && !endingAt(1300, 1400, null) && !endingAt(5, 20, null) && !endingAt(0, 0, null));
console.log("ok");
