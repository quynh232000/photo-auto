//! Spike D3 helpers.
//!
//! - `export_working`: build working images (Rec.2020 linear, RGBA f16, long edge ≤ N) for
//!   the GLSL ↔ CPU colour-equivalence spike (`spikes/color-equivalence`). Data files only:
//!   the spikes exchange files, never code.
//! - `demosaic_quality`: re-mosaic a "truth" image (2×2-binned real RAW, full RGB per pixel)
//!   and score how well each demosaic rebuilds it (CPSNR, ΔE2000).

use crate::demosaic::{self, Cfa, Plane, Rgb};
use crate::raw::{self, ColorInfo, Raw};
use rayon::prelude::*;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Linear sRGB (Rec.709 primaries) → linear Rec.2020 (BT.2087).
const SRGB_TO_2020: [[f32; 3]; 3] = [
    [0.627_404, 0.329_282, 0.043_313_6],
    [0.069_097, 0.919_540, 0.011_361_2],
    [0.016_391_6, 0.088_013_2, 0.895_595],
];

fn mat(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Camera RGB (no WB) → WB, clip at sensor white, → linear sRGB.
fn cam_to_srgb(c: &ColorInfo, v: [f32; 3]) -> [f32; 3] {
    let wb = c.wb();
    let b = [(v[0] * wb[0]).min(1.0), (v[1] * wb[1]).min(1.0), (v[2] * wb[2]).min(1.0)];
    mat(&c.rgb_cam, b)
}

// ---------------------------------------------------------------- colour metrics

fn srgb_oetf(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// Linear sRGB (D65) → CIELAB (D65).
pub fn lab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| v.clamp(0.0, 1.0) as f64);
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
    let z = (0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / 1.088_83;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [(116.0 * fy - 16.0) as f32, (500.0 * (fx - fy)) as f32, (200.0 * (fy - fz)) as f32]
}

/// CIEDE2000 (Sharma 2005 reference formulation).
pub fn delta_e2000(l1: [f32; 3], l2: [f32; 3]) -> f32 {
    use std::f64::consts::PI;
    let (l1_, a1, b1) = (l1[0] as f64, l1[1] as f64, l1[2] as f64);
    let (l2_, a2, b2) = (l2[0] as f64, l2[1] as f64, l2[2] as f64);
    let c1 = (a1 * a1 + b1 * b1).sqrt();
    let c2 = (a2 * a2 + b2 * b2).sqrt();
    let cb = (c1 + c2) / 2.0;
    let g = 0.5 * (1.0 - (cb.powi(7) / (cb.powi(7) + 25f64.powi(7))).sqrt());
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = ((a1p * a1p + b1 * b1).sqrt(), (a2p * a2p + b2 * b2).sqrt());
    let hp = |b: f64, a: f64| {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            let h = b.atan2(a).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let (h1p, h2p) = (hp(b1, a1p), hp(b2, a2p));
    let dl = l2_ - l1_;
    let dc = c2p - c1p;
    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else if (h2p - h1p).abs() <= 180.0 {
        h2p - h1p
    } else if h2p - h1p > 180.0 {
        h2p - h1p - 360.0
    } else {
        h2p - h1p + 360.0
    };
    let dh = 2.0 * (c1p * c2p).sqrt() * (dhp.to_radians() / 2.0).sin();
    let lbp = (l1_ + l2_) / 2.0;
    let cbp = (c1p + c2p) / 2.0;
    let hbp = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * (hbp - 30.0).to_radians().cos() + 0.24 * (2.0 * hbp).to_radians().cos()
        + 0.32 * (3.0 * hbp + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hbp - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hbp - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (cbp.powi(7) / (cbp.powi(7) + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lbp - 50.0).powi(2) / (20.0 + (lbp - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cbp;
    let sh = 1.0 + 0.015 * cbp * t;
    let rt = -(2.0 * dtheta * PI / 180.0).sin() * rc;
    let v = (dl / sl).powi(2) + (dc / sc).powi(2) + (dh / sh).powi(2) + rt * (dc / sc) * (dh / sh);
    v.sqrt() as f32
}

// ---------------------------------------------------------------- resampling

/// Area (box) downscale so the long edge is ≤ `edge`. Never upscales.
fn resize_area(img: &Rgb, edge: usize) -> Rgb {
    let long = img.w.max(img.h);
    if long <= edge {
        return Rgb { w: img.w, h: img.h, data: img.data.clone() };
    }
    let s = long as f64 / edge as f64;
    let (ow, oh) = (((img.w as f64) / s).round() as usize, ((img.h as f64) / s).round() as usize);
    // 1-D weights: for each output index, (src index, weight) list.
    let weights = |n_in: usize, n_out: usize| -> Vec<Vec<(usize, f32)>> {
        let s = n_in as f64 / n_out as f64;
        (0..n_out)
            .map(|o| {
                let (a, b) = (o as f64 * s, (o as f64 + 1.0) * s);
                let mut v = Vec::new();
                let mut i = a.floor() as usize;
                while (i as f64) < b && i < n_in {
                    let w = (b.min(i as f64 + 1.0) - a.max(i as f64)) / s;
                    if w > 0.0 {
                        v.push((i, w as f32));
                    }
                    i += 1;
                }
                v
            })
            .collect()
    };
    let (wx, wy) = (weights(img.w, ow), weights(img.h, oh));
    // horizontal pass
    let mut tmp = vec![0f32; ow * img.h * 3];
    tmp.par_chunks_mut(ow * 3).enumerate().for_each(|(y, row)| {
        let src = &img.data[y * img.w * 3..(y + 1) * img.w * 3];
        for (ox, ws) in wx.iter().enumerate() {
            let mut acc = [0f32; 3];
            for &(i, w) in ws {
                for c in 0..3 {
                    acc[c] += src[i * 3 + c] * w;
                }
            }
            row[ox * 3..ox * 3 + 3].copy_from_slice(&acc);
        }
    });
    // vertical pass
    let mut out = vec![0f32; ow * oh * 3];
    out.par_chunks_mut(ow * 3).enumerate().for_each(|(oy, row)| {
        for &(i, w) in &wy[oy] {
            let src = &tmp[i * ow * 3..(i + 1) * ow * 3];
            for (d, s) in row.iter_mut().zip(src) {
                *d += s * w;
            }
        }
    });
    Rgb { w: ow, h: oh, data: out }
}

// ---------------------------------------------------------------- export

pub fn export_working(files: &[PathBuf], root: &Path, out: &Path, edge: usize, max: usize) {
    std::fs::create_dir_all(out).expect("create working dir");
    let idx = crate::spaced_indices(files.len(), max.min(files.len()));
    let mut index = String::from("[\n");
    let mut n = 0;
    for &i in &idx {
        let path = &files[i];
        let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        let t = Instant::now();
        let mut r = match Raw::open(path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("skip {rel}: {e}");
                continue;
            }
        };
        let info = r.info();
        let color = r.color();
        let (plane, _, _) = match r.unpack_plane() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skip {rel}: {e}");
                continue;
            }
        };
        let small = match plane.cfa {
            Cfa::Bayer => demosaic::bayer_half(&plane),
            Cfa::XTrans => demosaic::xtrans_third(&plane),
        };
        drop(plane);
        let mut lin = small;
        lin.data.par_chunks_mut(3).for_each(|p| {
            let s = cam_to_srgb(&color, [p[0], p[1], p[2]]);
            p.copy_from_slice(&mat(&SRGB_TO_2020, s));
        });
        let img = resize_area(&lin, edge);
        let mut bytes = vec![0u8; img.w * img.h * 8];
        bytes.par_chunks_mut(8).zip(img.data.par_chunks(3)).for_each(|(o, p)| {
            for c in 0..4 {
                let v = if c == 3 { 1.0 } else { p[c] };
                o[2 * c..2 * c + 2].copy_from_slice(&half::f16::from_f32(v).to_le_bytes());
            }
        });
        let name = format!("{:03}_{}.f16", n, path.file_stem().unwrap().to_string_lossy());
        std::fs::write(out.join(&name), &bytes).expect("write working image");
        let _ = write!(
            index,
            "{}  {{\"file\": \"{name}\", \"width\": {}, \"height\": {}, \"camera\": \"{} {}\", \"source\": \"{rel}\"}}",
            if n > 0 { ",\n" } else { "" },
            img.w,
            img.h,
            info.make,
            info.model
        );
        println!("  {name:<40} {}x{}  {:.0} ms", img.w, img.h, t.elapsed().as_secs_f64() * 1000.0);
        n += 1;
    }
    index.push_str("\n]\n");
    std::fs::write(out.join("index.json"), index).expect("write index");
    println!("wrote {n} working images to {}", out.display());
}

// ---------------------------------------------------------------- demosaic quality

const RGGB: [[u8; 6]; 6] = {
    let mut p = [[0u8; 6]; 6];
    let mut y = 0;
    while y < 6 {
        let mut x = 0;
        while x < 6 {
            p[y][x] = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            x += 1;
        }
        y += 1;
    }
    p
};

fn mosaic(truth: &Rgb) -> Plane {
    let (w, h) = (truth.w & !1, truth.h & !1);
    let mut data = vec![0f32; w * h];
    data.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let c = RGGB[y % 2][x % 2] as usize;
            row[x] = truth.data[(y * truth.w + x) * 3 + c];
        }
    });
    Plane { w, h, data, pattern: RGGB, period: 2, cfa: Cfa::Bayer }
}

/// Plain bilinear demosaic, as a floor for the comparison.
fn bilinear(p: &Plane) -> Rgb {
    let (w, h) = (p.w, p.h);
    let at = |y: isize, x: isize| {
        let y = y.clamp(0, h as isize - 1) as usize;
        let x = x.clamp(0, w as isize - 1) as usize;
        p.data[y * w + x]
    };
    let mut out = vec![0f32; w * h * 3];
    out.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let c = RGGB[y % 2][x % 2];
            let cross = (at(yi - 1, xi) + at(yi + 1, xi) + at(yi, xi - 1) + at(yi, xi + 1)) / 4.0;
            let diag = (at(yi - 1, xi - 1) + at(yi - 1, xi + 1) + at(yi + 1, xi - 1) + at(yi + 1, xi + 1)) / 4.0;
            let horiz = (at(yi, xi - 1) + at(yi, xi + 1)) / 2.0;
            let vert = (at(yi - 1, xi) + at(yi + 1, xi)) / 2.0;
            let v = at(yi, xi);
            let rgb = match c {
                0 => [v, cross, diag],
                2 => [diag, cross, v],
                _ if y % 2 == 0 => [horiz, v, vert], // G on an R row
                _ => [vert, v, horiz],               // G on a B row
            };
            row[x * 3..x * 3 + 3].copy_from_slice(&rgb);
        }
    });
    Rgb { w, h, data: out }
}

struct Score {
    cpsnr: f64,
    de_mean: f64,
    de_p99: f64,
}

/// Compare in display terms: camera RGB (already WB'd) → linear sRGB → sRGB OETF / Lab.
fn score(c: &ColorInfo, truth: &Rgb, test: &Rgb, border: usize) -> Score {
    let (w, h) = (test.w, test.h);
    let rows: Vec<(f64, Vec<f32>)> = (border..h - border)
        .into_par_iter()
        .map(|y| {
            let mut se = 0f64;
            let mut des = Vec::with_capacity(w);
            for x in border..w - border {
                let t = &truth.data[(y * truth.w + x) * 3..][..3];
                let s = &test.data[(y * w + x) * 3..][..3];
                let tl = mat(&c.rgb_cam, [t[0], t[1], t[2]]);
                let sl = mat(&c.rgb_cam, [s[0].clamp(0.0, 1.0), s[1].clamp(0.0, 1.0), s[2].clamp(0.0, 1.0)]);
                for k in 0..3 {
                    let d = (srgb_oetf(tl[k]) - srgb_oetf(sl[k])) as f64;
                    se += d * d;
                }
                des.push(delta_e2000(lab(tl), lab(sl)));
            }
            (se, des)
        })
        .collect();
    let mut se = 0f64;
    let mut des = Vec::new();
    for (s, d) in rows {
        se += s;
        des.extend(d);
    }
    let n = des.len() as f64 * 3.0;
    let mse = se / n;
    des.sort_by(|a, b| a.total_cmp(b));
    let mean = des.iter().map(|&v| v as f64).sum::<f64>() / des.len() as f64;
    let p99 = des[((des.len() as f64 * 0.99) as usize).min(des.len() - 1)] as f64;
    Score { cpsnr: 10.0 * (1.0 / mse).log10(), de_mean: mean, de_p99: p99 }
}

pub fn demosaic_quality(files: &[PathBuf], root: &Path, n: usize, out: &Path, label: &str) {
    const LIBRAW: [(&str, i32); 7] =
        [("LibRaw linear", 0), ("LibRaw VNG", 1), ("LibRaw PPG", 2), ("LibRaw AHD", 3), ("LibRaw DCB", 4), ("LibRaw DHT", 11), ("LibRaw AAHD", 12)];
    let mut names: Vec<&str> = vec!["bilinear (tự viết)", "MHC (tự viết), mosaic đã WB", "MHC (tự viết), mosaic chưa WB"];
    names.extend(LIBRAW.iter().map(|x| x.0));
    let mut per: Vec<Vec<Score>> = (0..names.len()).map(|_| Vec::new()).collect();
    let mut used = Vec::new();

    // Bayer files only, spread over the set.
    let bayer: Vec<&PathBuf> = files
        .iter()
        .filter(|p| {
            let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            e != "raf"
        })
        .collect();
    let idx = crate::spaced_indices(bayer.len(), n.min(bayer.len()));
    for &i in &idx {
        let path = bayer[i];
        let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        let Ok(mut r) = Raw::open(path) else { continue };
        let info = r.info();
        let color = r.color();
        let Ok((plane, _, _)) = r.unpack_plane() else { continue };
        if plane.cfa != Cfa::Bayer {
            continue;
        }
        let wb = color.wb();
        // Truth: 2×2-binned image, WB applied, clipped at white (what a demosaic would see).
        let mut truth = demosaic::bayer_half(&plane);
        drop(plane);
        // D3_TRUTH_BIN=4: bin 4×4 instead of 2×2 → less sensor noise in the truth image.
        if std::env::var("D3_TRUTH_BIN").as_deref() == Ok("4") {
            truth = resize_area(&truth, truth.w.max(truth.h) / 2);
        }
        let full_w = truth.w;
        truth.w &= !1;
        truth.h &= !1;
        let mut t2 = vec![0f32; truth.w * truth.h * 3];
        t2.par_chunks_mut(truth.w * 3).enumerate().for_each(|(y, row)| {
            for x in 0..truth.w {
                for c in 0..3 {
                    row[x * 3 + c] = (truth.data[(y * full_w + x) * 3 + c] * wb[c]).min(1.0);
                }
            }
        });
        truth.data = t2;
        let m = mosaic(&truth);
        print!("  {rel} ({}x{})", m.w, m.h);
        let t = Instant::now();

        let mut results: Vec<Rgb> = Vec::new();
        results.push(bilinear(&m));
        results.push(demosaic::bayer_mhc(&m));
        // MHC on the un-white-balanced mosaic (what D1b does today), WB applied afterwards.
        let mut raw_m = Plane { w: m.w, h: m.h, data: m.data.clone(), pattern: RGGB, period: 2, cfa: Cfa::Bayer };
        raw_m.data.par_chunks_mut(m.w).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                *v /= wb[RGGB[y % 2][x % 2] as usize];
            }
        });
        let mut mhc_raw = demosaic::bayer_mhc(&raw_m);
        drop(raw_m);
        mhc_raw.data.par_chunks_mut(3).for_each(|p| {
            for c in 0..3 {
                p[c] *= wb[c];
            }
        });
        results.push(mhc_raw);
        let mosaic16: Vec<u16> = m.data.iter().map(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16).collect();
        for &(_, q) in &LIBRAW {
            let mut buf = mosaic16.clone();
            match raw::libraw_demosaic_buffer(&mut buf, m.w as u16, m.h as u16, q) {
                Ok(o) => {
                    let mut data: Vec<f32> = o.iter().map(|&v| v as f32 / 65535.0).collect();
                    // LibRaw rescales channels internally: fit one gain per channel to the mosaic samples.
                    let mut num = [0f64; 3];
                    let mut den = [0f64; 3];
                    for y in (8..m.h - 8).step_by(3) {
                        for x in (8..m.w - 8).step_by(3) {
                            let c = RGGB[y % 2][x % 2] as usize;
                            let o = data[(y * m.w + x) * 3 + c] as f64;
                            num[c] += o * m.data[y * m.w + x] as f64;
                            den[c] += o * o;
                        }
                    }
                    let g: Vec<f32> = (0..3).map(|c| if den[c] > 0.0 { (num[c] / den[c]) as f32 } else { 1.0 }).collect();
                    data.par_chunks_mut(3).for_each(|p| {
                        for c in 0..3 {
                            p[c] *= g[c];
                        }
                    });
                    results.push(Rgb { w: m.w, h: m.h, data });
                }
                Err(e) => {
                    eprintln!("\n    LibRaw q={q}: {e}");
                    results.push(Rgb { w: m.w, h: m.h, data: vec![0.0; m.w * m.h * 3] });
                }
            }
        }
        for (k, img) in results.iter().enumerate() {
            per[k].push(score(&color, &truth, img, 8));
        }
        println!("  {:.1} s", t.elapsed().as_secs_f64());
        used.push(format!("{rel} ({} {})", info.make, info.model));
    }

    let mut s = String::new();
    let _ = writeln!(s, "# Chất lượng demosaic — {label}\n");
    let _ = writeln!(
        s,
        "Ảnh chuẩn = ảnh RAW thật gộp 2×2 (đủ R, G, B mỗi điểm), đã nhân WB as-shot, cắt ở mức trắng. \
         Ghép lại thành mosaic RGGB rồi cho từng thuật toán dựng lại. So sau ma trận camera → sRGB, bỏ viền 8 px.\n"
    );
    let _ = writeln!(s, "Lưu ý: ảnh gộp 2×2 mịn hơn ảnh thật (đã lọc thông thấp), nên số tuyệt đối đẹp hơn thực tế; thứ hạng giữa các thuật toán mới là điều đáng tin.\n");
    let _ = writeln!(s, "Ảnh ({}): {}\n", used.len(), used.join(" · "));
    let _ = writeln!(s, "| Thuật toán | CPSNR dB (TB) | CPSNR dB (min) | ΔE2000 TB | ΔE2000 P99 (TB các ảnh) | ΔE2000 P99 (max) |");
    let _ = writeln!(s, "|---|---:|---:|---:|---:|---:|");
    for (k, name) in names.iter().enumerate() {
        let v = &per[k];
        if v.is_empty() {
            continue;
        }
        let avg = |f: &dyn Fn(&Score) -> f64| v.iter().map(f).sum::<f64>() / v.len() as f64;
        let min_ps = v.iter().map(|x| x.cpsnr).fold(f64::INFINITY, f64::min);
        let max_p99 = v.iter().map(|x| x.de_p99).fold(0.0, f64::max);
        let _ = writeln!(
            s,
            "| {name} | {:.2} | {:.2} | {:.3} | {:.2} | {:.2} |",
            avg(&|x| x.cpsnr),
            min_ps,
            avg(&|x| x.de_mean),
            avg(&|x| x.de_p99),
            max_p99
        );
    }
    std::fs::create_dir_all(out).unwrap();
    let path = out.join(format!("demosaic-quality-{label}.md"));
    std::fs::write(&path, &s).unwrap();
    println!("\n{s}\nwrote {}", path.display());
}
