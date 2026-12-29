//! Công cụ dev: in metadata, danh sách ảnh nhúng, thời gian `unpack` + gộp điểm và mức bão hoà
//! thật của từng file RAW. Cách chạy:
//! `cargo run -p pa-raw --release --example raw-info -- <file|thư mục>...`

use pa_raw::{CfaImage, RawFile, bin_cfa};
use std::path::Path;
use std::time::Instant;

/// In giá trị lớn nhất từng kênh (1 = `maximum` của LibRaw) và phần điểm ảnh dồn sát mức đó
/// (trong 0,2%). Phần dồn lớn nghĩa là kênh bị cháy, và giá trị lớn nhất là mức bão hoà thật.
fn show_saturation(cfa: &CfaImage) {
    let mut top = [0f32; 3];
    let mut count = [0usize; 3];
    let each = |f: &mut dyn FnMut(usize, f32)| {
        for (y, row) in cfa.data.chunks_exact(cfa.width).enumerate() {
            for (x, &v) in row.iter().enumerate() {
                f(cfa.pattern.at(y, x) as usize, v);
            }
        }
    };
    each(&mut |c, v| {
        top[c] = top[c].max(v);
        count[c] += 1;
    });
    let mut near = [0usize; 3];
    each(&mut |c, v| near[c] += usize::from(v >= top[c] * 0.998));
    let share: [f64; 3] = std::array::from_fn(|c| 100.0 * near[c] as f64 / count[c].max(1) as f64);
    println!(
        "  mức cao nhất R {:.4} G {:.4} B {:.4} | dồn sát mức đó R {:.3}% G {:.3}% B {:.3}%",
        top[0], top[1], top[2], share[0], share[1], share[2]
    );
}

/// In thông tin một file; lỗi được in ra chứ không dừng chương trình.
fn show(path: &Path) {
    let t = Instant::now();
    let mut f = match RawFile::open(path) {
        Ok(f) => f,
        Err(e) => return println!("{}: {e}", path.display()),
    };
    let m = f.metadata();
    println!(
        "{}\n  {} {} | serial {:?} | {} | {}x{} {:?} | ISO {} 1/{:.0}s f/{:.1} {}mm",
        path.display(),
        m.make,
        m.model,
        m.body_serial,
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
            println!("  WB as-shot {:?}", f.camera_color().as_shot_wb);
            show_saturation(&cfa);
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
