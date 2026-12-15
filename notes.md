# Valo v0.13.2

A fix for videos that froze or went out of sync in the player.

### Fixed
- **Videos with 44.1 kHz audio** (YouTube downloads, for example) no longer freeze after a few seconds, show a black picture with sound, drift out of sync, or play their sound late after skipping. The player dropped about 8% of their audio while converting it for 48 kHz speakers, so its clock fell behind the picture until playback stalled.

### Downloads
| File | For |
|---|---|
| `valo-v0.13.2-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.13.2-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.13.2-windows-x86_64.zip` | Windows, portable |
| `valo-0.13.2-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.13.2-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.13.2-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.13.2-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.13.2-linux-x86_64.tar.gz` | manual install |
| `valo-v0.13.2-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.13.2-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.13.2-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.13.2-android.apk` | Android phones and tablets (updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
