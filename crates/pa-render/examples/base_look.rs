//! Đo nền phơi sáng và mức giống JPEG của máy trên một thư mục RAW (05-pipeline-spec §2, bước 3 và 6).
//!
//! ```text
//! cargo run -p pa-render --release --example base_look -- <thư-mục-RAW> [--dump <thư-mục>]
//! ```
//!
//! In cho từng file: dòng máy, ISO, nền phơi sáng ([`pa_render::measure_baseline`]) và độ chênh luma trung
//! bình còn lại so với JPEG nhúng (mức 0–255). Chạy lại khi thêm dòng máy mới, hoặc sau khi đổi đường cong
//! tone map, để so với bảng trong 05 §2.
//!
//! `--dump` ghi thêm `<tên>.bin` để hiệu chỉnh đường cong bằng công cụ ngoài: `u32` số cột, `u32` số hàng,
//! rồi `cột × hàng × 3` số `f32` Rec.2020 tuyến tính của ảnh làm việc (chưa chỉnh gì), rồi chừng đó số `f32`
//! sRGB **tuyến tính** của JPEG nhúng; tất cả little-endian. Chỉ ghi ra ngoài repo: ảnh không được commit.

use image::{ImageReader, RgbImage, imageops};
use pa_color::srgb_to_linear;
use pa_raw::{Orientation, RawFile};
use pa_render::{LinearImage, WorkingImage, measure_baseline};
use rayon::prelude::*;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Cạnh dài của ảnh ghi ra bằng `--dump` (px).
const DUMP_EDGE: usize = 96;
/// Cạnh dài của ảnh làm việc đưa vào phép đo (px), như ảnh đo của Smart Normalize.
const MEASURE_EDGE: usize = 640;
/// Phần mở rộng RAW được đọc.
const RAW_EXTS: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(root) = args.first() else {
        eprintln!("Cách dùng: base_look <thư-mục-RAW> [--dump <thư-mục>]");
        std::process::exit(2);
    };
    let dump = args
        .iter()
        .position(|a| a == "--dump")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    if let Some(dir) = &dump {
        std::fs::create_dir_all(dir).expect("tạo thư mục --dump");
    }
    let mut files = Vec::new();
    collect_raw(Path::new(root), &mut files);
    files.sort();
    // LibRaw giải nén đơn luồng, ~200 MB RAM mỗi ảnh: 3 ảnh cùng lúc như Smart Normalize.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .expect("tạo nhóm luồng");
    let rows: Vec<Result<Row, String>> = pool.install(|| {
        files
            .par_iter()
            .map(|f| measure(f, dump.as_deref()).map_err(|e| format!("{}: {e}", f.display())))
            .collect()
    });

    println!(
        "{:<28} {:<22} {:>6} {:>8} {:>6}",
        "file", "máy", "ISO", "nền EV", "chênh"
    );
    for row in &rows {
        match row {
            Ok(r) => {
                let (ev, error) = r.fit.map_or(("—".into(), "—".into()), |(ev, error)| {
                    (format!("{ev:.2}"), format!("{error:.1}"))
                });
                println!("{:<28} {:<22} {:>6} {ev:>8} {error:>6}", r.name, r.model, r.iso);
            }
            Err(e) => println!("LỖI {e}"),
        }
    }
    let mut evs: Vec<f32> = rows.iter().flatten().filter_map(|r| r.fit.map(|f| f.0)).collect();
    let mut errors: Vec<f32> = rows.iter().flatten().filter_map(|r| r.fit.map(|f| f.1)).collect();
    if evs.is_empty() {
        std::process::exit(1);
    }
    println!(
        "{} file, {} đo được · nền trung vị {:.2} EV · chênh trung vị {:.1}",
        rows.len(),
        evs.len(),
        median(&mut evs),
        median(&mut errors)
    );
}

/// Kết quả của một file; `fit` là `(EV, độ chênh)`, `None` khi không đo được.
struct Row {
    name: String,
    model: String,
    iso: f32,
    fit: Option<(f32, f32)>,
}

/// Đo một RAW, ghi cặp ảnh nhỏ của nó vào `dump` nếu có.
fn measure(path: &Path, dump: Option<&Path>) -> Result<Row, String> {
    let mut raw = RawFile::open(path).map_err(|e| e.to_string())?;
    let meta = raw.metadata();
    let jpeg = raw.preview(1024).map_err(|e| e.to_string())?.jpeg;
    let camera = upright(decode(&jpeg)?, meta.orientation);
    let working = WorkingImage::from_raw(&mut raw).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    if let Some(dir) = dump {
        write_pair(&dir.join(format!("{name}.bin")), &working.downscale(DUMP_EDGE), &camera)?;
    }
    Ok(Row {
        name,
        model: meta.model,
        iso: meta.iso,
        fit: measure_baseline(&working.downscale(MEASURE_EDGE), &camera).map(|f| (f.ev, f.error)),
    })
}

/// Ghi một cặp ảnh cùng cỡ (định dạng ở đầu file).
fn write_pair(path: &Path, working: &LinearImage, camera: &RgbImage) -> Result<(), String> {
    let (w, h) = (working.width, working.height);
    let mut bytes = Vec::with_capacity(8 + w * h * 24);
    for side in [w, h] {
        bytes.extend_from_slice(&(side as u32).to_le_bytes());
    }
    let camera = shrink_linear(camera, w, h);
    for v in working.rgb.iter().chain(&camera).flatten() {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

/// Giải mã JPEG nhúng.
fn decode(jpeg: &[u8]) -> Result<RgbImage, String> {
    let reader = ImageReader::new(Cursor::new(jpeg)).with_guessed_format();
    let img = reader.map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    Ok(img.to_rgb8())
}

/// Xoay JPEG nhúng về chiều hiển thị. JPEG nhúng nằm theo chiều cảm biến như RAW.
fn upright(img: RgbImage, orientation: Orientation) -> RgbImage {
    match orientation {
        Orientation::Normal => img,
        Orientation::Rotate180 => imageops::rotate180(&img),
        Orientation::Rotate90Cw => imageops::rotate90(&img),
        Orientation::Rotate90Ccw => imageops::rotate270(&img),
    }
}

/// Thu nhỏ về `w × h` bằng trung bình ô ở miền tuyến tính.
fn shrink_linear(img: &RgbImage, w: usize, h: usize) -> Vec<[f32; 3]> {
    let lut: Vec<f32> = (0..256).map(|v| srgb_to_linear(v as f32 / 255.0)).collect();
    let (sw, sh) = (img.width() as usize, img.height() as usize);
    let cell = |i: usize, n: usize, src: usize| i * src / n..((i + 1) * src / n).max(i * src / n + 1);
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let mut sum = [0.0f32; 3];
            let mut n = 0.0;
            for sy in cell(y, h, sh) {
                for sx in cell(x, w, sw) {
                    let p = img.get_pixel(sx as u32, sy as u32).0;
                    for c in 0..3 {
                        sum[c] += lut[usize::from(p[c])];
                    }
                    n += 1.0;
                }
            }
            sum.map(|v| v / n)
        })
        .collect()
}

/// Trung vị của một dãy khác rỗng (sắp xếp lại dãy).
fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// Quét đệ quy các file RAW.
fn collect_raw(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            collect_raw(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| RAW_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push(path);
        }
    }
}
