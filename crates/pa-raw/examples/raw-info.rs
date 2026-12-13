//! Công cụ dev: in metadata, danh sách ảnh nhúng và thời gian `unpack` + gộp điểm của từng
//! file RAW. Cách chạy: `cargo run -p pa-raw --release --example raw-info -- <file|thư mục>...`

use pa_raw::{RawFile, bin_cfa};
use std::path::Path;
use std::time::Instant;

/// In thông tin một file; lỗi được in ra chứ không dừng chương trình.
fn show(path: &Path) {
    let t = Instant::now();
    let mut f = match RawFile::open(path) {
        Ok(f) => f,
        Err(e) => return println!("{}: {e}", path.display()),
    };
    let m = f.metadata();
    println!(
        "{}\n  {} {} | {} | {}x{} {:?} | ISO {} 1/{:.0}s f/{:.1} {}mm",
        path.display(),
        m.make,
        m.model,
        m.lens,
        m.width,
        m.height,
        m.orientation,
        m.iso,
        1.0 / m.shutter_s.max(1e-6),
        m.aperture,
        m.focal_mm
    );
    for p in f.previews() {
        println!(
            "  ảnh nhúng #{}: {}x{} {} {} KB",
            p.index,
            p.width,
            p.height,
            if p.is_jpeg { "JPEG" } else { "khác" },
            p.bytes / 1024
        );
    }
    let open_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    match f.unpack() {
        Ok(cfa) => {
            let unpack_ms = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            let rgb = bin_cfa(&cfa);
            println!(
                "  mở {open_ms:.0} ms | unpack+chuẩn hoá {unpack_ms:.0} ms | gộp điểm {:.0} ms → {}x{}",
                t.elapsed().as_secs_f64() * 1e3,
                rgb.width,
                rgb.height
            );
        }
        Err(e) => println!("  unpack: {e}"),
    }
}

fn main() {
    println!("LibRaw {}", pa_raw::libraw_version());
    for arg in std::env::args().skip(1) {
        let p = Path::new(&arg);
        if p.is_dir() {
            let mut files: Vec<_> = std::fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            files.sort();
            files.iter().for_each(|f| show(f));
        } else {
            show(p);
        }
    }
}
