# Valo v0.15.2

Far less memory on computers, Android TV and phones, and fixes for crashes on Android TV.

### Changed
- **Linux, Windows and Mac:** a film no longer piles up in memory while it plays, and closing a video gives its memory back. Library pages load only the artwork on the screen, not the whole library's.
- **Android TV and phones:** the video buffer now fits the memory your device gives the app, and less artwork is kept in memory.

### Fixed
- **Android TV:** high-bitrate films could buffer more than the TV lets the app use, which is the likely cause of the crashes on some TVs.
- **Android TV and phones:** a crash on the home page when two addons have a catalog with the same name, or a catalog lists a title twice, and on pages that list a cast member or episode twice.
- **Casting from an Android phone:** Watch Again and Start over restart the movie even when the Chromecast is still on it.

### Downloads
| File | For |
|---|---|
| `valo-v0.15.2-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.15.2-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.15.2-windows-x86_64.zip` | Windows, portable |
| `valo-0.15.2-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.15.2-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.15.2-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.15.2-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.15.2-linux-x86_64.tar.gz` | manual install |
| `valo-v0.15.2-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.15.2-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.15.2-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.15.2-android.apk` | Android phones and tablets (updates itself) |
| `valo-v0.15.2-samsungtv.wgt` | Samsung TVs, 2019 and newer (install once with TizenBrew Installer, then updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
