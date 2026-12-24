//! Benchmark riêng khâu màu của xuất full-size (Phase 2): tách vòng lặp `pa-color` CPU khỏi
//! unpack/demosaic/encode để tìm nút cổ chai (thiếu cache, truy cập bộ nhớ theo cột khi xoay
//! ảnh, cỡ LUT 3D).
//!
//! ```text
//! cargo run -p pa-render --release --example color_bench -- <thư-mục-RAW> [--max N]
//! ```
//!
//! Mỗi ảnh được unpack + demosaic **một lần**, sau đó đo (song song bằng rayon, như khi xuất):
//! - `full`: vòng lặp màu y như `render_raw_to_file` (ma trận, bảng tra 1D, LUT 65³), hướng gốc;
//! - `rot90 cột`: như trên nhưng đọc nguồn theo hướng xoay 90° (ảnh dọc), mỗi hàng đích đọc một
//!   cột nguồn (cách làm trước 2026-12-19);
//! - `rot90 dải`: xoay 90°, đi theo cột đích trong từng dải 16 hàng (cách `render.rs` đang làm);
//! - `lut65` / `lut33` / `lut17`: chỉ nội suy tứ diện trên đầu vào thật (đầu ra của lượt `full`).

use pa_color::{ColorPipeline, EditRecipe, HslBand, Lut3D, NOMINAL_BASELINE_EV, camera_to_rec2020};
use pa_raw::{Orientation, RawFile};
use pa_render::demosaic_cfa;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Phần mở rộng RAW được đo.
const RAW_EXTS: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef", "srw"];

fn main() {
    let mut it = std::env::args().skip(1);
    let root = PathBuf::from(it.next().expect("thiếu <thư-mục-RAW>"));
    let mut max = 6usize;
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--max" => max = it.next().and_then(|v| v.parse().ok()).expect("--max N"),
            other => panic!("tham số lạ: {other}"),
        }
    }
    let mut files = Vec::new();
    collect_raw(&root, &mut files);
    files.sort();
    files.truncate(max);

    let recipe = bench_recipe();
    let build = || ColorPipeline::build(&recipe, NOMINAL_BASELINE_EV, None);
    let lut33 = resample(&build(), 33);
    let lut17 = resample(&build(), 17);
    println!(
        "color_bench: {} ảnh · {} luồng (MP/s, cao hơn là tốt)",
        files.len(),
        rayon::current_num_threads()
    );
    println!(
        "{:<26} {:>6} {:>9} {:>10} {:>10} {:>8} {:>8} {:>8} {:>13}",
        "file", "MP", "full", "rot90 cột", "rot90 dải", "lut65", "lut33", "lut17", "lut65 k.nhánh"
    );
    let mut sums = [0.0f64; 7];
    let mut sum_mp = 0.0;
    for path in &files {
        let mut raw = RawFile::open(path).expect("open");
        let cam = raw.camera_color();
        let cfa = raw.unpack().expect("unpack");
        let img = demosaic_cfa(&cfa, cam.as_shot_wb);
        drop(cfa);
        let (w, h) = (img.width, img.height);
        let mp = (w * h) as f64 / 1e6;

        let pipeline = build();
        let fused = pipeline.fused_input_matrix(&camera_to_rec2020(&cam.cam_to_srgb));
        let mut out = vec![0.0f32; w * h * 3];

        let full = time_mp(mp, || {
            color_pass(&pipeline, &fused, &img.data, w, h, Orientation::Normal, &mut out)
        });
        let rot = time_mp(mp, || {
            color_pass(&pipeline, &fused, &img.data, w, h, Orientation::Rotate90Cw, &mut out)
        });
        let rot_band = time_mp(mp, || rot90_banded(&pipeline, &fused, &img.data, w, h, &mut out));
        // Đầu vào thật cho LUT: đầu ra sRGB của lượt `full` (cùng phân bố màu, cùng tính cục bộ).
        color_pass(&pipeline, &fused, &img.data, w, h, Orientation::Normal, &mut out);
        let mut sink = vec![0.0f32; w * h * 3];
        let l65 = time_mp(mp, || lut_pass(pipeline.baked_lut(), &out, &mut sink));
        let l33 = time_mp(mp, || lut_pass(&lut33, &out, &mut sink));
        let l17 = time_mp(mp, || lut_pass(&lut17, &out, &mut sink));
        let lbl = time_mp(mp, || lut_pass_branchless(pipeline.baked_lut(), &out, &mut sink));
        // Kiểm chứng: bản không rẽ nhánh trùng bit với bản hiện tại.
        let mut check = vec![0.0f32; w * h * 3];
        lut_pass(pipeline.baked_lut(), &out, &mut check);
        assert!(check == sink, "lut65 không rẽ nhánh lệch bản gốc");

        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        println!(
            "{:<26} {:>6.1} {:>9.0} {:>10.0} {:>10.0} {:>8.0} {:>8.0} {:>8.0} {:>13.0}",
            name.chars().take(26).collect::<String>(),
            mp,
            full,
            rot,
            rot_band,
            l65,
            l33,
            l17,
            lbl
        );
        for (s, v) in sums.iter_mut().zip([full, rot, rot_band, l65, l33, l17, lbl]) {
            *s += mp / v;
        }
        sum_mp += mp;
    }
    let avg = sums.map(|secs| sum_mp / secs);
    println!(
        "{:<26} {:>6} {:>9.0} {:>10.0} {:>10.0} {:>8.0} {:>8.0} {:>8.0} {:>13.0}",
        "TỔNG (MP/s)", "", avg[0], avg[1], avg[2], avg[3], avg[4], avg[5], avg[6]
    );
}

/// Chạy `f` hai lần (lần đầu làm nóng cache/trang bộ nhớ), trả MP/s của lần thứ hai.
fn time_mp(mp: f64, mut f: impl FnMut()) -> f64 {
    f();
    let t = Instant::now();
    f();
    mp / t.elapsed().as_secs_f64()
}

/// Vòng lặp màu y như `render_raw_to_file_timed` (song song theo hàng đích).
fn color_pass(
    p: &ColorPipeline,
    fused: &pa_color::Mat3,
    src: &[f32],
    w: usize,
    h: usize,
    orientation: Orientation,
    out: &mut [f32],
) {
    let (dw, _dh) = if orientation.swaps_axes() { (h, w) } else { (w, h) };
    out.par_chunks_exact_mut(dw * 3).enumerate().for_each(|(dy, row)| {
        for dx in 0..dw {
            let (sx, sy) = match orientation {
                Orientation::Rotate90Cw => (dy, h - 1 - dx),
                _ => (dx, dy),
            };
            let i = (sy * w + sx) * 3;
            let o = p.process_with_matrix(fused, [src[i], src[i + 1], src[i + 2]]);
            row[dx * 3..dx * 3 + 3].copy_from_slice(&o);
        }
    });
}

/// Xoay 90° theo dải 16 hàng đích, đi theo cột trong dải (giống `render.rs`).
fn rot90_banded(p: &ColorPipeline, fused: &pa_color::Mat3, src: &[f32], w: usize, h: usize, out: &mut [f32]) {
    const BAND: usize = 16;
    let dw = h;
    out.par_chunks_mut(dw * 3 * BAND).enumerate().for_each(|(band, chunk)| {
        let rows = chunk.len() / (dw * 3);
        for dx in 0..dw {
            for r in 0..rows {
                let dy = band * BAND + r;
                let (sx, sy) = (dy, h - 1 - dx);
                let i = (sy * w + sx) * 3;
                let o = p.process_with_matrix(fused, [src[i], src[i + 1], src[i + 2]]);
                let j = (r * dw + dx) * 3;
                chunk[j..j + 3].copy_from_slice(&o);
            }
        }
    });
}

/// Chỉ nội suy tứ diện LUT trên mọi điểm ảnh.
fn lut_pass(lut: &Lut3D, src: &[f32], out: &mut [f32]) {
    out.par_chunks_exact_mut(3)
        .zip(src.par_chunks_exact(3))
        .for_each(|(o, s)| {
            o.copy_from_slice(&lut.sample_tetrahedral_unit([s[0], s[1], s[2]]));
        });
}

/// Nội suy tứ diện không rẽ nhánh: sắp (fr, fg, fb) bằng min/max, chọn góc bằng phép chọn.
fn lut_pass_branchless(lut: &Lut3D, src: &[f32], out: &mut [f32]) {
    out.par_chunks_exact_mut(3)
        .zip(src.par_chunks_exact(3))
        .for_each(|(o, s)| {
            o.copy_from_slice(&tetra_branchless(lut, [s[0], s[1], s[2]]));
        });
}

#[inline]
fn tetra_branchless(lut: &Lut3D, rgb: [f32; 3]) -> [f32; 3] {
    let s = lut.size;
    let n = (s - 1) as f32;
    let cell = |v: f32| {
        let x = v.clamp(0.0, 1.0) * n;
        let i = (x as usize).min(s - 2);
        (i, x - i as f32)
    };
    let (r0, fr) = cell(rgb[0]);
    let (g0, fg) = cell(rgb[1]);
    let (b0, fb) = cell(rgb[2]);
    let (dr, dg, db) = (1, s, s * s);
    let base = (b0 * s + g0) * s + r0;
    let hi = fr.max(fg).max(fb);
    let lo = fr.min(fg).min(fb);
    let mid = fr.min(fg).max(fr.max(fg).min(fb));
    // Trục lớn nhất / nhỏ nhất, phá hoà theo đúng thứ tự của bản rẽ nhánh (r trước g trước b).
    let o_hi = if fr >= fg && fr >= fb {
        dr
    } else if fg >= fb {
        dg
    } else {
        db
    };
    let o_lo = if fb <= fg && fb <= fr {
        db
    } else if fg <= fr {
        dg
    } else {
        dr
    };
    let d = &lut.data;
    let c000 = d[base];
    let c111 = d[base + dr + dg + db];
    let c1 = d[base + o_hi];
    let c2 = d[base + dr + dg + db - o_lo];
    let (w0, w1, w2, w3) = (1.0 - hi, hi - mid, mid - lo, lo);
    [
        w0 * c000[0] + w1 * c1[0] + w2 * c2[0] + w3 * c111[0],
        w0 * c000[1] + w1 * c1[1] + w2 * c2[1] + w3 * c111[1],
        w0 * c000[2] + w1 * c1[2] + w2 * c2[2] + w3 * c111[2],
    ]
}

/// Lấy mẫu lại LUT nướng 65³ xuống `size³` (chỉ để đo ảnh hưởng của cỡ LUT tới cache).
fn resample(p: &ColorPipeline, size: usize) -> Lut3D {
    let mut lut = Lut3D::identity(size);
    let n = (size - 1) as f32;
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                lut.data[(b * size + g) * size + r] =
                    p.baked_lut()
                        .sample_tetrahedral_unit([r as f32 / n, g as f32 / n, b as f32 / n]);
            }
        }
    }
    lut
}

/// Recipe kiểu preset cưới, giống `export_bench`.
fn bench_recipe() -> EditRecipe {
    let mut r = EditRecipe::default();
    r.basic.exposure = 0.3;
    r.basic.temp_offset = 400.0;
    r.basic.contrast = -10.0;
    r.basic.vibrance = 15.0;
    r.tone_curve.points_rgb = vec![[0.0, 0.05], [0.3, 0.31], [0.7, 0.74], [1.0, 0.97]];
    r.hsl.orange = HslBand {
        h: -4.0,
        s: -10.0,
        l: 8.0,
    };
    r.hsl.green = HslBand {
        h: 12.0,
        s: -30.0,
        l: -5.0,
    };
    r
}

/// Quét đệ quy các file RAW.
fn collect_raw(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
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
