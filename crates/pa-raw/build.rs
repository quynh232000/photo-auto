//! Build script của `pa-raw`: tìm LibRaw (bản thread-safe `raw_r`), sinh binding bằng bindgen,
//! và trên Windows chép DLL runtime cạnh file chạy.
//!
//! Tìm LibRaw theo thứ tự:
//! 1. `LIBRAW_PREFIX`: thư mục có `include/libraw/libraw.h` và `lib/` (mọi nền tảng);
//! 2. Windows: `VCPKG_ROOT/installed/x64-windows` (vcpkg `libraw[openmp]`);
//! 3. còn lại: `pkg-config libraw_r` (apt `libraw-dev`, Homebrew `libraw`).
//!
//! Cần libclang cho bindgen (`LIBCLANG_PATH` trên Windows). Liên kết **động** (LGPL, ADR-12).

use std::env;
use std::path::{Path, PathBuf};

/// DLL cần có cạnh exe trên Windows (bản vcpkg `libraw[openmp]`).
const WINDOWS_DLLS: &[&str] = &["raw_r.dll", "jpeg62.dll", "lcms2-2.dll", "libz.dll", "jasper.dll"];

fn main() {
    println!("cargo:rerun-if-env-changed=LIBRAW_PREFIX");
    println!("cargo:rerun-if-env-changed=VCPKG_ROOT");
    println!("cargo:rerun-if-changed=build.rs");

    let windows = env::var("CARGO_CFG_WINDOWS").is_ok();
    let prefix = env::var("LIBRAW_PREFIX").ok().map(PathBuf::from).or_else(|| {
        windows.then(|| {
            let root =
                env::var("VCPKG_ROOT").expect("Windows: đặt VCPKG_ROOT (vcpkg có libraw[openmp]) hoặc LIBRAW_PREFIX");
            PathBuf::from(root).join("installed").join("x64-windows")
        })
    });

    let include_dirs: Vec<PathBuf> = match &prefix {
        Some(p) => {
            println!("cargo:rustc-link-search=native={}", p.join("lib").display());
            println!("cargo:rustc-link-lib=dylib=raw_r");
            vec![p.join("include")]
        }
        None => {
            let lib = pkg_config::Config::new()
                .atleast_version("0.21")
                .probe("libraw_r")
                .expect("không tìm thấy libraw_r qua pkg-config; cài libraw-dev hoặc đặt LIBRAW_PREFIX");
            lib.include_paths
        }
    };

    let header = include_dirs
        .iter()
        .map(|d| d.join("libraw").join("libraw.h"))
        .find(|h| h.exists())
        .expect("không thấy libraw/libraw.h trong include path");

    let mut builder = bindgen::Builder::default()
        .header(header.to_string_lossy())
        .allowlist_function("libraw_.*")
        .allowlist_type("libraw_.*")
        .allowlist_var("LIBRAW_.*")
        .layout_tests(false);
    for d in &include_dirs {
        builder = builder.clang_arg(format!("-I{}", d.display()));
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    builder
        .generate()
        .expect("bindgen không sinh được binding LibRaw")
        .write_to_file(out.join("bindings.rs"))
        .unwrap();

    if windows && let Some(p) = &prefix {
        copy_dlls(&p.join("bin"), &out);
    }
}

/// Chép DLL của LibRaw vào `target/<profile>/` và `target/<profile>/deps/` để exe, test và
/// example chạy được mà không phải sửa PATH.
fn copy_dlls(bin: &Path, out_dir: &Path) {
    // OUT_DIR = target/<profile>/build/<crate>-<hash>/out: lấy cha của thư mục "build".
    let Some(profile) = out_dir
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(Path::parent)
    else {
        return;
    };
    for dir in [profile.to_path_buf(), profile.join("deps"), profile.join("examples")] {
        let _ = std::fs::create_dir_all(&dir);
        for dll in WINDOWS_DLLS {
            let src = bin.join(dll);
            if src.exists() {
                let _ = std::fs::copy(&src, dir.join(dll));
            }
        }
    }
}
