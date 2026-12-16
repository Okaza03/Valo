# Valo v0.14.1

A Samsung TV app, folder uploads, and a fix for clicks on the Mac.

### New
- **Samsung TVs (Tizen, 2020 and newer):** a first version of the TV app, installed through [TizenBrew](https://github.com/reisxd/TizenBrew): add the GitHub module `Okaza03/Valo`. It has sign-in, profiles, Home, the details pages and the player, made for the remote; the rest of the Android TV app follows. See [apps/tizen](https://github.com/Okaza03/Valo/tree/main/apps/tizen) for setup.
- **Admin › Upload:** **Upload a folder…** uploads a whole folder with its subfolders (a series with its seasons, say), making the folders on the server as it goes.

### Fixed
- **Mac:** a single click works again. The window kept shifting a little all the time, which made many clicks go missing.

### Downloads
| File | For |
|---|---|
| `valo-v0.14.1-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.14.1-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.14.1-windows-x86_64.zip` | Windows, portable |
| `valo-0.14.1-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.14.1-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.14.1-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.14.1-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.14.1-linux-x86_64.tar.gz` | manual install |
| `valo-v0.14.1-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.14.1-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.14.1-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.14.1-android.apk` | Android phones and tablets (updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
