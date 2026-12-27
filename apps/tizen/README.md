# Valo for Samsung TVs

The Samsung TV app (Tizen 5.0 and newer, so 2019 TVs onwards). It is made for the remote and works like the Android TV app, with the same pages and features.

## Installing

Valo installs as its own app, from a computer on the same network, exactly like TizenBrew does. You need the computer only this once.

1. On the TV, open **Apps** and type `12345` on the remote. Turn **Developer mode** on, enter your computer's IP address as **Host PC IP**, choose OK, and restart the TV (hold the power button until it restarts). If TizenBrew is on the TV, `127.0.0.1` is there now: put it back after installing Valo, and restart again, to keep using TizenBrew.
2. On the computer, download and run [TizenBrew Installer](https://github.com/reisxd/TizenBrewInstaller/releases/latest), and connect it to the TV's IP address.
3. Choose to install from GitHub and enter `Okaza03/Valo`. (Or download `valo-vX.Y.Z-samsungtv.wgt` from the [latest release](https://github.com/Okaza03/Valo/releases/latest) and install that file.)
4. On Tizen 7 and newer (2023 TVs, and older ones updated to it) the installer asks you to sign in to a Samsung account first: those TVs only take apps signed for them. Then install again.
5. Open Valo from the TV's apps, enter your server's address, and sign in.

### Updates

Valo looks for a new release each time it starts, and when you come back to it after a few hours, and runs the newest one. There is nothing to install. Without internet it runs the version that was installed, so your own server still works.

Reinstalling the package is only needed if a release says so.

### Inside TizenBrew instead

If you have TizenBrew on the TV, Valo also runs as a module in it: press the **green** button (or go to *Module manager*), choose *Add GitHub module* and enter `Okaza03/Valo`. It runs the latest release each time you open it, and needs internet to start. The two don't share their sign-in.

## The server

The app is a web page on the TV itself, so it talks to your server across origins:

- The PHP server allows that for `/api/*` already (Laravel's default CORS settings). If you changed `config/cors.php`, keep `api/*` in `paths` and allow any origin.
- `server/valo_server.py` allows it too.
- Artwork from an address that doesn't allow it still shows, but at full size, which takes the TV much more memory. In the installed app that isn't a problem; inside TizenBrew, serve artwork under `/api/` too.
- Videos, artwork and subtitles get the token as `?access_token=`, because the TV's player can't send headers.

## Keys

| Key | Does |
| --- | --- |
| Arrows, OK | move, choose. Hold OK on a card for more: add to or remove from My list, remove from Continue watching, or on an episode play it from the beginning. Hold it while watching for subtitles, their timing, and audio tracks. |
| Back | go back (in the player, stop and leave) |
| Play, Pause, Play/Pause, Stop | in the player |
| Rewind, Fast-forward, Left, Right | skip 10 seconds (press more to go further) |
| Next | next episode |
| 0–9 | type a PIN |

## Working on it

The app is plain JavaScript modules with no build step: `index.html` loads `app.css` and `js/main.js`. It has to stay within what Chromium 63 (Tizen 5.0) knows: ES2018 (no `?.`, `??` or class fields), no `replaceChildren` or `Object.fromEntries`, and in CSS no flex `gap`, `inset` or `aspect-ratio`. CI checks the JavaScript with acorn and greps the CSS.

To try it on a computer, serve the repository's root (`python3 -m http.server`) and open `http://localhost:8000/apps/tizen/index.html` at 1920×1080; the keyboard stands in for the remote (Escape or Backspace is Back). Your server needs to allow CORS, as above.

`package.json` at the root is what TizenBrew reads (`packageType`, `appName`, `appPath`, `keys`). jsDelivr serves the latest release tag: `index.html` asks jsDelivr which release that is and loads the rest from it by version, so the files always match even while jsDelivr's cache catches up.

The installed app starts from its own page, [packaging/tizen/index.html](../../packaging/tizen/index.html), which does the same with a packaged copy to fall back on. That page doesn't update, so `app.css` and `js/main.js` have to stay where they are, and `main.js` has to work with that page's `#app` and `#avplayer`. See [packaging/tizen](../../packaging/tizen/README.md).

A 2019 TV is slow and short of memory, so a page keeps little alive: only the cards on and next to the screen exist (`js/rows.js`), and artwork is shrunk to the size it shows at before it's put on the page, one picture at a time (`js/artwork.js`): a full-size poster is 24 MB in memory; rows and lists scroll by moving one element with a CSS transform (`js/focus.js`); and the top of Home follows the remote only once it rests. Measure a change there in Chromium 63 itself, with the CPU slowed down.

`tests/check.mjs` checks the parts that work without a TV (`node apps/tizen/tests/check.mjs`).

`js/video.js` plays with Samsung's AVPlay when the TV offers it (better at MKV, HEVC and surround sound) and falls back to an HTML `<video>`.
