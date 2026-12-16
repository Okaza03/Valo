# Valo for Samsung TVs

The Samsung TV app (Tizen 5.5 and newer, so 2020 TVs onwards), installed through [TizenBrew](https://github.com/reisxd/TizenBrew). It is made for the remote and works like the Android TV app; this first version has sign-in, profiles (with PINs), Home, the details pages and the player. The rest of the Android TV app follows.

## Installing

1. Install TizenBrew on the TV: follow [its guide](https://github.com/reisxd/TizenBrew#installation). It needs Developer Mode on the TV and a computer on the same network once.
2. Open TizenBrew, press the **green** button (or go to *Module manager*), choose *Add GitHub module* and enter `Okaza03/Valo`.
3. Valo is now in TizenBrew's list. Open it, enter your server's address, and sign in.

TizenBrew loads the app from the latest Valo release each time it starts, so updates come by themselves.

## The server

The app runs as a web page served by TizenBrew on the TV itself, so it talks to your server across origins:

- The PHP server allows that for `/api/*` already (Laravel's default CORS settings). If you changed `config/cors.php`, keep `api/*` in `paths` and allow any origin.
- `server/valo_server.py` allows it too.
- Videos, artwork and subtitles get the token as `?access_token=`, because the TV's player can't send headers.

## Keys

| Key | Does |
| --- | --- |
| Arrows, OK | move, choose. Hold OK on a card for more: add to or remove from My list, remove from Continue watching, or on an episode play it from the beginning. |
| Back | go back (in the player, stop and leave) |
| Play, Pause, Play/Pause, Stop | in the player |
| Rewind, Fast-forward, Left, Right | skip 10 seconds (press more to go further) |
| Next | next episode |
| 0–9 | type a PIN |

## Working on it

The app is plain JavaScript modules with no build step: `index.html` loads `app.css` and `js/main.js`. It has to stay within what Chromium 69 (Tizen 5.5) knows: ES2018 (no `?.`, `??` or class fields), no `replaceChildren` or `Object.fromEntries`, and in CSS no flex `gap`, `inset` or `aspect-ratio`. CI checks the JavaScript with acorn and greps the CSS.

To try it on a computer, serve the repository's root (`python3 -m http.server`) and open `http://localhost:8000/apps/tizen/index.html` at 1920×1080; the keyboard stands in for the remote (Escape or Backspace is Back). Your server needs to allow CORS, as above.

`package.json` at the root is what TizenBrew reads (`packageType`, `appName`, `appPath`, `keys`). jsDelivr serves the latest release tag: `index.html` asks jsDelivr which release that is and loads the rest from it by version, so the files always match even while jsDelivr's cache catches up.

`js/video.js` plays with Samsung's AVPlay when the TV offers it (better at MKV, HEVC and surround sound) and falls back to an HTML `<video>`.
