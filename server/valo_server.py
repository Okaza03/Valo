#!/usr/bin/env python3
"""Minimal reference media server for Valo (Python 3.9+, standard library only).

    python3 valo_server.py ~/Videos                  # open library, port 8080
    python3 valo_server.py ~/Videos --add-user user  # enable sign-in
    python3 valo_server.py /mnt/disk1 /mnt/disk2     # a library over two disks

Expected layout (anything else is ignored):

    Movies/Inception (2010)/Inception.mkv   (+ poster.jpg, fanart.jpg, info.json)
    Series/The Office/Season 1/The.Office.S01E01.Pilot.mkv   (+ poster.jpg, fanart.jpg, info.json)
    Series/The Office/Featurettes/Bloopers.mkv   (any name: a "Featurettes" season)
    Series/The Office/Season 2/Episode 3.mkv     (no SxxEyy: numbered from the folder)

Subtitles (.srt, .vtt, .ass, .ssa) go in a Subs folder in the movie's or the
series' folder (or a season folder): Subs/English.srt for a movie; for an
episode, put its code in the name (Subs/S01E01.en.srt) or use a folder named
like the video (Subs/The.Office.S01E01.Pilot/2_English.srt). Files next to the
video named after it (Inception.en.srt) work too.

info.json may set title, year, overview, genres, rating, duration, and the
details-page extras: director, creators, cast ([{"name", "character", "photo"}],
photo being a URL or an image file next to info.json), released, end_year,
network, status, budget, revenue, score, score_source, reviews. A series can add
"episodes": {"S01E01": {"title", "overview", "aired", "score"}}. A logo.png
next to the video is used as title artwork.

Give more than one folder to spread the library over several disks: each one
has its own Movies/ and Series/, a series in more than one (Season 1 on one
disk, Season 2 on another) shows up once, and the syncs compare every disk.
Valo's own files (.valo/) stay in the first folder.

With sign-in on, each user's watch progress is kept in .valo/progress.json
and served from /api/progress, their My list and what they took off Continue
watching in .valo/lists.json (/api/mylist, /api/hidden), so these follow them
between devices, and
/api/sessions lists the devices they're signed in on. Admins
(--add-user NAME --admin) get the app's Admin page through /api/admin/...:
users, a dashboard with syncs and the live log, analytics from watch
progress, requests (filled by a Discord bot, see docs/api/admin-requests.md),
editing titles (written to info.json; IMDb lookups need --omdb-key),
collections (.valo/collections.json), titles being moved between disks
(.valo/moving.json: nobody can stream them meanwhile), Stremio addons (.valo/addons.json):
their catalogs, metadata and subtitles show up for every user, and the home
page's layout (.valo/layout.json): which rows everyone sees, in what order.

A kids account (--add-user NAME --kid AGE, or from the Admin page) only sees
the movies and series whose rating ("PG", "TV-14", "12", "FSK 16") is for that
age or younger; unrated titles and addons are hidden from it, and the server
won't stream it anything else.

Every account has up to 5 profiles, like a streaming service's "Who's
watching?": the account's own ("main", which keeps what it watched before
profiles) and ones its holder adds (/api/profiles), each with its own watch
progress and My list, an optional 4-digit PIN to switch into it, and an
optional age limit, which makes it a kids profile. Each sign-in (token) is on
one profile at a time; switching doesn't sign out.
"""

import argparse
import collections
import datetime
import getpass
import glob
import hashlib
import hmac
import json
import mimetypes
import os
import re
import secrets
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, quote, unquote, urlencode, urlparse

VERSION = "1.1"
STARTED = time.time()


class Log:
    """The last lines of the server's log, for the app's live log feed."""

    def __init__(self, keep=1000):
        self.lines = collections.deque(maxlen=keep)
        self.next = 1
        self.lock = threading.Lock()

    def __call__(self, message, level="info"):
        with self.lock:
            self.lines.append(
                {"id": self.next, "time": int(time.time()), "level": level, "message": message}
            )
            self.next += 1
        print(f"[{level}] {message}", flush=True)

    def clear(self):
        """Forget every line; ids keep counting, so no app asks for the wrong ones."""
        with self.lock:
            self.lines.clear()

    def after(self, after):
        with self.lock:
            lines = [l for l in self.lines if l["id"] > after]
        return lines if after else lines[-200:]


log = Log()

VIDEO = {
    ".mp4",
    ".mkv",
    ".webm",
    ".avi",
    ".mov",
    ".m4v",
    ".flv",
    ".wmv",
    ".mpg",
    ".mpeg",
    ".ogv",
    ".ts",
    ".3gp",
}
IMAGE = (".jpg", ".jpeg", ".png", ".webp")
MOVIE_DIRS = {"movies", "films"}
SERIES_DIRS = {"series", "tv", "tv shows", "shows"}
# the season a show's Featurettes folder becomes: after every real season
FEATURETTES = 999
EPISODE = re.compile(
    r"(?i)(?:^|[^a-z0-9])s(\d{1,2})[ ._-]?e(\d{1,3})(.*)$|(?:^|\D)(\d{1,2})x(\d{2,3})(.*)$"
)
# a season folder: "Season 2", "S02", "Series 2"; "Specials" is season 0
SEASON_DIR = re.compile(r"(?i)^(?:season|series|s)[ ._-]*(\d{1,2})\b|^(specials?)$")
# an episode number in a name without SxxEyy: "Episode 3", "Ep.03", "E03", "03 - Title"
EPISODE_NO = re.compile(r"(?i)(?:^|[^a-z0-9])(?:episode|ep|e)[ ._-]*(\d{1,3})(?!\d)|^(\d{1,3})(?!\d)(?:[ ._-]|$)")
JUNK = re.compile(
    r"(?i)\b(19\d\d|20\d\d|2160p|1080p|720p|480p|4k|bluray|webrip|web-dl|hdtv|x26[45]|h26[45]|hevc)\b.*$"
)


def clean(name):
    name = re.sub(r"\[.*?\]", "", name)
    m = re.search(r"\b(19\d\d|20\d\d)\b", name[1:])
    year = int(m.group(1)) if m else None
    return re.sub(r"[._()]+", " ", name[:1] + JUNK.sub("", name[1:])).strip(" -"), year


SUB_EXTS = {".srt": "srt", ".vtt": "vtt", ".ass": "ass", ".ssa": "ssa"}
LANGUAGES = {
    "en": "English", "nb": "Norwegian", "sv": "Swedish",
    "da": "Danish", "fi": "Finnish", "is": "Icelandic", "de": "German",
    "nl": "Dutch", "fr": "French", "es": "Spanish", "pt": "Portuguese",
    "it": "Italian", "pl": "Polish", "cs": "Czech", "sk": "Slovak",
    "hu": "Hungarian", "ro": "Romanian", "bg": "Bulgarian", "el": "Greek",
    "tr": "Turkish", "ru": "Russian", "uk": "Ukrainian", "hr": "Croatian",
    "sr": "Serbian", "sl": "Slovenian", "et": "Estonian", "lv": "Latvian",
    "lt": "Lithuanian", "ar": "Arabic", "he": "Hebrew", "fa": "Persian",
    "hi": "Hindi", "th": "Thai", "vi": "Vietnamese", "id": "Indonesian",
    "ms": "Malay", "zh": "Chinese", "ja": "Japanese", "ko": "Korean",
}
# three-letter codes and other spellings seen in file names
LANGUAGE_ALIASES = {
    "eng": "en", "no": "nb", "nor": "nb", "nob": "nb", "norsk": "nb", "bokmal": "nb", "swe": "sv",
    "dan": "da", "fin": "fi", "ger": "de", "deu": "de", "dut": "nl", "nld": "nl",
    "fre": "fr", "fra": "fr", "spa": "es", "por": "pt", "ita": "it", "pol": "pl",
    "cze": "cs", "ces": "cs", "hun": "hu", "rum": "ro", "ron": "ro", "gre": "el",
    "ell": "el", "tur": "tr", "rus": "ru", "ukr": "uk", "ara": "ar", "heb": "he",
    "chi": "zh", "zho": "zh", "jpn": "ja", "kor": "ko", "brazilian": "pt",
    "chs": "zh", "cht": "zh", "simplified": "zh", "traditional": "zh",
}
LANGUAGE_NAMES = {v.lower(): k for k, v in LANGUAGES.items()}


def sub_language(stem):
    """("en", forced, sdh) from a subtitle's file name."""
    words = [w for w in re.split(r"[^a-z]+", stem.lower()) if w]
    forced = "forced" in words
    sdh = "sdh" in words or "hi" in words or "cc" in words
    for w in reversed(words):
        if w in LANGUAGE_NAMES:
            return LANGUAGE_NAMES[w], forced, sdh
        if w in LANGUAGE_ALIASES:
            return LANGUAGE_ALIASES[w], forced, sdh
    # two-letter codes only as their own part ("Movie.en.srt", "en.srt"), where
    # they can't be part of a word; "hi" is also SDH, so it never means Hindi here
    for w in reversed(words):
        if len(w) == 2 and w in LANGUAGES and w != "hi":
            return w, forced, sdh
    return "und", forced, sdh


def subs_dirs(folder):
    """The Subs folders in `folder` (any letter case)."""
    try:
        return [d for d in folder.iterdir() if d.is_dir() and d.name.lower() == "subs"]
    except OSError:
        return []


def subtitles(lib, video, places, episode=None):
    """The subtitle list for a video: files under the Subs folders in `places`
    (for an episode, only the ones naming it) and files named after the video."""
    files = []
    for folder in places:
        for d in subs_dirs(folder):
            for f in sorted(d.rglob("*")):
                if f.suffix.lower() not in SUB_EXTS or not f.is_file():
                    continue
                if episode is not None:
                    owner = f.parent.name if f.parent != d else ""
                    hit = owner == video.stem
                    for name in (f.stem, owner):
                        m = EPISODE.search(name)
                        if m:
                            got = (m.group(1), m.group(2)) if m.group(1) else (m.group(4), m.group(5))
                            hit = hit or tuple(int(x) for x in got) == episode
                    if not hit:
                        continue
                files.append(f)
    for f in sorted(video.parent.glob(glob.escape(video.stem) + ".*")):
        if f.suffix.lower() in SUB_EXTS and f.is_file() and f not in files:
            files.append(f)
    out, seen = [], collections.Counter()
    for f in files:
        rest = f.stem[len(video.stem) :] if f.stem.startswith(video.stem) else f.stem
        lang, forced, sdh = sub_language(rest)
        label = LANGUAGES.get(lang, "Unknown")
        if sdh:
            label += " (SDH)"
        elif forced:
            label += " (Forced)"
        seen[label] += 1
        if seen[label] > 1:
            label += f" {seen[label]}"
        out.append(
            {
                "id": hashlib.sha1(lib.rel(f).encode()).hexdigest()[:12],
                "language": lang,
                "label": label,
                "format": SUB_EXTS[f.suffix.lower()],
                "forced": forced,
                "sdh": sdh,
                "url": lib.url("media", f),
            }
        )
    return out



def find_art(folder, names):
    for n in names:
        for ext in IMAGE:
            if (folder / f"{n}{ext}").is_file():
                return folder / f"{n}{ext}"
    return None


QUALITY = re.compile(r"(?i)\b(2160p|4k|1440p|1080p|720p|576p|480p)\b")
EXTRAS = (
    "director",
    "creators",
    "released",
    "end_year",
    "network",
    "status",
    "budget",
    "revenue",
    "score",
    "score_source",
    "reviews",
)


def guess_episode(show, f):
    """(season, episode, rest of the name) for a file without SxxEyy in its
    name, from its season folder ("Season 2/Episode 3.mkv", "Season 1/04.mkv");
    a file right in the series' folder is season 1. None when there's no telling."""
    season = None
    for p in f.parents:
        if p == show:
            break
        m = SEASON_DIR.search(p.name)
        if m:
            season = 0 if m.group(2) else int(m.group(1))
            break
    if season is None and f.parent != show:
        return None
    if season is None:
        season = 1
    m = EPISODE_NO.search(f.stem)
    if not m:
        nums = re.findall(r"(?<![0-9])\d{1,3}(?![0-9])", re.sub(r"\b(19|20)\d\d\b", "", f.stem))
        if len(nums) != 1:
            return None
        return season, int(nums[0]), re.sub(r"\d+", "", f.stem, count=1)
    return season, int(m.group(1) or m.group(2)), f.stem[m.end():]


def file_info(lib, f):
    q = QUALITY.search(f.stem)
    return {
        "quality": q and q.group(1).lower().replace("4k", "2160p"),
        "container": f.suffix.lstrip(".").lower(),
        "size": f.stat().st_size,
        "name": f.name,
        "path": "/" + lib.rel(f.parent),
    }


def extras(lib, info, folder):
    out = {k: info[k] for k in EXTRAS if k in info}
    cast = []
    for c in info.get("cast", []):
        c = dict(c)
        photo = c.get("photo")
        if photo and "://" not in photo and (folder / photo).is_file():
            c["photo"] = lib.url("art", folder / photo)
        cast.append(c)
    if cast:
        out["cast"] = cast
    logo = find_art(folder, ["logo", "clearlogo"])
    if logo:
        out["logo"] = lib.url("art", logo)
    return out


def read_info(path):
    try:
        return json.loads(path.read_text())
    except (OSError, ValueError):
        return {}


def write_info(path, fields):
    """Merge `fields` into an info.json; a None value removes the key."""
    info = read_info(path)
    for k, v in fields.items():
        if v is None:
            info.pop(k, None)
        else:
            info[k] = v
    path.write_text(json.dumps(info, indent=2, ensure_ascii=False))


def show_folders(lib, name=None):
    """{series name: its folders}, over every disk; the folder whose info.json
    holds the series' details (else the first disk's) comes first."""
    shows = {}
    for top in lib.category(SERIES_DIRS):
        for show in sorted(d for d in top.iterdir() if d.is_dir()):
            if name is None or show.name == name:
                shows.setdefault(show.name, []).append(show)
    for folders in shows.values():
        folders.sort(key=lambda d: not (d / "info.json").is_file())
    return shows


class Library:
    def __init__(self, roots, collections=None, moving=None, data=None):
        # one folder per disk; the first one's names have no prefix, so a
        # library that grows a second disk keeps its ids
        self.roots = list(roots)
        self.moving = moving
        # the video files nobody may stream: those of titles being moved
        self.blocked = set()
        self.collections = collections
        self.skipped = []  # video files the scan couldn't place
        # episode files without SxxEyy, numbered from their folder: {file: "S01E03"}
        self.guessed = {}
        self.cache, self.stamp, self.lock = None, 0, threading.Lock()
        # the library's files as of the last sync, what the syncs compare
        # against since the cache rescans on its own every minute:
        # {"movies": {file: title id}, "series": {file: [series id, season]}}.
        # Kept in .valo/synced.json, so files added while the server was off
        # still count as new.
        self.synced_path = data and data / "synced.json"
        self.synced = None
        saved = read_info(self.synced_path) if self.synced_path else {}
        if isinstance(saved.get("movies"), dict) and isinstance(saved.get("series"), dict):
            self.synced = {"movies": saved["movies"], "series": saved["series"]}

    def rel(self, path):
        """A path's name in the library: relative to its disk, with "@1/" in
        front on the second disk, "@2/" on the third, ..."""
        hits = [(i, r) for i, r in enumerate(self.roots) if r == path or r in path.parents]
        i, root = max(hits, key=lambda h: len(h[1].parts))  # the closest one, if they nest
        rel = str(path.relative_to(root))
        return rel if i == 0 else f"@{i}/{rel}"

    def resolve(self, rel):
        """The path a library name stands for, or None outside every disk."""
        m = re.match(r"@(\d+)/(.*)", rel, re.S)
        i, rest = (int(m.group(1)), m.group(2)) if m else (0, rel)
        if i >= len(self.roots):
            return None
        root = self.roots[i]
        f = (root / rest).resolve()
        return f if root in f.parents else None

    def show(self, rel):
        """A library name for people: as it is with one disk, else the full path."""
        return rel if len(self.roots) == 1 else str(self.resolve(rel) or rel)

    def url(self, kind, path):
        return f"/{kind}/" + quote(self.rel(path))

    def get(self, fresh=False):
        with self.lock:
            if fresh or self.cache is None or time.time() - self.stamp > 60:
                self.cache, self.stamp = self.scan(), time.time()
                self.mark(self.cache)
                if self.synced is None:
                    self.save_synced(self.snapshot(self.cache))
            return self.cache

    def mark(self, data):
        """Flag the titles being moved ("unavailable", on every episode of a
        series too) and note their files, which the server won't stream."""
        blocked = set()
        for m in data["movies"]:
            m["unavailable"] = bool(self.moving and self.moving.has("movies", m["id"]))
            if m["unavailable"]:
                blocked.add(m["id"][2:])
        for sr in data["series"]:
            on = bool(self.moving and self.moving.has("series", sr["id"]))
            sr["unavailable"] = on
            for se in sr["seasons"]:
                for e in se["episodes"]:
                    e["unavailable"] = on
                    if on:
                        blocked.add(e["id"][2:])
        self.blocked = blocked

    def set_moving(self, kind, id, on):
        self.moving.set(kind, id, on)
        with self.lock:
            if self.cache is not None:
                self.mark(self.cache)

    def category(self, names):
        return [
            d
            for root in self.roots
            if root.is_dir()
            for d in sorted(root.iterdir())
            if d.is_dir() and d.name.lower() in names
        ]

    def item_files(self, kind, id):
        """(info.json path, art folder, art name prefix or None) for a library id."""
        rel = id.split(":", 1)[1] if ":" in id else id
        if kind == "movies":
            f = self.resolve(rel)
            if not f or not f.is_file():
                return None
            top = next((d for d in self.category(MOVIE_DIRS) if d in f.parents), None)
            if top is None:
                return None
            own = f.parent != top
            info = f.with_suffix(".json")
            if own and not info.exists():
                info = f.parent / "info.json"
            return info, f.parent, (None if own else f.stem)
        folders = show_folders(self, rel).get(rel)
        return (folders[0] / "info.json", folders[0], None) if folders else None

    def scan(self):
        movies, series = [], []
        self.skipped, self.guessed = [], {}
        for top in self.category(MOVIE_DIRS):
            for f in sorted(top.rglob("*")):
                if f.suffix.lower() not in VIDEO:
                    continue
                own = f.parent != top
                info = read_info(f.with_suffix(".json"))
                if own and not info:
                    info = read_info(f.parent / "info.json")
                title, year = clean(f.parent.name if own else f.stem)
                folder = f.parent
                poster = find_art(
                    folder,
                    [f.stem, f"{f.stem}-poster"]
                    + (["poster", "folder", "cover"] if own else []),
                )
                backdrop = find_art(
                    folder,
                    [f"{f.stem}-fanart"]
                    + (["fanart", "backdrop", "background"] if own else []),
                )
                thumb = find_art(
                    folder, [f"{f.stem}-thumb"] + (["thumb", "landscape"] if own else [])
                )
                movies.append(
                    {
                        "id": "m:" + self.rel(f),
                        "title": info.get("title", title),
                        "year": info.get("year", year),
                        "overview": info.get("overview", ""),
                        "genres": info.get("genres", []),
                        "rating": info.get("rating"),
                        "duration": info.get("duration"),
                        "added": int(f.stat().st_mtime),
                        "poster": poster and self.url("art", poster),
                        "backdrop": backdrop and self.url("art", backdrop),
                        "thumb": thumb and self.url("art", thumb),
                        "stream": self.url("media", f),
                        "subtitles": subtitles(self, f, [folder] if own else []),
                        "imdb_id": info.get("imdb_id"),
                        "file": file_info(self, f),
                        **(extras(self, info, folder) if own else {}),
                    }
                )
        for name, folders in sorted(show_folders(self).items()):
            home = folders[0]
            info = read_info(home / "info.json")
            eps_info = info.get("episodes", {})
            seasons = {}
            for show in folders:
                for f in sorted(show.rglob("*")):
                    if f.suffix.lower() not in VIDEO:
                        continue
                    m = EPISODE.search(f.stem)
                    if any(
                        p.name.lower() == "featurettes"
                        for p in f.parents
                        if show in p.parents
                    ):
                        # numbered in name order, titled after the file
                        s = FEATURETTES
                        e, rest = len(seasons.get(s, [])) + 1, f.stem
                    elif m:
                        s, e, rest = (
                            (m.group(1), m.group(2), m.group(3))
                            if m.group(1)
                            else (m.group(4), m.group(5), m.group(6))
                        )
                        s, e = int(s), int(e)
                    else:
                        g = guess_episode(show, f)
                        if not g:
                            self.skipped.append(self.rel(f))
                            continue
                        s, e, rest = g
                        self.guessed[self.rel(f)] = f"S{s:02d}E{e:02d}"
                    meta = eps_info.get(f"S{s:02d}E{e:02d}", {})
                    still = find_art(f.parent, [f.stem, f"{f.stem}-thumb"])
                    seasons.setdefault(s, []).append(
                        {
                            "id": "e:" + self.rel(f),
                            "number": e,
                            "title": meta.get("title")
                            or clean(rest)[0]
                            or f"Episode {e}",
                            "overview": meta.get("overview", ""),
                            "duration": meta.get("duration"),
                            "still": still and self.url("art", still),
                            "stream": self.url("media", f),
                            "subtitles": subtitles(
                                self,
                                f,
                                [show] + [p for p in f.parents if show in p.parents],
                                (s, e),
                            ),
                            "aired": meta.get("aired"),
                            "score": meta.get("score"),
                            "file": file_info(self, f),
                        }
                    )
            if not seasons:
                continue
            title, year = clean(name)

            def art(names):
                return next(filter(None, (find_art(d, names) for d in folders)), None)

            poster = art(["poster", "folder", "cover"])
            backdrop = art(["fanart", "backdrop", "background"])
            thumb = art(["thumb", "landscape"])
            newest = max(
                p.stat().st_mtime
                for d in folders
                for p in d.rglob("*")
                if p.suffix.lower() in VIDEO
            )
            series.append(
                {
                    "id": "s:" + name,
                    "title": info.get("title", title),
                    "year": info.get("year", year),
                    "overview": info.get("overview", ""),
                    "genres": info.get("genres", []),
                    "rating": info.get("rating"),
                    "added": int(newest),
                    "poster": poster and self.url("art", poster),
                    "backdrop": backdrop and self.url("art", backdrop),
                    "thumb": thumb and self.url("art", thumb),
                    "seasons": [
                        {"number": n, "episodes": sorted(eps, key=lambda e: e["number"])}
                        | ({"title": "Featurettes"} if n == FEATURETTES else {})
                        for n, eps in sorted(seasons.items())
                    ],
                    **extras(self, info, home),
                }
            )
        if self.collections:
            self.collections.apply(movies, series)
        return {"movies": movies, "series": series}

    @staticmethod
    def snapshot(data):
        """The files of a scan, as the syncs keep them (see `synced`)."""
        return {
            "movies": {m["id"][2:]: m["id"] for m in data["movies"]},
            "series": {
                e["id"][2:]: [s["id"], se["number"]]
                for s in data["series"]
                for se in s["seasons"]
                for e in se["episodes"]
            },
        }

    def save_synced(self, snap):
        self.synced = snap
        if self.synced_path:
            try:
                self.synced_path.parent.mkdir(parents=True, exist_ok=True)
                self.synced_path.write_text(json.dumps(snap, ensure_ascii=False))
            except OSError as e:
                log(f"couldn't save {self.synced_path}: {e}", "error")

    @staticmethod
    def summary(old, new, added, removed):
        """"2 new movies, 1 new series, 1 new season, 3 new episodes, 1 removed"."""
        old_series = {v[0] for v in old["series"].values()}
        old_seasons = {tuple(v) for v in old["series"].values()}
        movies = sum(1 for f in added if f in new["movies"])
        eps = [tuple(new["series"][f]) for f in added if f in new["series"]]
        series = {s for s, _ in eps if s not in old_series}
        seasons = {k for k in eps if k not in old_seasons and k[0] not in series}
        parts = []
        for n, what, many in (
            (movies, "new movie", "new movies"),
            (len(series), "new series", "new series"),
            (len(seasons), "new season", "new seasons"),
            (len(eps), "new episode", "new episodes"),
            (len(removed), "removed", "removed"),
        ):
            if n:
                parts.append(f"{n} {what if n == 1 else many}")
        return ", ".join(parts) or None

    def sync(self, what, apply=False):
        """Compare the folders with the library as of the last sync; apply for movies/series."""
        with self.lock:
            fresh = self.scan()
            self.mark(fresh)
            new = self.snapshot(fresh)
            old = self.synced or self.snapshot(self.cache or fresh)
            kinds = ["movies", "series"] if what == "folders" else [what]
            added, removed = [], []
            for k in kinds:
                added += sorted(new[k].keys() - old[k].keys())
                removed += sorted(old[k].keys() - new[k].keys())
            r = {
                "added": [self.show(p) for p in added],
                "removed": [self.show(p) for p in removed],
                "message": self.summary(old, new, added, removed),
            }
            if "series" in kinds:
                # files without SxxEyy in the name: numbered from their folder, or not placed at all
                r["unnamed"] = [
                    f"{self.show(p)}  →  {code}" for p, code in sorted(self.guessed.items())
                ] + [f"{self.show(p)}  (can't tell the episode: rename it to S01E01…)" for p in self.skipped]
            self.cache, self.stamp = fresh, time.time()
            if what == "folders" and not apply:
                return {**r, "applied": False}
            if what == "folders":
                self.save_synced(new)
            else:
                self.save_synced({**old, what: new[what]})
            return {**r, "applied": True}


class Collections:
    """collections.json: [{"id", "name", "items": [{"type": "movie"|"series", "id"}]}]."""

    def __init__(self, folder):
        self.path = folder / "collections.json"
        data = read_info(self.path)
        self.items = data if isinstance(data, list) else []
        self.lock = threading.Lock()

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps(self.items, indent=2, ensure_ascii=False))

    def find(self, id):
        return next((c for c in self.items if c["id"] == id), None)

    def apply(self, movies, series):
        by_id = {("movie", m["id"]): m for m in movies}
        by_id.update({("series", s["id"]): s for s in series})
        for c in self.items:
            for n, it in enumerate(c["items"]):
                item = by_id.get((it["type"], it["id"]))
                if item:
                    item["collection"], item["collection_index"] = c["name"], n

    @staticmethod
    def clean(req):
        name = str(req.get("name", "")).strip()
        items = [
            {"type": str(i.get("type")), "id": str(i.get("id"))}
            for i in req.get("items") or []
            if isinstance(i, dict) and i.get("type") in ("movie", "series")
        ]
        # older clients: lists of ids by kind
        items += [{"type": "movie", "id": str(i)} for i in req.get("movies") or []]
        items += [{"type": "series", "id": str(i)} for i in req.get("series") or []]
        return name, items

    def save_one(self, id, req):
        name, items = self.clean(req)
        with self.lock:
            c = self.find(id) if id else None
            if id and not c:
                return None
            if not c:
                c = {"id": secrets.token_hex(4)}
                self.items.append(c)
            if name:
                c["name"] = name
            if "items" in req or "movies" in req or "series" in req or "items" not in c:
                c["items"] = items
            # a title is in one collection at a time
            mine = {(i["type"], i["id"]) for i in c["items"]}
            for other in self.items:
                if other is not c:
                    other["items"] = [
                        i for i in other["items"] if (i["type"], i["id"]) not in mine
                    ]
            self.save()
            return c

    def delete(self, id):
        with self.lock:
            before = len(self.items)
            self.items = [c for c in self.items if c["id"] != id]
            self.save()
            return len(self.items) < before


class Requests:
    """requests.json: what people asked for, e.g. through the Discord bot."""

    STATUSES = ("pending", "approved", "available", "denied")

    def __init__(self, folder):
        self.path = folder / "requests.json"
        data = read_info(self.path)
        self.items = data if isinstance(data, list) else []
        self.lock = threading.Lock()
        self.bot_seen = None  # last time the bot called

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps(self.items, indent=2, ensure_ascii=False))

    def find(self, id):
        return next((r for r in self.items if r["id"] == id), None)

    # asked for and not answered yet, or on its way: nobody can ask again
    OPEN = ("pending", "approved")

    def open_for(self, req):
        """An open request for the same title as `req`, whoever made it."""
        imdb = req.get("imdb_id")
        title = str(req.get("title", "")).strip().lower()
        year, kind = req.get("year"), req.get("kind")
        year = year if isinstance(year, int) else None
        for r in reversed(self.items):
            if r["status"] not in self.OPEN:
                continue
            if imdb and r.get("imdb_id"):
                if r["imdb_id"] == imdb:
                    return r
            elif (
                r["title"].lower() == title
                and r.get("year") == year
                and (not kind or not r.get("kind") or r["kind"] == kind)
            ):
                return r
        return None

    @staticmethod
    def public(r):
        """Someone else's request, as a user sees it: who asked and when, not their Discord id or note."""
        return {k: v for k, v in r.items() if k not in ("requester_id", "note", "message_id", "notified")}

    def add(self, req, by=None):
        """The new request, or (False, the open one) when the title is already asked for."""
        title = str(req.get("title", "")).strip()
        if not title:
            return None
        with self.lock:
            dup = self.open_for(req)
        if dup:
            return False, dup
        now = int(time.time())
        r = {
            "id": secrets.token_hex(4),
            "title": title[:200],
            "year": req.get("year") if isinstance(req.get("year"), int) else None,
            "kind": req.get("kind") if req.get("kind") in ("movie", "series") else None,
            "imdb_id": req.get("imdb_id"),
            "poster": req.get("poster"),
            "requested_by": str(req.get("requested_by") or by or "")[:100] or None,
            "requester_id": req.get("requester_id"),
            "source": str(req.get("source") or ("app" if by else "discord")),
            # a bot that found the title already on disk files it as fulfilled
            "status": "available" if req.get("status") == "available" else "pending",
            "note": req.get("note"),
            "tmdb_id": req.get("tmdb_id"),
            "message_id": req.get("message_id"),
            "created": now,
            "updated": now,
        }
        with self.lock:
            self.items.append(r)
            self.save()
        return True, r

    def update(self, id, status, note):
        with self.lock:
            r = self.find(id)
            if r:
                r["status"], r["updated"] = status, int(time.time())
                r.pop("notified", None)  # the bot reports again for this answer
                if note is not None:
                    r["note"] = note
                self.save()
            return r

    def delete(self, id):
        with self.lock:
            before = len(self.items)
            self.items = [r for r in self.items if r["id"] != id]
            self.save()
            return len(self.items) < before


class AddonError(Exception):
    """An addon the admin can't add; the message says why."""


ADDON_RESOURCES = ("catalog", "meta", "subtitles")


def addon_manifest(url):
    """Fetch a Stremio addon's manifest.json. Catalog, metadata and subtitle
    addons are taken; the videos come from this server, so its streams
    (torrents included) never are."""
    url = url.strip()
    if url.startswith("stremio://"):
        url = "https://" + url[len("stremio://"):]
    if not url.startswith(("http://", "https://")):
        raise AddonError("paste the addon's manifest URL (https://…/manifest.json)")
    if not urlparse(url).path.endswith("/manifest.json"):
        url = url.rstrip("/") + "/manifest.json"
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "valo-server", "Accept": "application/json"})
        with urllib.request.urlopen(req, timeout=20) as r:
            m = json.loads(r.read(1 << 20))
    except (OSError, ValueError) as e:
        raise AddonError(f"couldn't load the addon's manifest: {e}")
    if not isinstance(m, dict) or not m.get("id") or not m.get("name"):
        raise AddonError("that URL isn't a Stremio addon manifest")
    hints = m.get("behaviorHints") or {}
    if hints.get("p2p"):
        raise AddonError("torrent (P2P) addons aren't allowed")
    if hints.get("configurationRequired"):
        raise AddonError("this addon has to be configured first: open its configure page and paste the URL it gives you")
    names = [r if isinstance(r, str) else (r or {}).get("name") for r in m.get("resources") or []]
    if not any(n in ADDON_RESOURCES for n in names):
        if "stream" in names:
            raise AddonError("this is a stream addon; Valo plays from this server, so it doesn't take those")
        raise AddonError("this addon has no catalogs, metadata or subtitles")
    return url, m


def addon_resources(m):
    """The resources Valo uses, each with the types and id prefixes it serves."""
    types = [t for t in m.get("types") or [] if isinstance(t, str)]
    prefixes = m.get("idPrefixes")
    out = []
    for r in m.get("resources") or []:
        r = {"name": r} if isinstance(r, str) else r
        if not isinstance(r, dict) or r.get("name") not in ADDON_RESOURCES:
            continue
        p = r.get("idPrefixes", prefixes)
        out.append(
            {
                "name": r["name"],
                "types": [t for t in r.get("types") or types if isinstance(t, str)],
                "id_prefixes": [x for x in p if isinstance(x, str)] if isinstance(p, list) else None,
            }
        )
    return out


def addon_catalogs(m):
    """Catalogs the app can show as rows: movies and series that need no search or filter."""
    out = []
    for c in m.get("catalogs") or []:
        if not isinstance(c, dict) or c.get("type") not in ("movie", "series") or not c.get("id"):
            continue
        extra = [e for e in c.get("extra") or [] if isinstance(e, dict)]
        if c.get("extraRequired") or any(e.get("isRequired") for e in extra):
            continue
        out.append({"type": c["type"], "id": str(c["id"]), "name": str(c.get("name") or c["id"])[:100]})
    return out


class Addons:
    """addons.json: Stremio addons the admin turned on (catalogs, metadata,
    subtitles), for every user."""

    def __init__(self, folder):
        self.path = folder / "addons.json"
        data = read_info(self.path)
        self.items = data if isinstance(data, list) else []
        self.lock = threading.Lock()

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps(self.items, indent=2, ensure_ascii=False))

    def add(self, url, by):
        url, m = addon_manifest(url)
        with self.lock:
            if any(a["url"] == url for a in self.items):
                raise AddonError(f"{m['name']} is already added")
            a = {
                # from the link, so turning it off and on keeps its layout rows
                "id": hashlib.sha256(url.encode()).hexdigest()[:8],
                "url": url,
                "name": str(m["name"])[:100],
                "description": str(m.get("description") or "")[:500] or None,
                "version": str(m.get("version") or "") or None,
                "logo": m.get("logo") if isinstance(m.get("logo"), str) else None,
                "types": [t for t in m.get("types") or [] if isinstance(t, str)],
                "resources": addon_resources(m),
                "catalogs": addon_catalogs(m),
                "added": int(time.time()),
                "added_by": by,
            }
            self.items.append(a)
            self.save()
        return a

    def delete(self, id):
        with self.lock:
            before = len(self.items)
            self.items = [a for a in self.items if a["id"] != id]
            self.save()
            return len(self.items) < before


class Moving:
    """moving.json: {"movies": [ids], "series": [ids]}, the titles an admin
    is moving between disks. Nobody can stream them until they're unmarked."""

    def __init__(self, folder):
        self.path = folder / "moving.json"
        data = read_info(self.path)
        self.data = {
            k: {str(i) for i in data.get(k, []) if isinstance(i, str)} if isinstance(data, dict) else set()
            for k in ("movies", "series")
        }
        self.lock = threading.Lock()

    def has(self, kind, id):
        return id in self.data[kind]

    def set(self, kind, id, on):
        with self.lock:
            (self.data[kind].add if on else self.data[kind].discard)(id)
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(json.dumps({k: sorted(v) for k, v in self.data.items()}, indent=2))


class Layout:
    """layout.json: what the admin set for everyone's home page, like which
    rows are hidden ("recent", "genre:Drama", "catalog:<addon>:movie:top")
    and the order they go in."""

    def __init__(self, folder):
        self.path = folder / "layout.json"
        data = read_info(self.path)
        self.data = {"home_hidden": [], "home_order": []}
        if isinstance(data, dict):
            self.data.update(self.clean(data))
        self.lock = threading.Lock()

    @staticmethod
    def clean(req):
        out = {}
        if isinstance(req.get("home_hidden"), list):
            keys = [str(k)[:200] for k in req["home_hidden"] if isinstance(k, str) and k]
            out["home_hidden"] = list(dict.fromkeys(keys))[:500]
        if isinstance(req.get("home_order"), list):
            keys = [str(k)[:200] for k in req["home_order"] if isinstance(k, str) and k]
            out["home_order"] = list(dict.fromkeys(keys))[:500]
        return out

    def update(self, req):
        with self.lock:
            self.data.update(self.clean(req))
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(json.dumps(self.data, indent=2, ensure_ascii=False))
            return dict(self.data)


def omdb(key, title, year, kind, imdb_id):
    """Look a title up on OMDb (IMDb's data); library-shaped fields."""
    q = {"apikey": key, "plot": "full"}
    if imdb_id:
        q["i"] = imdb_id
    else:
        q.update(t=title, type="series" if kind == "series" else "movie")
        if year:
            q["y"] = year
    url = "https://www.omdbapi.com/?" + urlencode(q)
    with urllib.request.urlopen(url, timeout=20) as r:
        d = json.load(r)
    if d.get("Response") != "True":
        raise LookupError(d.get("Error") or "not found on IMDb")
    na = lambda v: None if v in (None, "", "N/A") else v
    out = {
        "title": na(d.get("Title")),
        "overview": na(d.get("Plot")),
        "genres": [g.strip() for g in (na(d.get("Genre")) or "").split(",") if g.strip()],
        "rating": na(d.get("Rated")),
        "imdb_id": na(d.get("imdbID")),
        "poster": na(d.get("Poster")),
    }
    m = re.match(r"(\d{4})(?:\D+(\d{4}))?", d.get("Year") or "")
    if m:
        out["year"] = int(m.group(1))
        if m.group(2):
            out["end_year"] = int(m.group(2))
    if na(d.get("imdbRating")):
        out["score"], out["score_source"] = float(d["imdbRating"]), "IMDb"
    try:
        out["released"] = datetime.datetime.strptime(d.get("Released", ""), "%d %b %Y").strftime("%Y-%m-%d")
    except ValueError:
        pass
    people = lambda v: [p.strip() for p in (na(v) or "").split(",") if p.strip()]
    if kind == "series":
        out["creators"] = people(d.get("Writer"))
    else:
        out["director"] = na(d.get("Director"))
        out["cast"] = [{"name": n} for n in people(d.get("Actors"))]
    return {k: v for k, v in out.items() if v not in (None, [], "")}


def analytics(progress, lib, days):
    """Plays, hours and top titles from everyone's watch progress."""
    since = time.time() - days * 86400
    data = lib.get()
    titles = {("movie", m["id"]): (m["title"], "movie") for m in data["movies"]}
    for s in data["series"]:
        for se in s["seasons"]:
            for e in se["episodes"]:
                titles[("episode", e["id"])] = (s["title"], "series")
    per_day, top, users = {}, {}, []
    total_plays, total_hours = 0, 0.0
    for user, entries in progress.data.items():
        plays, hours, last = 0, 0.0, None
        for key, e in entries.items():
            if e["updated"] < since:
                continue
            kind, id = key.split(":", 1)
            h = min(e["position"], e["duration"] or e["position"]) / 3600
            day = datetime.date.fromtimestamp(e["updated"]).isoformat()
            d = per_day.setdefault(day, {"day": day, "plays": 0, "hours": 0.0})
            d["plays"] += 1
            d["hours"] += h
            title, tkind = titles.get((kind, id), (None, None))
            if title:
                t = top.setdefault(title, {"title": title, "kind": tkind, "plays": 0, "hours": 0.0})
                t["plays"] += 1
                t["hours"] += h
            plays, hours, last = plays + 1, hours + h, max(last or 0, e["updated"])
        if plays:
            users.append({"name": user, "plays": plays, "hours": round(hours, 1), "last_active": last})
        total_plays, total_hours = total_plays + plays, total_hours + hours
    start = datetime.date.today() - datetime.timedelta(days=days - 1)
    series = []
    for n in range(days):
        day = (start + datetime.timedelta(days=n)).isoformat()
        d = per_day.get(day, {"day": day, "plays": 0, "hours": 0.0})
        series.append({**d, "hours": round(d["hours"], 1)})
    return {
        "plays": total_plays,
        "hours": round(total_hours, 1),
        "active_users": len(users),
        "days": series,
        "top": sorted(top.values(), key=lambda t: -t["plays"])[:20],
        "users": sorted(users, key=lambda u: -u["hours"]),
    }


def user_analytics(progress, users, lib, name, days):
    """One user's watching: totals, when they watch, what and on which devices."""
    since = time.time() - days * 86400
    data = lib.get()
    titles = {("movie", m["id"]): (m, None, None) for m in data["movies"]}
    for s in data["series"]:
        for se in s["seasons"]:
            for e in se["episodes"]:
                label = f"S{se['number']:02}E{e['number']:02} · {e.get('title') or ''}".rstrip(" ·")
                titles[("episode", e["id"])] = (s, e["id"], label)
    per_day, top, genres, recent = {}, {}, {}, []
    hours_of_day, weekdays = [0] * 24, [0] * 7
    plays, hours, movies, episodes, finished, started = 0, 0.0, 0, 0, 0, 0
    for key, e in progress.data.get(name, {}).items():
        if e["updated"] < since:
            continue
        kind, id = key.split(":", 1)
        pos, dur = e["position"], e["duration"]
        h = min(pos, dur or pos) / 3600
        when = datetime.datetime.fromtimestamp(e["updated"])
        day = when.date().isoformat()
        d = per_day.setdefault(day, {"day": day, "plays": 0, "hours": 0.0})
        d["plays"] += 1
        d["hours"] += h
        hours_of_day[when.hour] += 1
        weekdays[when.weekday()] += 1
        plays, hours = plays + 1, hours + h
        done = dur > 0 and pos >= 0.90 * dur
        finished, started = finished + done, started + (not done)
        movies, episodes = movies + (kind == "movie"), episodes + (kind == "episode")
        item, ep, label = titles.get((kind, id), (None, None, None))
        if not item:
            continue
        tkind = "movie" if kind == "movie" else "series"
        t = top.setdefault(item["title"], {"title": item["title"], "kind": tkind, "id": item["id"], "plays": 0, "hours": 0.0})
        t["plays"] += 1
        t["hours"] += h
        for g in item.get("genres") or []:
            genres[g] = genres.get(g, 0.0) + h
        recent.append({
            "type": kind, "id": id, "title": item["title"], "series_id": item["id"] if ep else None,
            "episode": label, "position": pos, "duration": dur, "completed": done, "updated": e["updated"],
        })
    start = datetime.date.today() - datetime.timedelta(days=days - 1)
    series = []
    for n in range(days):
        day = (start + datetime.timedelta(days=n)).isoformat()
        d = per_day.get(day, {"day": day, "plays": 0, "hours": 0.0})
        series.append({**d, "hours": round(d["hours"], 1)})
    info = users.users.get(name, {})
    return {
        "name": name,
        "display_name": info.get("display_name"),
        "admin": bool(info.get("admin")),
        "plays": plays,
        "hours": round(hours, 1),
        "movies": movies,
        "episodes": episodes,
        "finished": finished,
        "in_progress": started,
        "last_active": progress.last_active(name),
        "days": series,
        "hours_of_day": hours_of_day,
        "weekdays": weekdays,
        "top": [{**t, "hours": round(t["hours"], 1)} for t in sorted(top.values(), key=lambda t: -t["hours"])[:20]],
        "genres": [{"name": g, "hours": round(v, 1)} for g, v in sorted(genres.items(), key=lambda g: -g[1])[:10]],
        "recent": sorted(recent, key=lambda r: -r["updated"])[:30],
        "sessions": [
            {k: v for k, v in s.items() if k not in ("id", "current")}
            for s in sorted(users.sessions(name, None), key=lambda s: -(s["last_used"] or 0))
        ],
    }


def watchers(progress, users, lib, kind, id, me):
    """Everyone but `me` who played a movie, or any episode of a series, the
    latest first; None for an unknown series. For a series, `episodes` lists
    the ids of the episodes each one watched (to 90%), `viewed` those they
    played at all, and it counts as watched once they watched every episode."""
    if kind == "movie":
        keys = [f"movie:{id}"]
    else:
        show = next((s for s in lib.get()["series"] if s["id"] == id), None)
        if not show:
            return None
        keys = [f"episode:{e['id']}" for se in show["seasons"] for e in se["episodes"]]
    done = lambda e: e["duration"] > 0 and e["position"] >= 0.90 * e["duration"]
    out = []
    for user, entries in progress.data.items():
        played = [entries[k] for k in keys if k in entries]
        if user in me or not played or user not in users.users:
            continue
        w = {
            "name": user,
            "display_name": users.users[user].get("display_name"),
            "updated": max(e["updated"] for e in played),
        }
        if kind == "movie":
            w["completed"] = done(played[0])
        else:
            seen = episodes_watched(entries, keys)
            w["completed"] = len(seen) == len(keys)
            w["episodes"] = [k.split(":", 1)[1] for k in keys if k in seen]
            w["viewed"] = [k.split(":", 1)[1] for k in keys if k in entries]
        out.append(w)
    return sorted(out, key=lambda w: -w["updated"])


def episodes_watched(entries, keys):
    """Which of a series' episode keys these progress entries count as
    watched: seen to 90% (the app saves Next Episode as watched to the end)."""
    return {
        k for k in keys
        if k in entries and entries[k]["duration"] > 0
        and entries[k]["position"] >= 0.90 * entries[k]["duration"]
    }


def viewed(progress, users, lib, me, limit=100):
    """What everyone but `me` played lately, the latest first: movies, and
    series for any of their episodes, each with who played it."""
    data = lib.get()
    owner = {f"movie:{m['id']}": ("movie", m["id"]) for m in data["movies"]}
    for s in data["series"]:
        for se in s["seasons"]:
            for e in se["episodes"]:
                owner[f"episode:{e['id']}"] = ("series", s["id"])
    done = lambda e: e["duration"] > 0 and e["position"] >= 0.90 * e["duration"]
    titles = {}
    for user, entries in progress.data.items():
        if user in me or user not in users.users:
            continue
        mine = {}
        for key, e in entries.items():
            title = owner.get(key)
            if not title:
                continue
            w = mine.setdefault(title, {
                "name": user,
                "display_name": users.users[user].get("display_name"),
                "completed": title[0] == "movie" and done(e),
                "updated": 0,
            })
            w["updated"] = max(w["updated"], e["updated"])
        for title, w in mine.items():
            titles.setdefault(title, []).append(w)
    out = [
        {"type": kind, "id": id, "updated": max(w["updated"] for w in ws),
         "watchers": sorted(ws, key=lambda w: -w["updated"])}
        for (kind, id), ws in titles.items()
    ]
    return sorted(out, key=lambda t: -t["updated"])[:limit]


def download(url, folder, name):
    """Save an image from `url` as folder/name.<ext>, replacing other formats."""
    req = urllib.request.Request(url, headers={"User-Agent": "valo-server"})
    with urllib.request.urlopen(req, timeout=30) as r:
        data = r.read(25 << 20)
        mime = r.headers.get_content_type()
    save_art(folder, name, data, mime)


def save_art(folder, name, data, mime):
    ext = {"image/png": ".png", "image/webp": ".webp"}.get(mime, ".jpg")
    for old in IMAGE:
        (folder / f"{name}{old}").unlink(missing_ok=True)
    (folder / f"{name}{ext}").write_bytes(data)


class Users:
    """users.json: {"name": {"salt": hex, "hash": hex, "admin": bool}};
    tokens.json: {"token": {"name", "device", "ip", "created", "last_used"}}."""

    def __init__(self, folder):
        self.folder = folder
        self.users = read_info(folder / "users.json")
        # older servers kept {"token": "name"}
        self.tokens = {
            t: v if isinstance(v, dict) else {"name": v}
            for t, v in read_info(folder / "tokens.json").items()
        }
        self.lock = threading.Lock()
        self.saved_at = 0

    @staticmethod
    def hash(password, salt):
        return hashlib.pbkdf2_hmac(
            "sha256", password.encode(), bytes.fromhex(salt), 200_000
        ).hex()

    @staticmethod
    def session_id(token):
        """What the app sees instead of the token."""
        return hashlib.sha256(token.encode()).hexdigest()[:16]

    def save(self, name, data):
        self.folder.mkdir(parents=True, exist_ok=True)
        path = self.folder / name
        path.write_text(json.dumps(data, indent=2))
        path.chmod(0o600)

    def add(self, name, password, admin=False, display_name=None, max_age=None):
        salt = secrets.token_hex(16)
        self.users[name] = {
            "salt": salt,
            "hash": self.hash(password, salt),
            "admin": admin,
        }
        if display_name:
            self.users[name]["display_name"] = display_name
        if max_age is not None:
            self.users[name]["max_age"] = max_age
        self.save("users.json", self.users)

    def find(self, name):
        """The stored username for `name`, ignoring case ("user" signs in as "User")."""
        if name in self.users:
            return name
        return next((n for n in self.users if n.lower() == name.lower()), None)

    def login(self, name, password, device=None, ip=None):
        name = self.find(name) or name
        u = self.users.get(name)
        if not u or not hmac.compare_digest(u["hash"], self.hash(password, u["salt"])):
            return None
        token = secrets.token_urlsafe(32)
        now = int(time.time())
        with self.lock:
            self.tokens[token] = {
                "name": name,
                "device": (str(device)[:100] if device else None),
                "ip": ip,
                "created": now,
                "last_used": now,
            }
            self.save("tokens.json", self.tokens)
        return token

    def owner(self, token, ip=None):
        """The user a token belongs to; notes that the session was used."""
        s = self.tokens.get(token)
        if not s:
            return None
        now = int(time.time())
        s["last_used"] = now
        if ip:
            s["ip"] = ip
        if now - self.saved_at > 60:  # don't write the file on every request
            with self.lock:
                self.saved_at = now
                self.save("tokens.json", self.tokens)
        return s["name"]

    def sessions(self, name, current):
        return [
            {
                "id": self.session_id(t),
                "device": s.get("device"),
                "ip": s.get("ip"),
                "created": s.get("created"),
                "last_used": s.get("last_used"),
                "current": t == current,
            }
            for t, s in list(self.tokens.items())
            if s["name"] == name
        ]

    def end_session(self, name, id):
        with self.lock:
            for t, s in list(self.tokens.items()):
                if s["name"] == name and self.session_id(t) == id:
                    del self.tokens[t]
                    self.save("tokens.json", self.tokens)
                    return True
        return False

    def is_admin(self, name):
        return bool(self.users.get(name, {}).get("admin"))

    def logout(self, token):
        with self.lock:
            if self.tokens.pop(token, None):
                self.save("tokens.json", self.tokens)

    def logout_all(self, name):
        with self.lock:
            self.tokens = {t: s for t, s in self.tokens.items() if s["name"] != name}
            self.save("tokens.json", self.tokens)

    def max_age(self, name):
        """A kids account's age: they only see titles rated for it. None for everyone else."""
        age = self.users.get(name, {}).get("max_age") if name else None
        return age if isinstance(age, int) and not isinstance(age, bool) else None

    def set_max_age(self, name, age):
        if age is None:
            self.users[name].pop("max_age", None)
        else:
            self.users[name]["max_age"] = age
        self.save("users.json", self.users)

    MAX_PROFILES = 5

    def profiles(self, name):
        """The account's profiles, its own ("main") first."""
        u = self.users.get(name, {})
        ps = [p for p in u.get("profiles") or [] if isinstance(p, dict) and p.get("id")]
        if not any(p["id"] == "main" for p in ps):
            ps.insert(0, {"id": "main"})
        return ps

    def find_profile(self, name, id):
        return next((p for p in self.profiles(name) if p["id"] == id), None)

    def profile_age(self, name, p):
        """A profile's age limit: its own, capped by a kids account's."""
        ages = [a for a in (self.max_age(name), p.get("max_age")) if isinstance(a, int) and not isinstance(a, bool)]
        return min(ages) if ages else None

    def profile_view(self, name, p):
        age = self.profile_age(name, p)
        return {
            "id": p["id"],
            "name": p.get("name") or self.users.get(name, {}).get("display_name") or name,
            "main": p["id"] == "main",
            "kid": age is not None,
            "max_age": age,
            "locked": bool(p.get("pin")),
        }

    @staticmethod
    def data_key(name, profile_id):
        """Whose progress and lists: the account's own for "main", so nothing
        watched before profiles is lost."""
        return name if profile_id == "main" else f"{name}#p:{profile_id}"

    def session_profile(self, token):
        """The profile a sign-in is on; "main" when it never picked one, or
        its profile is gone."""
        s = self.tokens.get(token)
        if not s:
            return None
        return self.find_profile(s["name"], s.get("profile") or "main") or self.find_profile(s["name"], "main")

    def select_profile(self, token, id):
        with self.lock:
            self.tokens[token]["profile"] = id
            self.save("tokens.json", self.tokens)

    def save_profiles(self, name, ps):
        self.users[name]["profiles"] = ps
        self.save("users.json", self.users)

    def pin_hash(self, pin):
        salt = secrets.token_hex(16)
        return {"salt": salt, "hash": self.hash(pin, salt)}

    def check_pin(self, p, pin):
        h = p.get("pin")
        return not h or (isinstance(pin, str) and hmac.compare_digest(h["hash"], self.hash(pin, h["salt"])))

    def drop_profile(self, name, id):
        """Delete a profile; the devices on it are signed out."""
        self.save_profiles(name, [p for p in self.profiles(name) if p["id"] != id])
        with self.lock:
            self.tokens = {
                t: s for t, s in self.tokens.items() if not (s["name"] == name and s.get("profile") == id)
            }
            self.save("tokens.json", self.tokens)

    def admins(self):
        return [n for n in self.users if self.is_admin(n)]

    def set_admin(self, name, admin):
        self.users[name]["admin"] = admin
        self.save("users.json", self.users)

    def set_password(self, name, password):
        salt = secrets.token_hex(16)
        self.users[name].update(salt=salt, hash=self.hash(password, salt))
        self.save("users.json", self.users)
        self.logout_all(name)

    def check_password(self, name, password):
        u = self.users.get(name)
        return bool(u) and hmac.compare_digest(u["hash"], self.hash(password, u["salt"]))

    def change_own_password(self, name, password, token):
        """The user's own change: other devices are signed out, this one stays,
        and an admin's "change your password" is done."""
        salt = secrets.token_hex(16)
        self.users[name].update(salt=salt, hash=self.hash(password, salt))
        self.users[name].pop("must_change_password", None)
        self.save("users.json", self.users)
        with self.lock:
            self.tokens = {t: s for t, s in self.tokens.items() if s["name"] != name or t == token}
            self.save("tokens.json", self.tokens)

    def must_change_password(self, name):
        return bool(self.users.get(name, {}).get("must_change_password"))

    def set_must_change_password(self, name, on):
        if on:
            self.users[name]["must_change_password"] = True
        else:
            self.users[name].pop("must_change_password", None)
        self.save("users.json", self.users)

    def delete(self, name):
        del self.users[name]
        self.save("users.json", self.users)
        self.logout_all(name)

    def listing(self, progress):
        sessions, used = {}, {}
        for s in list(self.tokens.values()):
            n = s["name"]
            sessions[n] = sessions.get(n, 0) + 1
            used[n] = max(used.get(n) or 0, s.get("last_used") or 0) or None
        return [
            {
                "name": n,
                "display_name": self.users[n].get("display_name"),
                "admin": self.is_admin(n),
                "kid": self.max_age(n) is not None,
                "max_age": self.max_age(n),
                "must_change_password": self.must_change_password(n),
                "profiles": len(self.profiles(n)),
                "sessions": sessions.get(n, 0),
                "last_active": max(
                    (t for t in (progress.last_active(n), used.get(n)) if t), default=None
                ),
            }
            for n in sorted(self.users, key=str.lower)
        ]


class Progress:
    """progress.json: {"user": {"movie:<id>": {"position", "duration", "updated"}}}."""

    def __init__(self, folder):
        self.path = folder / "progress.json"
        self.data = read_info(self.path)
        self.lock = threading.Lock()

    @staticmethod
    def entry(key, e):
        kind, id = key.split(":", 1)
        pos, dur = e["position"], e["duration"]
        pct = round(100 * pos / dur) if dur > 0 else 0
        return {
            "type": kind,
            "id": id,
            "position": pos,
            "duration": dur,
            "percent": min(pct, 100),
            "completed": dur > 0 and pos >= 0.90 * dur,
            "updated": e["updated"],
        }

    def last_active(self, user):
        return max((e["updated"] for e in self.data.get(user, {}).values()), default=None)

    def forget(self, user, profiles=False):
        """Drop a user's progress (with `profiles`, their profiles' too)."""
        with self.lock:
            keys = [k for k in self.data if k == user or (profiles and k.startswith(f"{user}#p:"))]
            for k in keys:
                del self.data[k]
            if keys:
                self.path.write_text(json.dumps(self.data, indent=2))

    def list(self, user):
        mine = self.data.get(user, {})
        out = [self.entry(k, e) for k, e in mine.items()]
        return sorted(out, key=lambda e: -e["updated"])

    def record(self, user, kind, id, position, duration):
        key = f"{kind}:{id}"
        with self.lock:
            e = {
                "position": position,
                "duration": duration,
                "updated": int(time.time()),
            }
            self.data.setdefault(user, {})[key] = e
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(json.dumps(self.data, indent=2))
            self.path.chmod(0o600)
        return self.entry(key, e)


class Lists:
    """lists.json: each user's My list and what they took off Continue watching.

    {"user": {"mylist": {"movie:<id>": {"on": true, "updated": T}},
              "hidden": {"series:<id>": T}}}
    Keys are the app's ("addon:movie:tt…" for an addon's title). My list keeps
    removals ("on": false), so they reach the user's other devices.
    """

    def __init__(self, folder):
        self.path = folder / "lists.json"
        self.data = read_info(self.path)
        self.lock = threading.Lock()

    @staticmethod
    def key(body):
        """The key for a POSTed {"type", "id"} or {"type", "addon_id"}; None if it's not one."""
        kind = body.get("type")
        if kind not in ("movie", "series"):
            return None
        if body.get("addon_id") not in (None, ""):
            return f"addon:{kind}:{body['addon_id']}"
        if body.get("id") in (None, "") or isinstance(body["id"], (bool, list, dict)):
            return None
        return f"{kind}:{body['id']}"

    @staticmethod
    def wire(key, **rest):
        kind, id = key.split(":", 1)
        if kind == "addon":
            kind, id = id.split(":", 1)
            return {"type": kind, "addon_id": id, **rest}
        return {"type": kind, "id": id, **rest}

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps(self.data, indent=2))
        self.path.chmod(0o600)

    def forget(self, user, profiles=False):
        with self.lock:
            keys = [k for k in self.data if k == user or (profiles and k.startswith(f"{user}#p:"))]
            for k in keys:
                del self.data[k]
            if keys:
                self.save()

    def mylist(self, user):
        mine = self.data.get(user, {}).get("mylist", {})
        out = [self.wire(k, on=e["on"], updated=e["updated"]) for k, e in mine.items()]
        return sorted(out, key=lambda e: -e["updated"])

    def set_mylist(self, user, key, on):
        with self.lock:
            e = {"on": bool(on), "updated": int(time.time())}
            self.data.setdefault(user, {}).setdefault("mylist", {})[key] = e
            self.save()
        return self.wire(key, **e)

    def hidden(self, user):
        mine = self.data.get(user, {}).get("hidden", {})
        out = [self.wire(k, updated=t) for k, t in mine.items()]
        return sorted(out, key=lambda e: -e["updated"])

    def hide(self, user, key):
        with self.lock:
            t = int(time.time())
            self.data.setdefault(user, {}).setdefault("hidden", {})[key] = t
            self.save()
        return self.wire(key, updated=t)


def library_ids(lib, kind):
    data = lib.get()
    if kind == "movie":
        return {m["id"] for m in data["movies"]}
    return {
        e["id"]
        for s in data["series"]
        for season in s["seasons"]
        for e in season["episodes"]
    }


# The youngest age each rating is for; ratings that name their age ("12",
# "12A", "TV-14", "FSK 16", "16+") are read from the number.
RATING_AGES = {
    "G": 0, "U": 0, "TV-Y": 0, "TV-G": 0, "ALL": 0, "TV-Y7": 7, "TV-Y7-FV": 7,
    "PG": 8, "UC": 8, "TV-PG": 10, "PG-13": 13, "R": 17, "TV-MA": 17,
    "NC-17": 18, "X": 18, "R18": 18,
}


def rating_age(rating):
    """The age a rating is for; None when it's missing or unknown ("Not Rated")."""
    if rating is None or isinstance(rating, bool):
        return None
    r = str(rating).strip().upper()
    if r in RATING_AGES:
        return RATING_AGES[r]
    m = re.search(r"\d+", r)
    return int(m.group()) if m and int(m.group()) <= 21 else None


def parse_age(v):
    """A kids account's age from a request: None (not a kids account) or 0-21."""
    if v is None:
        return None
    if isinstance(v, bool) or not isinstance(v, (int, float, str)):
        raise ValueError
    age = int(v)
    if not 0 <= age <= 21:
        raise ValueError
    return age


def for_kid(data, age):
    """The library a kid this old sees: only titles rated for their age."""
    ok = lambda i: (a := rating_age(i.get("rating"))) is not None and a <= age
    return {**data, "movies": [m for m in data["movies"] if ok(m)],
            "series": [s for s in data["series"] if ok(s)]}


def kid_blocked(data, age):
    """The files (relative paths) a kid this old mustn't stream."""
    seen = for_kid(data, age)
    movies = {m["id"] for m in seen["movies"]}
    series = {s["id"] for s in seen["series"]}
    out = {m["id"][2:] for m in data["movies"] if m["id"] not in movies}
    out |= {
        e["id"][2:]
        for s in data["series"] if s["id"] not in series
        for se in s["seasons"] for e in se["episodes"]
    }
    return out


def parts_of(path):
    """/api/admin/a/b -> ["a", "b"]"""
    return [unquote(p) for p in path.split("/")[3:]]


def make_handler(
    lib, users, progress, name, cols, reqs, addons, layout, omdb_key=None, bot_token=None, lists=None
):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *args):
            path = urlparse(self.path).path
            # streams, artwork and the log feed itself would drown everything else
            if not path.startswith(("/media/", "/art/", "/api/admin/logs")):
                log(f"{self.address_string()} {fmt % args}")

        # The Samsung TV app (apps/tizen) is a web page served from the TV
        # itself, so the browser asks before every cross-origin request.
        # Sign-in is a bearer token, never a cookie, so any origin may ask.
        def end_headers(self):
            self.send_header("Access-Control-Allow-Origin", "*")
            super().end_headers()

        def do_OPTIONS(self):
            self.send_response(204)
            self.send_header("Access-Control-Allow-Methods", "GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type, Accept, Range")
            self.send_header("Access-Control-Max-Age", "86400")
            self.send_header("Content-Length", "0")
            self.end_headers()

        def send_json(self, obj, status=200):
            body = json.dumps(obj).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def token(self):
            h = self.headers.get("Authorization", "")
            if h.startswith("Bearer "):
                return h[7:]
            # <video> and <img> can't send the header: ?token= (desktop casting)
            # or ?access_token= (the TV app, as the Laravel server takes it)
            q = parse_qs(urlparse(self.path).query)
            return (q.get("access_token") or q.get("token") or [None])[0]

        def authorized(self):
            return not users.users or self.token() in users.tokens

        def user(self):
            """The signed-in user; None without sign-in, where progress has no owner."""
            return users.owner(self.token(), self.client_address[0])

        def profile(self):
            """(account, profile) of this sign-in; (None, None) without one."""
            user = self.user()
            if not user:
                return None, None
            return user, users.session_profile(self.token())

        def who(self):
            """(account, the key its profile's progress and lists are kept under)."""
            user, p = self.profile()
            return user, user and users.data_key(user, p["id"])

        def kid_age(self):
            """The age limit of the signed-in profile; None for everyone else."""
            user, p = self.profile()
            return users.profile_age(user, p) if user else None

        def me(self, user, token=None):
            """/api/me and /api/login: the account, and the profile it's on."""
            p = users.session_profile(token or self.token())
            age = users.profile_age(user, p)
            return {
                "name": user,
                # admin pages need an adult profile
                "admin": users.is_admin(user) and age is None,
                "kid": age is not None,
                "max_age": age,
                "must_change_password": users.must_change_password(user),
                "profile": users.profile_view(user, p),
            }

        def profiles_api(self, method, path, body):
            """/api/profiles[/<id>[/select]]: the signed-in account's profiles."""
            user, current = self.profile()
            if not user:
                return self.send_json({"error": "sign in required"}, 401)
            req = self.json_body(body) if method != "GET" else {}
            if req is None:
                return self.send_json({"error": "bad request"}, 400)
            parts = [unquote(x) for x in path.split("/")[3:] if x]
            ps = users.profiles(user)
            kid = users.profile_age(user, current) is not None
            if not parts and method == "GET":
                return self.send_json({
                    "profiles": [users.profile_view(user, p) for p in ps],
                    "current": current["id"],
                    "max": users.MAX_PROFILES,
                    # a kids profile can only pick one
                    "can_manage": not kid,
                })
            if len(parts) == 2 and parts[1] == "select" and method == "POST":
                p = users.find_profile(user, parts[0])
                if not p:
                    return self.send_json({"error": "no such profile"}, 404)
                if p["id"] != current["id"] and not users.check_pin(p, req.get("pin")):
                    time.sleep(1)  # slow down guessing
                    return self.send_json(
                        {"error": "wrong PIN" if req.get("pin") else "this profile needs its PIN", "pin_required": True},
                        403,
                    )
                users.select_profile(self.token(), p["id"])
                return self.send_json(self.me(user))
            if kid:
                return self.send_json({"error": "a kids profile can't change profiles"}, 403)

            def fields(p, req):
                """Apply name, max_age and pin from `req` to `p`; an error message, or None."""
                if "name" in req:
                    n = str(req["name"] or "").strip()[:32]
                    if not n:
                        return "a profile needs a name"
                    p["name"] = n
                if "max_age" in req:
                    try:
                        age = parse_age(req["max_age"])
                    except (ValueError, OverflowError):
                        return "max_age must be an age from 0 to 21"
                    if age is None:
                        p.pop("max_age", None)
                    else:
                        p["max_age"] = age
                if "pin" in req:
                    pin = req["pin"]
                    if pin in (None, ""):
                        p.pop("pin", None)
                    elif not (isinstance(pin, str) and re.fullmatch(r"\d{4}", pin)):
                        return "a PIN is 4 digits"
                    else:
                        p["pin"] = users.pin_hash(pin)
                return None

            def adults_left(ps):
                return any(users.profile_age(user, p) is None for p in ps)

            if not parts and method == "POST":
                if len(ps) >= users.MAX_PROFILES:
                    return self.send_json({"error": f"an account has at most {users.MAX_PROFILES} profiles"}, 422)
                p = {"id": secrets.token_hex(4)}
                err = fields(p, {"name": "", **req})
                if err:
                    return self.send_json({"error": err}, 422)
                users.save_profiles(user, ps + [p])
                log(f"{user} added the profile {p['name']}")
                return self.send_json(users.profile_view(user, p), 201)
            if len(parts) != 1:
                return self.send_json({"error": "not found"}, 404)
            p = users.find_profile(user, parts[0])
            if not p:
                return self.send_json({"error": "no such profile"}, 404)
            if method == "PATCH":
                changed = dict(p)
                err = fields(changed, req)
                if err:
                    return self.send_json({"error": err}, 422)
                after = [changed if x["id"] == p["id"] else x for x in ps]
                if users.max_age(user) is None and not adults_left(after):
                    return self.send_json({"error": "keep at least one profile without an age limit"}, 422)
                users.save_profiles(user, after)
                return self.send_json(users.profile_view(user, changed))
            if method == "DELETE":
                if p["id"] == "main":
                    return self.send_json({"error": "the account's own profile can't be deleted"}, 422)
                if p["id"] == current["id"]:
                    return self.send_json({"error": "switch to another profile first"}, 422)
                users.drop_profile(user, p["id"])
                progress.forget(users.data_key(user, p["id"]))
                lists.forget(users.data_key(user, p["id"]))
                log(f"{user} deleted the profile {users.profile_view(user, p)['name']}")
                return self.send_json({})
            return self.send_json({"error": "method not allowed"}, 405)

        def is_bot(self):
            t = self.token()
            return bool(bot_token and t and hmac.compare_digest(t, bot_token))

        def query(self):
            return {k: v[0] for k, v in parse_qs(urlparse(self.path).query).items()}

        def json_body(self, body):
            try:
                req = json.loads(body) if body else {}
            except ValueError:
                return None
            return req if isinstance(req, dict) else None

        def requests_api(self, method, path, body):
            """/api/requests: the Discord bot (with --bot-token) or a signed-in user asks for titles."""
            bot = self.is_bot()
            user = None if bot else self.user()
            if not bot and not user:
                return self.send_json({"error": "sign in required"}, 401)
            if bot:
                reqs.bot_seen = time.time()
            parts = [unquote(p) for p in path.split("/")[3:] if p]
            if not parts and method == "POST":
                req = self.json_body(body)
                if req is None:
                    return self.send_json({"error": "bad request"}, 400)
                added = reqs.add(req, by=user)
                if not added:
                    return self.send_json({"error": "a title is required"}, 422)
                new, r = added
                if not new:
                    # already asked for: that request, so the app shows who asked
                    mine = bot or r["requested_by"] == user
                    return self.send_json(r if mine else Requests.public(r))
                log(f"request: {r['title']} by {r['requested_by'] or 'someone'} via {r['source']}")
                return self.send_json(r, 201)
            if not parts and method == "GET":
                since = int(self.query().get("updated_after") or 0)
                changed = [r for r in reqs.items if r["updated"] > since]
                if not bot:
                    # everyone's, so nobody asks for a title twice; other people's without their details
                    changed = [r if r["requested_by"] == user else Requests.public(r) for r in changed]
                return self.send_json(changed)
            if len(parts) == 1 and method == "PATCH" and bot:
                # the bot reports back: did the requester get the message, which message is it
                req = self.json_body(body) or {}
                with reqs.lock:
                    r = reqs.find(parts[0])
                    if not r:
                        return self.send_json({"error": "not found"}, 404)
                    for k in ("notified", "message_id"):
                        if k in req:
                            r[k] = req[k]
                    reqs.save()
                return self.send_json(r)
            if len(parts) == 1 and method == "GET":
                r = reqs.find(parts[0])
                if not r or (not bot and r["requested_by"] != user):
                    return self.send_json({"error": "not found"}, 404)
                return self.send_json(r)
            return self.send_json({"error": "not found"}, 404)

        def item_api(self, method, kind, id, rest, req, body):
            """/api/admin/movies/<id>[/fetch|/art/<which>], same for series."""
            data = lib.get()
            items = data["movies"] if kind == "movies" else data["series"]
            item = next((i for i in items if i["id"] == id), None)
            files = lib.item_files(kind, id) if item else None
            if not files:
                return self.send_json({"error": "no such title"}, 404)
            info, folder, stem = files
            if rest == ["fetch"] and method == "POST":
                if not omdb_key:
                    return self.send_json({"error": "IMDb lookups need --omdb-key"}, 501)
                try:
                    found = omdb(
                        omdb_key,
                        req.get("title") or item["title"],
                        req.get("year") or item.get("year"),
                        "series" if kind == "series" else "movie",
                        req.get("imdb_id"),
                    )
                except LookupError as e:
                    return self.send_json({"error": str(e)}, 422)
                except OSError as e:
                    return self.send_json({"error": f"IMDb lookup failed: {e}"}, 502)
                log(f"fetched {found.get('title')} from IMDb")
                return self.send_json(found)
            names = {
                "poster": [f"{stem}-poster" if stem else "poster"],
                "backdrop": [f"{stem}-fanart" if stem else "fanart"],
                "thumb": [f"{stem}-thumb" if stem else "thumb"],
                "logo": [None if stem else "logo"],
            }
            # every name the scan accepts for each, so a removal leaves none behind
            aliases = {
                "poster": [stem, f"{stem}-poster"] if stem else ["poster", "folder", "cover"],
                "backdrop": [f"{stem}-fanart"] if stem else ["fanart", "backdrop", "background"],
                "thumb": [f"{stem}-thumb"] if stem else ["thumb", "landscape"],
                "logo": [] if stem else ["logo", "clearlogo"],
            }
            if len(rest) == 2 and rest[0] == "art" and method == "PUT":
                which = names.get(rest[1], [None])[0]
                if not which:
                    return self.send_json({"error": "a loose movie file can't have this artwork; give it its own folder"}, 422)
                mime = self.headers.get("Content-Type", "image/jpeg").split(";")[0]
                if not body or not mime.startswith("image/"):
                    return self.send_json({"error": "send the image as the body"}, 422)
                save_art(folder, which, body, mime)
                lib.get(fresh=True)
                log(f"new {rest[1]} for {item['title']}")
                return self.send_json({})
            if not rest and method == "GET":
                # the library entry plus everything info.json keeps (imdb_id, …)
                return self.send_json({**read_info(info), **item})
            if rest or method != "PATCH":
                return self.send_json({"error": "not found"}, 404)
            allowed = set(EXTRAS) | {"title", "year", "overview", "genres", "rating", "duration", "imdb_id", "cast"}
            fields = {k: v for k, v in req.items() if k in allowed}
            for art in ("poster", "backdrop", "thumb", "logo"):
                url = req.get(art)
                if art in req and url is None:
                    for n in aliases[art]:
                        for ext in IMAGE:
                            (folder / f"{n}{ext}").unlink(missing_ok=True)
                    continue
                if isinstance(url, str) and url.startswith(("http://", "https://")):
                    which = names[art][0]
                    if not which:
                        continue
                    try:
                        download(url, folder, which)
                    except OSError as e:
                        return self.send_json({"error": f"couldn't download the {art}: {e}"}, 502)
            if fields:
                write_info(info, fields)
            lib.get(fresh=True)
            log(f"edited {item['title']}: {', '.join(sorted(set(fields) | {k for k in ('poster', 'backdrop', 'thumb', 'logo') if k in req}))}")
            return self.send_json({})

        def body(self):
            length = int(self.headers.get("Content-Length") or 0)
            return self.rfile.read(length) if length else b""

        def admin(self, method, path, body):
            """/api/admin/...: users and library, for admins only."""
            user = self.user()
            if not user:
                return self.send_json({"error": "sign in required"}, 401)
            if not users.is_admin(user):
                return self.send_json({"error": "admins only"}, 403)
            if self.kid_age() is not None:
                return self.send_json({"error": "switch to a profile without an age limit"}, 403)
            if method == "PUT" and parts_of(path) != ["moving"]:
                req = {}  # an image upload
            else:
                req = self.json_body(body)
                if req is None:
                    return self.send_json({"error": "bad request"}, 400)
            parts = [unquote(p) for p in path.split("/")[3:]]
            if parts == ["status"] and method == "GET":
                services = [
                    {
                        "name": "IMDb lookups (OMDb)",
                        "ok": bool(omdb_key),
                        "detail": "API key set" if omdb_key else "no --omdb-key",
                    }
                ]
                if bot_token:
                    seen = reqs.bot_seen
                    ok = bool(seen and time.time() - seen < 600)
                    detail = f"last seen {int(time.time() - seen)} s ago" if seen else "hasn't connected yet"
                    services.append({"name": "Discord bot", "ok": ok, "detail": detail})
                else:
                    services.append({"name": "Discord bot", "ok": False, "detail": "no --bot-token"})
                data = lib.get()
                files = [
                    f["size"]
                    for f in [m["file"] for m in data["movies"]]
                    + [e["file"] for s in data["series"] for se in s["seasons"] for e in se["episodes"]]
                ]
                no_poster = [
                    {"type": t, "id": i["id"], "title": i["title"], "year": i.get("year")}
                    for t, key in (("movie", "movies"), ("series", "series"))
                    for i in data[key]
                    if not i.get("poster")
                ]
                return self.send_json(
                    {
                        "version": VERSION,
                        "uptime": int(time.time() - STARTED),
                        "library": {
                            "movies": len(data["movies"]),
                            "series": len(data["series"]),
                            "episodes": len(files) - len(data["movies"]),
                            "size": sum(files),
                            "users": len(users.users),
                        },
                        "services": services,
                        "health": [
                            {"label": "Missing poster", "count": len(no_poster), "titles": no_poster[:100]},
                            {
                                "label": "Episode files without SxxEyy in the name",
                                "count": len(lib.skipped),
                                "items": lib.skipped[:100],
                            },
                        ],
                    }
                )
            if parts[:1] == ["sync"] and len(parts) == 2 and method == "POST":
                if parts[1] not in ("folders", "movies", "series"):
                    return self.send_json({"error": "not found"}, 404)
                log(f"sync {parts[1]} started by {user}")
                r = lib.sync(parts[1], apply=self.query().get("apply") == "1")
                log(f"sync {parts[1]}: {len(r['added'])} new, {len(r['removed'])} removed"
                    + ("" if r["applied"] else " (dry run)"))
                return self.send_json(r)
            if parts == ["logs"] and method == "GET":
                return self.send_json(log.after(int(self.query().get("after") or 0)))
            if parts == ["moving"] and method == "GET":
                data = lib.get()
                return self.send_json(
                    {
                        k: [
                            {"id": i["id"], "title": i["title"], "year": i.get("year"), "moving": i.get("unavailable", False)}
                            for i in data[k]
                        ]
                        for k in ("movies", "series")
                    }
                )
            if parts == ["moving"] and method == "PUT":
                kind = {"movie": "movies", "series": "series"}.get(req.get("type"))
                data = lib.get()
                item = kind and next((i for i in data[kind] if i["id"] == str(req.get("id"))), None)
                if not item:
                    return self.send_json({"error": "no such title"}, 404)
                on = bool(req.get("moving"))
                lib.set_moving(kind, item["id"], on)
                log(("Marked as moving (unavailable): " if on else "Available again: ") + item["title"])
                return self.send_json({})
            if parts == ["logs"] and method == "DELETE":
                log.clear()
                log(f"log cleared by {user}")
                return self.send_json({})
            if parts == ["analytics"] and method == "GET":
                days = max(1, min(int(self.query().get("days") or 30), 366))
                return self.send_json(analytics(progress, lib, days))
            if parts[:2] == ["analytics", "users"] and len(parts) == 3 and method == "GET":
                if parts[2] not in users.users:
                    return self.send_json({"error": f"no user named {parts[2]}"}, 404)
                days = max(1, min(int(self.query().get("days") or 30), 366))
                return self.send_json(user_analytics(progress, users, lib, parts[2], days))
            if parts == ["requests"] and method == "GET":
                return self.send_json(sorted(reqs.items, key=lambda r: -r["created"]))
            if parts[:1] == ["requests"] and len(parts) == 2:
                if method == "PATCH":
                    status = req.get("status")
                    if status not in Requests.STATUSES:
                        return self.send_json({"error": "unknown status"}, 422)
                    r = reqs.update(parts[1], status, req.get("note"))
                    if not r:
                        return self.send_json({"error": "no such request"}, 404)
                    log(f"request {r['title']}: {status} by {user}")
                    return self.send_json(r)
                if method == "DELETE":
                    if not reqs.delete(parts[1]):
                        return self.send_json({"error": "no such request"}, 404)
                    return self.send_json({})
            if parts in (["movies"], ["series"]) and method == "GET":
                # this server only knows titles with files, so it's the library
                return self.send_json(lib.get()[parts[0]])
            if parts[:1] in (["movies"], ["series"]) and len(parts) >= 2:
                return self.item_api(method, parts[0], parts[1], parts[2:], req, body)
            if parts == ["collections"] and method == "GET":
                data = lib.get()
                known = {("movie", m["id"]): m for m in data["movies"]}
                known.update({("series", x["id"]): x for x in data["series"]})
                out = []
                for c in cols.items:
                    items = []
                    for it in c["items"]:
                        m = known.get((it["type"], it["id"]), {})
                        items.append({**it, "title": m.get("title"), "year": m.get("year"), "poster": m.get("poster")})
                    out.append({**c, "items": items})
                return self.send_json(out)
            if parts == ["collections"] and method == "POST":
                if not str(req.get("name", "")).strip():
                    return self.send_json({"error": "a collection needs a name"}, 422)
                c = cols.save_one(None, req)
                lib.get(fresh=True)
                log(f"collection {c['name']} created by {user}")
                return self.send_json(c, 201)
            if parts[:1] == ["collections"] and len(parts) == 2:
                if method == "PATCH":
                    c = cols.save_one(parts[1], req)
                    if not c:
                        return self.send_json({"error": "no such collection"}, 404)
                    lib.get(fresh=True)
                    log(f"collection {c['name']} changed by {user}")
                    return self.send_json(c)
                if method == "DELETE":
                    if not cols.delete(parts[1]):
                        return self.send_json({"error": "no such collection"}, 404)
                    lib.get(fresh=True)
                    return self.send_json({})
            if parts == ["addons"] and method == "POST":
                try:
                    a = addons.add(str(req.get("url", "")), user)
                except AddonError as e:
                    return self.send_json({"error": str(e)}, 422)
                log(f"addon {a['name']} added by {user}")
                return self.send_json(a, 201)
            if parts == ["layout"] and method == "GET":
                return self.send_json(layout.data)
            if parts == ["layout"] and method == "PATCH":
                if not isinstance(req, dict):
                    return self.send_json({"error": "bad request"}, 400)
                saved = layout.update(req)
                log(f"home page layout changed by {user}")
                return self.send_json(saved)
            if parts[:1] == ["addons"] and len(parts) == 2 and method == "DELETE":
                if not addons.delete(parts[1]):
                    return self.send_json({"error": "no such addon"}, 404)
                return self.send_json({})
            if parts == ["rescan"] and method == "POST":
                data = lib.get(fresh=True)
                episodes = sum(
                    len(se["episodes"]) for s in data["series"] for se in s["seasons"]
                )
                return self.send_json(
                    {
                        "movies": len(data["movies"]),
                        "series": len(data["series"]),
                        "episodes": episodes,
                    }
                )
            if parts == ["users"] and method == "GET":
                return self.send_json(users.listing(progress))
            if parts == ["users"] and method == "POST":
                name = str(req.get("username", "")).strip()
                password = str(req.get("password", ""))
                if not name or len(name) > 64 or not password:
                    return self.send_json(
                        {"error": "a username and a password are required"}, 422
                    )
                if users.find(name):
                    return self.send_json({"error": f"{users.find(name)} already exists"}, 409)
                display = str(req.get("display_name") or "").strip()[:64] or None
                try:
                    age = parse_age(req.get("max_age"))
                except (ValueError, OverflowError):
                    return self.send_json({"error": "max_age must be an age from 0 to 21"}, 422)
                if age is not None and req.get("admin"):
                    return self.send_json({"error": "a kids account can't be an admin"}, 422)
                users.add(name, password, bool(req.get("admin")), display, age)
                if age is not None:
                    log(f"kids account {name} (age {age}) created by {user}")
                return self.send_json({"name": name}, 201)
            if len(parts) < 2 or parts[0] != "users":
                return self.send_json({"error": "not found"}, 404)
            name = parts[1]
            if name not in users.users:
                return self.send_json({"error": f"no user named {name}"}, 404)
            last_admin = users.admins() == [name]
            if parts[2:] == ["logout"] and method == "POST":
                users.logout_all(name)
                return self.send_json({})
            if parts[2:]:
                return self.send_json({"error": "not found"}, 404)
            if method == "PATCH":
                age = users.max_age(name)
                if "max_age" in req:
                    try:
                        age = parse_age(req["max_age"])
                    except (ValueError, OverflowError):
                        return self.send_json({"error": "max_age must be an age from 0 to 21"}, 422)
                admin = bool(req["admin"]) if "admin" in req else users.is_admin(name)
                if age is not None and admin:
                    return self.send_json({"error": "a kids account can't be an admin"}, 422)
                if "max_age" in req:
                    users.set_max_age(name, age)
                    what = f"kids account, age {age}" if age is not None else "no longer a kids account"
                    log(f"{name}: {what}, by {user}")
                if "admin" in req:
                    if not req["admin"] and last_admin:
                        return self.send_json(
                            {"error": "the server needs at least one admin"}, 422
                        )
                    users.set_admin(name, bool(req["admin"]))
                if req.get("password"):
                    users.set_password(name, str(req["password"]))
                if "must_change_password" in req:
                    users.set_must_change_password(name, bool(req["must_change_password"]))
                if "display_name" in req:
                    users.users[name]["display_name"] = str(req["display_name"] or "").strip()[:64] or None
                    users.save("users.json", users.users)
                return self.send_json({})
            if method == "DELETE":
                if last_admin:
                    return self.send_json(
                        {"error": "can't delete the only admin"}, 422
                    )
                users.delete(name)
                progress.forget(name, profiles=True)
                lists.forget(name, profiles=True)
                return self.send_json({})
            return self.send_json({"error": "method not allowed"}, 405)

        def do_PUT(self):
            path = urlparse(self.path).path
            if path.startswith("/api/admin/"):
                return self.admin("PUT", path, self.body())
            self.send_json({"error": "not found"}, 404)

        def do_PATCH(self):
            path = urlparse(self.path).path
            if path.startswith("/api/admin/"):
                return self.admin("PATCH", path, self.body())
            if path.startswith("/api/profiles/"):
                return self.profiles_api("PATCH", path, self.body())
            if path.startswith("/api/requests/"):
                return self.requests_api("PATCH", path, self.body())
            self.send_json({"error": "not found"}, 404)

        def do_DELETE(self):
            path = urlparse(self.path).path
            if path.startswith("/api/admin/"):
                return self.admin("DELETE", path, self.body())
            if path.startswith("/api/profiles/"):
                return self.profiles_api("DELETE", path, self.body())
            if path.startswith("/api/sessions/"):
                self.body()
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                if not users.end_session(user, unquote(path[len("/api/sessions/"):])):
                    return self.send_json({"error": "no such session"}, 404)
                log(f"{user} signed out a device")
                return self.send_json({})
            self.send_json({"error": "not found"}, 404)

        def do_POST(self):
            path = urlparse(self.path).path
            body = self.body()
            if path.startswith("/api/admin/"):
                return self.admin("POST", path, body)
            if path == "/api/requests" or path.startswith("/api/requests/"):
                return self.requests_api("POST", path, body)
            if path == "/api/profiles" or path.startswith("/api/profiles/"):
                return self.profiles_api("POST", path, body)
            if path == "/api/login":
                try:
                    req = json.loads(body)
                    token = users.login(
                        str(req["username"]),
                        str(req["password"]),
                        req.get("device"),
                        self.client_address[0],
                    )
                except (ValueError, KeyError, TypeError):
                    return self.send_json({"error": "bad request"}, 400)
                if not token:
                    time.sleep(1)  # slow down guessing
                    return self.send_json({"error": "wrong username or password"}, 401)
                user = users.find(str(req["username"]))
                return self.send_json({"token": token, **self.me(user, token)})
            if path == "/api/logout":
                users.logout(self.token())
                return self.send_json({})
            if path == "/api/password":
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                if self.kid_age() is not None and users.max_age(user) is None:
                    return self.send_json({"error": "switch to a profile without an age limit"}, 403)
                try:
                    req = json.loads(body)
                    current, new = str(req["current_password"]), str(req["password"])
                except (ValueError, KeyError, TypeError):
                    return self.send_json({"error": "bad request"}, 422)
                if not new:
                    return self.send_json({"error": "the new password can't be empty"}, 422)
                if not users.check_password(user, current):
                    time.sleep(1)  # slow down guessing
                    return self.send_json({"error": "wrong current password"}, 403)
                users.change_own_password(user, new, self.token())
                log(f"{user} changed their password")
                return self.send_json({})
            if path == "/api/progress":
                user, key = self.who()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                try:
                    req = json.loads(body)
                    kind, id = req["type"], str(req["id"])
                    position, duration = float(req["position"]), float(
                        req.get("duration") or 0
                    )
                    if kind not in ("movie", "episode") or position < 0 or duration < 0:
                        raise ValueError
                except (ValueError, KeyError, TypeError):
                    return self.send_json({"error": "bad request"}, 422)
                if id not in library_ids(lib, kind):
                    return self.send_json({"error": "not found"}, 404)
                return self.send_json(
                    progress.record(key, kind, id, position, duration)
                )
            if path in ("/api/mylist", "/api/hidden"):
                user, who = self.who()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                req = self.json_body(body)
                key = Lists.key(req) if req else None
                if not key or (path == "/api/hidden" and key.startswith("addon:")):
                    return self.send_json({"error": "bad request"}, 422)
                if path == "/api/hidden":
                    return self.send_json(lists.hide(who, key))
                if not isinstance(req.get("on"), bool):
                    return self.send_json({"error": "bad request"}, 422)
                return self.send_json(lists.set_mylist(who, key, req["on"]))
            self.send_json({"error": "not found"}, 404)

        def do_HEAD(self):
            self.do_GET(head=True)

        def do_GET(self, head=False):
            path = urlparse(self.path).path
            if path == "/api/info":
                return self.send_json(
                    {"name": name, "auth": bool(users.users), "version": 1}
                )
            if path == "/api/requests" or path.startswith("/api/requests/"):
                return self.requests_api("GET", path, b"")
            if not self.authorized():
                return self.send_json({"error": "sign in required"}, 401)
            if path == "/api/library":
                age = self.kid_age()
                return self.send_json(lib.get() if age is None else for_kid(lib.get(), age))
            if path == "/api/me":
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                return self.send_json(self.me(user))
            if path.startswith("/api/admin/"):
                return self.admin("GET", path, b"")
            if path == "/api/profiles":
                return self.profiles_api("GET", path, b"")
            if path == "/api/addons":
                # addon catalogs carry no ratings to go by
                return self.send_json([] if self.kid_age() is not None else addons.items)
            if path == "/api/layout":
                return self.send_json(layout.data)
            if path == "/api/sessions":
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                return self.send_json(users.sessions(user, self.token()))
            if path == "/api/progress":
                user, key = self.who()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                return self.send_json(progress.list(key))
            if path == "/api/watchers":
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                seen = viewed(progress, users, lib, {user, self.who()[1]})
                age = self.kid_age()
                if age is not None:
                    data = for_kid(lib.get(), age)
                    ok = {("movie", m["id"]) for m in data["movies"]}
                    ok |= {("series", s["id"]) for s in data["series"]}
                    seen = [t for t in seen if (t["type"], t["id"]) in ok]
                return self.send_json(seen)
            m = re.fullmatch(r"/api/watchers/(movie|series)/([^/]+)", path)
            if m:
                user = self.user()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                age = self.kid_age()
                if age is not None:
                    data = for_kid(lib.get(), age)
                    if unquote(m[2]) not in {i["id"] for i in data["movies" if m[1] == "movie" else "series"]}:
                        return self.send_json({"error": "not found"}, 404)
                found = watchers(progress, users, lib, m[1], unquote(m[2]), {user, self.who()[1]})
                if found is None:
                    return self.send_json({"error": "not found"}, 404)
                return self.send_json(found)
            if path in ("/api/mylist", "/api/hidden"):
                user, who = self.who()
                if not user:
                    return self.send_json({"error": "sign in required"}, 401)
                if path == "/api/mylist":
                    return self.send_json(lists.mylist(who))
                return self.send_json(lists.hidden(who))
            for prefix in ("/media/", "/art/"):
                if path.startswith(prefix):
                    f = lib.resolve(unquote(path[len(prefix) :]))
                    if f and f.is_file() and prefix == "/media/" and lib.rel(f) in lib.blocked:
                        return self.send_json(
                            {"error": "Unavailable — this title is being moved. Try again later."}, 503
                        )
                    age = self.kid_age() if prefix == "/media/" else None
                    if f and f.is_file() and age is not None and lib.rel(f) in kid_blocked(lib.get(), age):
                        return self.send_json({"error": "Not available on a kids account"}, 403)
                    if f and f.is_file():
                        return self.send_file(f, head)
            self.send_json({"error": "not found"}, 404)

        def send_file(self, f, head):
            size = f.stat().st_size
            start, end = 0, size - 1
            m = re.match(r"bytes=(\d*)-(\d*)", self.headers.get("Range", ""))
            if m and (m.group(1) or m.group(2)):
                if m.group(1):
                    start = int(m.group(1))
                    end = int(m.group(2)) if m.group(2) else end
                else:
                    start = max(0, size - int(m.group(2)))
                if start >= size:
                    self.send_response(416)
                    self.send_header("Content-Range", f"bytes */{size}")
                    self.send_header("Content-Length", "0")
                    return self.end_headers()
                end = min(end, size - 1)
                self.send_response(206)
                self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
            else:
                self.send_response(200)
            self.send_header(
                "Content-Type",
                mimetypes.guess_type(f.name)[0] or "application/octet-stream",
            )
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Length", str(end - start + 1))
            self.end_headers()
            if head:
                return
            with open(f, "rb") as fh:
                fh.seek(start)
                left = end - start + 1
                try:
                    while left > 0:
                        chunk = fh.read(min(1 << 20, left))
                        if not chunk:
                            break
                        self.wfile.write(chunk)
                        left -= len(chunk)
                except (BrokenPipeError, ConnectionResetError):
                    pass  # player seeked or closed

    return Handler


def main():
    ap = argparse.ArgumentParser(description="Valo reference media server")
    ap.add_argument(
        "media",
        type=Path,
        nargs="+",
        help="folder containing Movies/ and Series/; give one per disk to use several "
        "(Valo's own data stays in the first)",
    )
    ap.add_argument("--port", type=int, default=8080)
    ap.add_argument("--host", default="0.0.0.0")
    ap.add_argument("--name", default=None, help="name shown in the app")
    ap.add_argument(
        "--add-user", metavar="NAME", help="create/update a user, then exit"
    )
    ap.add_argument(
        "--admin", action="store_true", help="with --add-user: the user may manage the server from the app"
    )
    ap.add_argument(
        "--kid", type=int, metavar="AGE",
        help="with --add-user: a kids account, which only sees titles rated for this age",
    )
    ap.add_argument(
        "--omdb-key",
        default=os.environ.get("OMDB_API_KEY"),
        help="OMDb API key, for fetching details from IMDb on the Admin page (or OMDB_API_KEY)",
    )
    ap.add_argument(
        "--bot-token",
        default=os.environ.get("VALO_BOT_TOKEN"),
        help="secret the Discord bot sends to post requests (or VALO_BOT_TOKEN)",
    )
    a = ap.parse_args()
    roots = [m.expanduser().resolve() for m in a.media]
    for r in roots:
        if not r.is_dir():
            raise SystemExit(f"{r} isn't a folder")
    if len(set(roots)) != len(roots):
        raise SystemExit("the same folder is given twice")
    data = roots[0] / ".valo"
    users = Users(data)
    if a.add_user:
        pw = getpass.getpass(f"Password for {a.add_user}: ")
        if pw != getpass.getpass("Again: "):
            raise SystemExit("passwords don't match")
        if a.kid is not None and (a.admin or not 0 <= a.kid <= 21):
            raise SystemExit("--kid takes an age from 0 to 21 and can't go with --admin")
        users.add(a.add_user, pw, a.admin, max_age=a.kid)
        role = "admin" if a.admin else f"kids account, age {a.kid}" if a.kid is not None else "user"
        print(f"User {a.add_user} saved ({role}). Sign-in is now required.")
        return
    name = a.name or f"{os.uname().nodename} media"
    progress = Progress(data)
    cols = Collections(data)
    reqs = Requests(data)
    addons = Addons(data)
    layout = Layout(data)
    moving = Moving(data)
    handler = make_handler(
        Library(roots, cols, moving, data),
        users,
        progress,
        name,
        cols,
        reqs,
        addons,
        layout,
        a.omdb_key,
        a.bot_token,
        Lists(data),
    )
    srv = ThreadingHTTPServer((a.host, a.port), handler)
    log(
        f"Serving {', '.join(map(str, roots))} on http://{a.host}:{a.port}  (sign-in {'on' if users.users else 'off'})"
    )
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
