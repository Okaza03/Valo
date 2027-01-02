# valo

## 0.17.1

### Patch Changes

- 0d96106: Smoother and quicker on every screen. Pages, menus, artwork and the player's controls fade and glide, and potato mode switches all of that off. Back returns to the spot you left. Android TV and Samsung TVs show an "Up next" card with Play now and Cancel, and a failed video can be tried again from where it stopped. The desktop app plays 4K in full and with the right colours, and has its own potato mode. Home, Movies, TV Shows and Streaming slide sideways in the menu's order, a movie or series opens out of the poster you click and Back shrinks it into it again, other pages and dialogs slide in, the mouse wheel glides, a server that stops answering is named with a Try again button, and the light theme's gray text is darker. Android TV has Skip intro and Skip recap. On a phone you can pinch a video to fill the screen and keep watching in a small window. Samsung TVs move faster through big libraries, and holding an arrow skips faster.
- e9f9863: Desktop: the Valo logo is animated after you choose a profile, like on Android. The letters fly in, and you go through the A into the home page.
- 35c705b: Seventeen fixes. Computers: losing the connection keeps your place instead of starting the next episode, quick skips don't jump back, and the light theme is readable over artwork. Phones: casting saves to the right profile, subtitles stay on and in time when you skip, unplugging headphones pauses, and Back closes the search. TVs: potato mode shows which button you're on, Samsung TVs keep the resume point and bring posters back, and Back on Android TV clears a Streaming search.
- 5c34f65: Android TV and phones: the Valo logo is animated after you choose a profile. The letters fly in, and you go through the A into the home page.

## 0.17.0

### Minor Changes

- 7f89149: Potato mode on Samsung TVs too. It's now a switch in the new Settings box, in the profile menu of both TV apps.

## 0.16.0

### Minor Changes

- 5cc50fb: Android TV: potato mode, in the profile menu, makes the app plainer and lighter for TVs that struggle. After a crash, the next start says why and offers it.

## 0.15.3

### Patch Changes

- 38eb2e9: Updates are only offered when there's a new version of the app you use. A release that only changes the TV apps no longer asks computers and phones to update.

## 0.15.2

### Patch Changes

- ddb48c1: Android TV and phone: less memory, and fixes for crashes. High-bitrate films could buffer more than a TV lets the app use; the buffer now fits the TV. The home page no longer crashes when two addons have a catalog with the same name or a catalog lists a title twice, nor do pages with a cast member or episode listed twice.
- ddb48c1: Linux, Windows and Mac: far less memory. The whole film no longer piles up in memory while it plays, closing a video gives its memory back, and only the artwork on the screen is loaded instead of the whole library's.
- e9ad3a0: On Android phones, Watch Again and Start over now restart the movie even when the Chromecast is still on it. Reopening the cast remote keeps your place.

## 0.15.1

### Patch Changes

- 1949176: Samsung TV: the app now does what the Android TV app does. Movies and TV Shows pages with filters and sorting, search, the Streaming page and requests, cast and person pages, file details, your profile with watching stats and devices, adding and changing profiles, subtitles with timing, audio tracks, What's new and new arrivals.
- 9d0fe60: Samsung TV: artwork takes far less memory, which is the likely cause of the app closing when you scroll fast, and moving around is quicker. A held arrow key no longer goes faster than the TV can draw.

## 0.15.0

### Minor Changes

- 9d6b502: Admin › Upload: rename and delete files and folders on the server, from the ⋮ menu next to each. A renamed title keeps its details and watch progress. Needs a server that supports it.
- 7daa310: Valo installs on Samsung TVs as its own app, from a computer with TizenBrew Installer, just like TizenBrew itself. After that it updates by itself from each release. It still works as a module inside TizenBrew.

### Patch Changes

- 7daa310: Samsung TVs: moving around the menus is much smoother and uses far less memory, which could close the app on older TVs. Only the artwork on and near the screen is loaded. 2019 TVs (Tizen 5.0) are now supported.

## 0.14.2

### Patch Changes

- 17f88af: Admin › Upload no longer starts a library sync when uploads finish; syncs only run when you start one from the dashboard.

## 0.14.1

### Patch Changes

- c87047c: Mac: a single click works again. The window kept shifting a little all the time, which made many clicks go missing, so buttons often needed a second click.
- bc85d3f: A Samsung TV app (Tizen, 2020 and newer), installed through TizenBrew: sign-in, profiles, Home, the details pages and the player, made for the remote. The rest of the Android TV app follows. The Python test server now allows cross-origin requests and takes `?access_token=` like the PHP server.
- de0ad2f: Admin › Upload can upload a whole folder, with its subfolders: a series with its seasons, say, or a movie folder with its subtitles and artwork. The folders are made on the server as they go.

## 0.14.0

### Minor Changes

- fb4668e: Admin › Library: tick age ratings to show only the movies and series with those ratings.
- 7f2f608: Kids accounts: admins can make a user a kids account with an age limit, from Admin › Users, and change or remove the limit later. A kids account only sees movies and series rated for that age or younger; the bundled server hides everything else (unrated titles and addons too) and won't stream it.
- 7f2f608: An experimental macOS app (.dmg for Apple silicon and Intel) on each release. It says it's experimental when it starts, and in Settings.
- 7f2f608: Profiles: an account can have up to 5 profiles, picked on a "Who's watching?" screen after signing in and on every start, in the desktop app and the Android TV and phone apps. Each profile has its own progress and My list, and can be a kids profile with an age limit or locked with a 4-digit PIN. Switch profile in the profile menu goes back to the picker without signing out.

### Patch Changes

- 640ec12: A kids profile no longer shows the "Viewed by other users" row on the home page.

## 0.13.2

### Patch Changes

- f1c5820: Videos with 44.1 kHz audio (YouTube downloads, say) no longer freeze after a few seconds, drift out of sync, or play their sound late after skipping: the player dropped about 8% of their audio while converting it for 48 kHz speakers.

## 0.13.1

### Patch Changes

- acbe7ac: Player: no more grey static in the dark fades behind the top and bottom bars, which showed over black scenes and while a video loads.
- 8a5cf49: Fragmented MP4s (as YouTube downloads are) start in about a second from the server instead of a minute: the player reads their index instead of every fragment, and still knows how long they are.
- 3b60cfc: Player › Info: a Copy all button puts everything in the panel on the clipboard, one "Label: value" line each, sections apart.
- 5083d74: Player › Info: the values can be selected with the mouse (double-click a word, triple-click a line, Ctrl+A) and copied with Ctrl+C. A click inside the panel, or any other player menu, no longer closes it.
- d5fd6a4: No more blocks of garbage pixels flickering over fullscreen video on high-refresh screens (seen at 480 Hz with NVIDIA under KDE Wayland). While playing, the player redraws 60 times a second instead of on every display refresh, which also means far less drawing on fast screens.

## 0.13.0

### Minor Changes

- 555c04e: Admin › Requests: "Message on new requests" lists everyone in the Discord server, with a search bar. Tick who gets a DM from the bot whenever someone asks for a title. When several Discord servers' bots point at the same Valo server, each gets a tab with its own picks.

### Patch Changes

- 1b27527: Casting from the phone no longer lets the sound drift further and further out of step with the picture on films whose soundtrack has gaps in it.
- 4a190ba: Resuming a film while casting from the phone no longer plays the first few seconds without sound.
- 76c5416: Admin › Requests: people without a Discord picture (or whose picture is still loading or failed) show the first letter of their username.
- d704c22: The profile page no longer lists shows you only opened for a few seconds under Most watched shows or Recently watched.

## 0.12.0

### Minor Changes

- 6460dcd: Admin › Upload: upload movies and episodes from the app into any movie or series folder on the server's disks. Browse into a folder or make one, pick files, and follow each one's progress, speed and time left. An upload that stopped carries on when the same file is picked again, and the server adds the new files to the library when they're done.

## 0.11.2

### Minor Changes

- 0cd048c: Admin › Images: follow Upgrade images while it runs, see every image the last run changed (old size → new size) or couldn't, earlier runs, and how many of the library's posters, backdrops, thumbnails and logos are 4K, 1440p, 1080p and so on. The dashboard shows the upgraded count.

## 0.11.1

### Minor Changes

- 22fd2ce: Admin › Library › Images: pick a poster, backdrop, thumbnail or logo from TMDB by resolution (4K, 1440p, 1080p, 720p), and the dashboard's **Upgrade images** button, which replaces every image a larger version exists for.
- 96ab037: Valo style: the featured banner now looks like Prime Video's, Continue watching shows each title's logo on its thumbnail, and the top bar has no dividers on its right side.

### Patch Changes

- 19f7ef0: The Flatpak is published again (it was missing from v0.11.0).
