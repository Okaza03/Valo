---
"valo": patch
---

No more blocks of garbage pixels flickering over fullscreen video on high-refresh screens (seen at 480 Hz with NVIDIA under KDE Wayland). While playing, the player redraws 60 times a second instead of on every display refresh, which also means far less drawing on fast screens.
