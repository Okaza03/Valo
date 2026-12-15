//! Windows: give the exe its icon and version info, and copy FFmpeg's DLLs
//! next to it so `cargo run` works.
//! macOS: link clang's runtime library, see `macos`.
fn main() {
    #[cfg(windows)]
    windows();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        macos();
    }
}

/// FFmpeg's VideoToolbox code uses `@available`, which compiles to calls to
/// `__isPlatformVersionAtLeast` in clang's runtime (libclang_rt.osx.a). clang
/// links that by itself, but rustc links with -nodefaultlibs, so name it here.
fn macos() {
    use std::path::PathBuf;
    use std::process::Command;

    let cc = std::env::var("CC").unwrap_or_else(|_| "clang".into());
    let out = Command::new(&cc)
        .arg("--print-resource-dir")
        .output()
        .expect("can't run clang to find its runtime library");
    let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join("lib/darwin");
    assert!(
        dir.join("libclang_rt.osx.a").is_file(),
        "no libclang_rt.osx.a in {}",
        dir.display()
    );
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}

#[cfg(windows)]
fn windows() {
    use std::path::{Path, PathBuf};
    use std::{env, fs};

    let icon = "../../packaging/windows/valo.ico";
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    // a test build (VALO_TEST=1) calls itself Valo Test, see main.rs
    println!("cargo:rerun-if-env-changed=VALO_TEST");
    let name = if env::var_os("VALO_TEST").is_some() {
        "Valo Test"
    } else {
        "Valo"
    };
    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon)
        .set("FileDescription", name)
        .set("ProductName", name);
    res.compile().expect("can't embed the Windows icon");

    // OUT_DIR is target/<profile>/build/valo-<hash>/out
    let Some(ffmpeg) = env::var_os("FFMPEG_DIR").map(PathBuf::from) else {
        return;
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let Some(profile_dir) = out.ancestors().nth(3).map(Path::to_path_buf) else {
        return;
    };
    let Ok(dlls) = fs::read_dir(ffmpeg.join("bin")) else {
        return;
    };
    for dll in dlls.flatten().map(|e| e.path()) {
        if dll
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            let _ = fs::copy(&dll, profile_dir.join(dll.file_name().unwrap()));
        }
    }
}
