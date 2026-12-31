// no console window behind the app on Windows (debug builds keep it for logs)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod addons;
mod api;
mod audio;
mod config;
mod filmography;
mod fullscreen;
mod hwdec;
mod iced_ui;
mod inhibit;
mod integrate;
mod net;
mod player;
mod presence;
mod skip;
mod specs;
mod subs;
mod sync;
mod ui;
mod update;
mod util;

use std::path::PathBuf;

/// A test build ("Valo Test", built with VALO_TEST=1, `cargo xtask installer
/// --test`) installs next to Valo: its own settings and cache, and it never
/// updates itself into the real Valo.
pub const TEST: bool = option_env!("VALO_TEST").is_some();
/// What the window and the installer call the app.
pub const APP_NAME: &str = if TEST { "Valo Test" } else { "Valo" };
/// The settings and cache folders' name.
pub const DATA_DIR: &str = if TEST { "valo-test" } else { "valo" };

/// Give big blocks (video frames, unpacked artwork) back to the system once
/// they're freed. By default glibc raises this limit to the biggest block it
/// has seen, then keeps them all: hundreds of MB after a video.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn return_big_blocks() {
    extern "C" {
        fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
    }
    const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
    // SAFETY: glibc's mallopt, called before any other thread starts
    unsafe { mallopt(M_MMAP_THRESHOLD, 256 * 1024) };
}

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    return_big_blocks();
    // video files on the command line play right away
    let paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect();
    if let Err(e) = iced_ui::run(paths) {
        eprintln!("valo: {e}");
        std::process::exit(1);
    }
}

/// Names the .desktop file the window's icon comes from: the Flatpak's renamed
/// copy of valo.desktop, the AppImage's own entry, or valo.desktop.
#[cfg(target_os = "linux")]
fn app_id() -> String {
    if let Ok(id) = std::env::var("FLATPAK_ID") {
        id
    } else if integrate::appimage().is_some() {
        integrate::APP_ID.into()
    } else {
        "valo".into()
    }
}

/// Ask for video files to play, starting in the Videos folder.
pub fn pick_files() -> Option<Vec<PathBuf>> {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let start = std::env::var_os(home).map(|h| PathBuf::from(h).join("Videos"));
    let mut dlg = rfd::FileDialog::new()
        .add_filter("Video", api::VIDEO_EXTS)
        .add_filter("All files", &["*"]);
    if let Some(s) = start.filter(|s| s.is_dir()) {
        dlg = dlg.set_directory(s);
    }
    dlg.pick_files()
}
