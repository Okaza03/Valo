# Valo v0.13.1

Fixes for the desktop player: no more flickering garbage over fullscreen video on fast screens, and YouTube downloads start right away.

### Fixed
- **Fullscreen video on high-refresh screens:** no more blocks of garbage pixels flickering in the corner (seen at 480 Hz with NVIDIA under KDE Wayland). While playing, the player redraws 60 times a second instead of on every display refresh, so it also draws far less on fast screens.
- **Fragmented MP4s** (the way YouTube downloads are stored) start in about a second from the server instead of a minute, and still show their full length.
- **No more grey static** in the dark fades behind the player's top and bottom bars, which showed over black scenes and while a video loads.

### New
- **Player › Info:** select the values with the mouse (double-click a word, triple-click a line, Ctrl+A) and copy them with Ctrl+C. Clicking inside the panel no longer closes it. A **Copy all** button copies the whole panel.

### Downloads
| File | For |
|---|---|
| `valo-v0.13.1-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.13.1-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.13.1-windows-x86_64.zip` | Windows, portable |
| `valo-0.13.1-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.13.1-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.13.1-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.13.1-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.13.1-linux-x86_64.tar.gz` | manual install |
| `valo-v0.13.1-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.13.1-android.apk` | Android phones and tablets (updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
