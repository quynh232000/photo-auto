//! Generates LibRaw bindings and, on Windows, copies vcpkg DLLs next to the binary.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=VCPKG_ROOT");
    println!("cargo:rerun-if-env-changed=LIBRAW_PREFIX");

    // Prefix containing include/ and lib/ (vcpkg on Windows, Homebrew/pkg prefix elsewhere).
    let prefix = env::var("LIBRAW_PREFIX").unwrap_or_else(|_| {
        let root = env::var("VCPKG_ROOT").unwrap_or_else(|_| "D:/dev/vcpkg".into());
        format!("{root}/installed/x64-windows")
    });

    println!("cargo:rustc-link-search=native={prefix}/lib");
    println!("cargo:rustc-link-lib=dylib=raw_r");

    let bindings = bindgen::Builder::default()
        .header(format!("{prefix}/include/libraw/libraw.h"))
        .clang_arg(format!("-I{prefix}/include"))
        .allowlist_function("libraw_.*")
        .allowlist_type("libraw_.*")
        .generate()
        .expect("bindgen failed to generate LibRaw bindings");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings.write_to_file(out.join("bindings.rs")).unwrap();

    // Copy runtime DLLs into target/<profile>/ so the exe runs without PATH changes.
    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        let bin = PathBuf::from(&prefix).join("bin");
        // OUT_DIR = target/<profile>/build/.../out — depth varies across Cargo versions,
        // so take the parent of the nearest ancestor named "build".
        let profile_dir = out
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == "build"))
            .and_then(|p| p.parent())
            .expect("unexpected OUT_DIR layout")
            .to_path_buf();
        for dll in ["raw_r.dll", "jpeg62.dll", "lcms2-2.dll", "libz.dll", "jasper.dll"] {
            let src = bin.join(dll);
            if src.exists() {
                let _ = std::fs::copy(&src, profile_dir.join(dll));
            }
        }
    }
}
