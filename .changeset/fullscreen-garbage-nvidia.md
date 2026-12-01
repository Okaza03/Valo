---
"valo": patch
---

Linux: no more blocks of garbage pixels flickering over fullscreen video on NVIDIA under Wayland. The window now presents in Immediate mode there (Fifo elsewhere); `ICED_PRESENT_MODE` still overrides it.
