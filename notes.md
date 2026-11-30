# Valo v0.13.0

Admins can choose who in Discord gets a message from the bot when someone asks for a title.

### New
- **Admin › Requests › Message on new requests:** everyone in the bot's Discord server, with a search bar. Tick someone and the bot sends them a DM with the title, poster and who asked, whenever a new request comes in from Discord or the app. People without a Discord picture show their username's first letter. When more than one Discord server's bot points at the same Valo server, each gets its own tab and its own picks, and a tab goes away when the bot leaves that server.

This needs the matching server and Discord bot updates, and the bot owner has to turn on **Server Members Intent** in the Discord Developer Portal (Bot → Privileged Gateway Intents).

### Fixed
- Casting from the phone no longer lets the sound drift further and further out of step with the picture on films whose soundtrack has gaps in it.
- Resuming a film while casting from the phone no longer plays the first few seconds without sound.
- The profile page no longer lists shows you only opened for a few seconds under Most watched shows or Recently watched.

### Downloads
| File | For |
|---|---|
| `valo-v0.13.0-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.13.0-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.13.0-windows-x86_64.zip` | Windows, portable |
| `valo-0.13.0-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.13.0-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.13.0-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.13.0-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.13.0-linux-x86_64.tar.gz` | manual install |
| `valo-v0.13.0-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.13.0-android.apk` | Android phones and tablets (updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
