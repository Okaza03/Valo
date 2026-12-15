# Valo v0.14.0

Profiles and kids accounts, and a first (experimental) Mac app.

### New
- **Profiles:** an account can have up to 5 profiles, picked on a "Who's watching?" screen after signing in and on every start, in the desktop app and the Android TV and phone apps. Each profile has its own progress and My list, and can be a kids profile with an age limit or locked with a 4-digit PIN. **Switch profile** in the profile menu goes back to the picker without signing out.
- **Kids accounts:** admins can make a user a kids account with an age limit from Admin › Users, and change or remove the limit later. A kids account only sees movies and series rated for that age or younger; everything else (unrated titles and addons too) is hidden and won't stream.
- **Admin › Library:** tick age ratings to show only the movies and series with those ratings.
- **macOS (experimental):** a .dmg for Apple silicon and one for Intel Macs. The app says it's experimental when it starts and in Settings; expect some rough edges.

### Changed
- A kids profile no longer shows the "Viewed by other users" row on the home page.

Profiles and kids accounts need the matching server update.

### Downloads
| File | For |
|---|---|
| `valo-v0.14.0-x86_64-setup.exe` | Windows 10/11 (updates itself) |
| `valo-v0.14.0-aarch64-setup.exe` | Windows 11 on ARM64 (updates itself) |
| `valo-0.14.0-windows-x86_64.zip` | Windows, portable |
| `valo-0.14.0-windows-aarch64.zip` | Windows on ARM64, portable |
| `valo-v0.14.0-x86_64.AppImage` | any Linux distro (`chmod +x` and run, updates itself) |
| `valo-v0.14.0-x86_64.flatpak` | any distro with Flatpak (updates itself and through `flatpak update`; added a few minutes after the others) |
| `valo_0.14.0-1_amd64.deb` | Debian / Ubuntu / Mint |
| `valo-0.14.0-linux-x86_64.tar.gz` | manual install |
| `valo-v0.14.0-macos-aarch64-experimental.dmg` | **Experimental:** Mac with Apple silicon, macOS 11+ (expect some errors) |
| `valo-v0.14.0-macos-x86_64-experimental.dmg` | **Experimental:** Mac with Intel, macOS 11+ (expect some errors) |
| `valo-v0.14.0-androidtv.apk` | Android TV and Google TV (updates itself) |
| `valo-v0.14.0-android.apk` | Android phones and tablets (updates itself) |

If you're using the Windows installer, the AppImage, the Flatpak or the TV app, click **Update** to get this version.

Checksums are in `SHA256SUMS.txt`, and for the Flatpak in `SHA256SUMS-flatpak.txt`, which arrives with it.
