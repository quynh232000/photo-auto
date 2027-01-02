//! Kiểm tra bước 4 (Highlights / Shadows / Whites / Blacks) trên RAW thật: preview nửa cỡ và file
//! xuất full-size có ra cùng tông hay không (05-pipeline-spec §2, "Ngưỡng tương đương").
//!
//! Golden test ADR-03 so CPU với GPU **ở cùng độ phân giải**. Ví dụ này so phần còn lại: ảnh làm việc
//! gộp điểm (như màn Develop) với ảnh demosaic đầy đủ (như file xuất), cùng recipe. Hai ảnh vốn đã
//! lệch nhau một chút vì cách demosaic, nên mỗi ảnh đo trước với recipe gốc làm mốc; phần tăng thêm
//! khi bật bước 4 mới là lỗi do phép cục bộ phụ thuộc độ phân giải.
//!
//! ```text
//! cargo run -p pa-render --release --example zone_check -- <thư-mục-RAW> [--max N] [--dump <thư-mục>]
//! ```
//!
//! `--dump` ghi thêm ảnh trước / sau (JPEG, cạnh dài ~1500 px) để soi quầng sáng bằng mắt. Chỉ ghi ra
//! ngoài repo: ảnh không được commit.

use image::{ImageBuffer, ImageReader, Rgb, RgbImage, imageops};
use pa_color::{ColorPipeline, EditRecipe, NOMINAL_BASELINE_EV, ToneMask, delta_e_srgb, luminance_row};
use pa_raw::RawFile;
use pa_render::{ExportFormat, ExportProfile, PhotoLayers, WorkingImage, render_raw_to_file};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

/// Cạnh dài của ảnh đem so ΔE (px): đủ nhỏ để nhiễu và lệch nửa điểm ảnh của demosaic không lấn át.
const COMPARE_EDGE: u32 = 750;
/// Phần mở rộng RAW được đọc.
const RAW_EXTS: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(root) = args.first() else {
        eprintln!("Cách dùng: zone_check <thư-mục-RAW> [--max N] [--dump <thư-mục>]");
        std::process::exit(2);
    };
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let max = flag("--max").and_then(|v| v.parse().ok()).unwrap_or(8usize);
    let dump = flag("--dump").map(PathBuf::from);
    if let Some(d) = &dump {
        std::fs::create_dir_all(d).expect("tạo thư mục --dump");
    }

    let mut files = Vec::new();
    collect_raw(Path::new(root), &mut files);
    files.sort();
    // Trải đều trên cả thư mục thay vì lấy N file đầu.
    let step = (files.len() as f64 / max as f64).max(1.0);
    let files: Vec<_> = (0..max).filter_map(|i| files.get((i as f64 * step) as usize)).collect();

    println!(
        "{:<26} {:>15} {:>15} {:>15} {:>15}",
        "ΔE2000 mean / P99", "gốc", "sáng−100 tối+100", "sáng+100 tối−100", "trắng+60 đen−60"
    );
    let mut sums = [[0.0f32; 2]; 4];
    let mut done = 0usize;
    for path in files {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match check(path, dump.as_deref()) {
            Ok(rows) => {
                let cells: Vec<String> = rows.iter().map(|[m, p]| format!("{m:>6.3} / {p:>6.3}")).collect();
                println!("{name:<26} {}", cells.join(" "));
                for (s, r) in sums.iter_mut().zip(&rows) {
                    s[0] += r[0];
                    s[1] += r[1];
                }
                done += 1;
            }
            Err(e) => println!("{name:<26} LỖI: {e}"),
        }
    }
    if done == 0 {
        std::process::exit(1);
    }
    let cells: Vec<String> = sums
        .iter()
        .map(|[m, p]| format!("{:>6.3} / {:>6.3}", m / done as f32, p / done as f32))
        .collect();
    println!("{:<26} {}", "TRUNG BÌNH", cells.join(" "));
}

/// Các recipe đem so: gốc, rồi ba tổ hợp của bước 4.
fn recipes() -> [EditRecipe; 4] {
    let zones = |h: f32, s: f32, w: f32, b: f32| {
        let mut r = EditRecipe::default();
        r.basic.highlights = h;
        r.basic.shadows = s;
        r.basic.whites = w;
        r.basic.blacks = b;
        r
    };
    [
        zones(0.0, 0.0, 0.0, 0.0),
        zones(-100.0, 100.0, 0.0, 0.0),
        zones(100.0, -100.0, 0.0, 0.0),
        zones(0.0, 0.0, 60.0, -60.0),
    ]
}

/// ΔE2000 `[mean, P99]` giữa preview và file xuất của một RAW cho từng recipe.
fn check(path: &Path, dump: Option<&Path>) -> Result<Vec<[f32; 2]>, String> {
    let working = Working::load(path)?;
    let tmp = std::env::temp_dir().join(format!("pa-zone-check-{}.tif", std::process::id()));
    let profile = ExportProfile {
        format: ExportFormat::Tiff16,
        ..ExportProfile::default()
    };
    let mut rows = Vec::new();
    let mut previews = Vec::new();
    for recipe in recipes() {
        let preview = working.render(&recipe);
        render_raw_to_file(
            path,
            &recipe,
            NOMINAL_BASELINE_EV,
            None,
            PhotoLayers::default(),
            &tmp,
            &profile,
        )
        .map_err(|e| e.to_string())?;
        let export = read_tiff(&tmp)?;
        let (w, h) = fit(&preview, COMPARE_EDGE);
        let a = imageops::thumbnail(&preview, w, h);
        let b = imageops::thumbnail(&export, w, h);
        rows.push(delta_stats(&a, &b));
        previews.push(preview);
    }
    let _ = std::fs::remove_file(&tmp);
    if let Some(dir) = dump {
        let stem = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        for (i, tag) in ["goc", "nen", "gian", "dau-mut"].iter().enumerate() {
            let (w, h) = fit(&previews[i], 1500);
            imageops::resize(&previews[i], w, h, imageops::FilterType::Triangle)
                .save(dir.join(format!("{stem}-{i}-{tag}.jpg")))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(rows)
}

/// Ảnh làm việc Rec.2020 tuyến tính, cùng đường giải mã với màn Develop.
struct Working {
    width: usize,
    height: usize,
    rgb: Vec<f32>,
    mask: ToneMask,
}

impl Working {
    fn load(path: &Path) -> Result<Self, String> {
        let mut raw = RawFile::open(path).map_err(|e| e.to_string())?;
        let img = WorkingImage::from_raw(&mut raw).map_err(|e| e.to_string())?;
        let (width, height) = (img.width, img.height);
        let mut rgb = vec![0.0f32; width * height * 3];
        rgb.par_chunks_exact_mut(width * 3).enumerate().for_each(|(y, row)| {
            for (x, out) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                *out = img.pixel(x, y);
            }
        });
        let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let mask = ToneMask::build(width, height, |x, y| {
            let p = &rgb[(y * width + x) * 3..][..3];
            luma[0] * p[0] + luma[1] * p[1] + luma[2] * p[2]
        });
        Ok(Self {
            width,
            height,
            rgb,
            mask,
        })
    }

    fn render(&self, recipe: &EditRecipe) -> RgbImage {
        let mut out = vec![0u8; self.rgb.len()];
        let pipeline = ColorPipeline::build(recipe, NOMINAL_BASELINE_EV, None);
        pipeline.process_image_u8(self.width, &self.rgb, &self.mask, None, None, &mut out);
        ImageBuffer::from_raw(self.width as u32, self.height as u32, out).expect("đúng kích thước")
    }
}

/// Đọc TIFF vừa xuất, bỏ giới hạn bộ nhớ mặc định của `image` (file 45 MP 16-bit vượt mức đó).
fn read_tiff(path: &Path) -> Result<RgbImage, String> {
    let mut reader = ImageReader::open(path).map_err(|e| e.to_string())?;
    reader.no_limits();
    Ok(reader.decode().map_err(|e| e.to_string())?.to_rgb8())
}

/// Kích thước thu nhỏ để cạnh dài bằng `edge`, giữ tỉ lệ.
fn fit(img: &RgbImage, edge: u32) -> (u32, u32) {
    let (w, h) = img.dimensions();
    let scale = f64::from(edge) / f64::from(w.max(h));
    let side = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    (side(w), side(h))
}

/// `[mean, P99]` của ΔE2000 từng điểm ảnh, bỏ viền 2% (hai cách demosaic xử lý mép khác nhau).
fn delta_stats(a: &RgbImage, b: &RgbImage) -> [f32; 2] {
    let (w, h) = a.dimensions();
    let (mx, my) = (w / 50 + 1, h / 50 + 1);
    let to_f = |p: &Rgb<u8>| p.0.map(|v| f32::from(v) / 255.0);
    let mut des: Vec<f32> = (my..h - my)
        .flat_map(|y| (mx..w - mx).map(move |x| (x, y)))
        .map(|(x, y)| delta_e_srgb(to_f(a.get_pixel(x, y)), to_f(b.get_pixel(x, y))))
        .collect();
    let mean = des.iter().sum::<f32>() / des.len() as f32;
    des.sort_by(f32::total_cmp);
    [mean, des[(des.len() as f32 * 0.99) as usize]]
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
