# valo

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
