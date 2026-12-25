# Valo v0.15.0

Rename and delete files on your server from the app, and Valo as its own app on Samsung TVs.

### New
- **Admin › Upload:** rename and delete files and folders on the server, from the ⋮ menu next to each. A renamed title keeps its details and watch progress. Deleting asks first, and can't be undone.
- **Samsung TVs:** Valo installs as its own app, from a computer with TizenBrew Installer, just like TizenBrew itself. After that it updates by itself from each release. It still works as a module inside TizenBrew. See [the steps](https://github.com/Okaza03/Valo/blob/main/apps/tizen/README.md).
- **2019 Samsung TVs** (Tizen 5.0) are now supported.

### Changed
- **Samsung TVs:** smoother menus and lower memory use on older TVs. Only the artwork on and near the screen is loaded.

Renaming and deleting needs the matching server update.

### Downloads
| File | For |
|---|---|
| `valo-v0.15.0-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.15.0-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.15.0-windows-x86_64.zip` | Windows, portable |
| `valo-0.15.0-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.15.0-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.15.0-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.15.0-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.15.0-linux-x86_64.tar.gz` | manual install |
| `valo-v0.15.0-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.15.0-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.15.0-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.15.0-android.apk` | Android phones and tablets (updates itself) |
| `valo-v0.15.0-samsungtv.wgt` | Samsung TVs, 2019 and newer (install once with TizenBrew Installer, then updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
