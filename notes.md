# Valo v0.16.0

Potato mode for Android TV: plainer and lighter, for TVs that struggle.

### Added
- **Potato mode on Android TV:** turn it on in the profile menu at the top right. It removes the background picture, glow, zoom and fades, and uses less memory for pictures and video.
- **Android TV says why it crashed:** if an error closes the app, the next start shows it and offers potato mode. A photo of that message helps us fix it.

### Changed
- **Android TV and phones:** the app may use more memory before Android closes it, and loading a big library takes less of it.
- **Android TV:** moving around the home page is less work for the TV.

### Downloads
| File | For |
|---|---|
| `valo-v0.16.0-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.16.0-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.16.0-windows-x86_64.zip` | Windows, portable |
| `valo-0.16.0-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.16.0-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.16.0-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.16.0-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.16.0-linux-x86_64.tar.gz` | manual install |
| `valo-v0.16.0-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.16.0-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.16.0-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.16.0-android.apk` | Android phones and tablets (updates itself) |
| `valo-v0.16.0-samsungtv.wgt` | Samsung TVs, 2019 and newer (install once with TizenBrew Installer, then updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
