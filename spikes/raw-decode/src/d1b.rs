//! Spike D1b driver: own demosaic vs LibRaw, X-Trans paths, DCT-scaled JPEG decode.

use crate::demosaic::{self, Cfa};
use crate::raw::Raw;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

#[derive(Default)]
struct R {
    rel: String,
    model: String,
    mp: f64,
    cfa: String,
    error: Option<String>,
    unpack: f64,
    plane: f64,
    own_half: f64,
    own_half_dims: (usize, usize),
    libraw_half: f64,
    own_full: Option<f64>,       // Bayer MHC: unpack + plane + demosaic
    xtrans_1pass: Option<f64>,   // LibRaw full, Markesteijn 1-pass (user_qual 2)
    baseline_full: Option<f64>,  // LibRaw full AHD / 3-pass from the earlier run
    jpeg_edge: u32,
    jpeg_full_ms: f64,
    jpeg_320_ms: f64,
    jpeg_2048_ms: f64,
}

/// DCT-scaled decode: smallest IDCT scale whose output long edge >= `min_edge`.
fn jpeg_scaled(bytes: &[u8], min_edge: u16) -> Result<(f64, u16, u16), String> {
    let t = Instant::now();
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    d.read_info().map_err(|e| e.to_string())?;
    let info = d.info().ok_or("no jpeg info")?;
    let (w, h) = (info.width, info.height);
    let (rw, rh) = if w >= h {
        (min_edge, ((min_edge as u32 * h as u32) / w as u32) as u16)
    } else {
        (((min_edge as u32 * w as u32) / h as u32) as u16, min_edge)
    };
    let (ow, oh) = d.scale(rw.max(1), rh.max(1)).map_err(|e| e.to_string())?;
    let px = d.decode().map_err(|e| e.to_string())?;
    std::hint::black_box(&px);
    Ok((ms(t), ow, oh))
}

/// Debug view: gray-world WB + gamma 2.2, 8-bit PNG. Only for eyeballing correctness.
fn dump_png(img: &demosaic::Rgb, crop: Option<(usize, usize)>, path: &Path) {
    let (x0, y0, w, h) = match crop {
        Some((cw, ch)) => ((img.w.saturating_sub(cw)) / 2, (img.h.saturating_sub(ch)) / 2, cw.min(img.w), ch.min(img.h)),
        None => (0, 0, img.w, img.h),
    };
    let mut mean = [0f64; 3];
    for px in img.data.chunks_exact(3) {
        for c in 0..3 {
            mean[c] += px[c] as f64;
        }
    }
    let gain: Vec<f64> = (0..3).map(|c| mean[1] / mean[c].max(1e-9)).collect();
    let avg_g = mean[1] / (img.w * img.h) as f64;
    let expo = 0.18 / avg_g.max(1e-6);
    let mut buf = image::RgbImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let i = ((y + y0) * img.w + x + x0) * 3;
            let px: [u8; 3] = std::array::from_fn(|c| {
                let v = (img.data[i + c] as f64 * gain[c] * expo).clamp(0.0, 1.0);
                (v.powf(1.0 / 2.2) * 255.0).round() as u8
            });
            buf.put_pixel(x as u32, y as u32, image::Rgb(px));
        }
    }
    let _ = buf.save(path);
}

fn jpeg_full(bytes: &[u8]) -> Result<f64, String> {
    let t = Instant::now();
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    let px = d.decode().map_err(|e| e.to_string())?;
    std::hint::black_box(&px);
    Ok(ms(t))
}

/// Reads `file` and `full_ms` columns from an earlier raw-decode CSV (keyed by file name).
fn load_baseline(csv: &Path) -> HashMap<String, f64> {
    let mut m = HashMap::new();
    let Ok(text) = std::fs::read_to_string(csv) else { return m };
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let Some(fi) = header.iter().position(|h| *h == "full_ms") else { return m };
    for l in lines {
        // first field is quoted file path; remaining simple fields (model quoted too)
        let mut fields = vec![];
        let mut cur = String::new();
        let mut q = false;
        for ch in l.chars() {
            match ch {
                '"' => q = !q,
                ',' if !q => fields.push(std::mem::take(&mut cur)),
                _ => cur.push(ch),
            }
        }
        fields.push(cur);
        if let (Some(f), Some(v)) = (fields.first(), fields.get(fi)) {
            if let Ok(x) = v.parse::<f64>() {
                let name = Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                m.insert(name, x);
            }
        }
    }
    m
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((p / 100.0) * (s.len() - 1) as f64).round() as usize]
}

/// Full own decode of one Bayer file (open + unpack + plane + MHC). Returns megapixels.
fn own_full_once(path: &Path) -> Option<f64> {
    let mut raw = Raw::open(path).ok()?;
    let (plane, _, _) = raw.unpack_plane().ok()?;
    drop(raw); // free LibRaw buffers before allocating the RGB output
    if plane.cfa != Cfa::Bayer {
        return None;
    }
    let mp = plane.w as f64 * plane.h as f64 / 1e6;
    let full = demosaic::bayer_mhc(&plane);
    std::hint::black_box(&full.data);
    Some(mp)
}

/// Export throughput with K images in flight: K worker threads pull files from a queue;
/// each file's demosaic still uses the global rayon pool. Returns (images/s, MP/s).
fn pipeline(files: &[PathBuf], k: usize) -> (f64, f64) {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let done = Mutex::new((0usize, 0f64));
    let t = Instant::now();
    std::thread::scope(|sc| {
        for _ in 0..k {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                if let Some(mp) = own_full_once(f) {
                    let mut d = done.lock().unwrap();
                    d.0 += 1;
                    d.1 += mp;
                }
            });
        }
    });
    let secs = t.elapsed().as_secs_f64();
    let (n, mp) = *done.lock().unwrap();
    (n as f64 / secs, mp / secs)
}

pub fn run(files: &[PathBuf], root: &Path, out: &Path, label: &str, baseline_csv: Option<&Path>) {
    let base = baseline_csv.map(load_baseline).unwrap_or_default();
    let mut rows = vec![];
    for (i, path) in files.iter().enumerate() {
        let mut r = R { rel: path.strip_prefix(root).unwrap_or(path).display().to_string(), ..Default::default() };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        r.baseline_full = base.get(&name).copied();
        eprint!("\r[{}/{}] {:<60}", i + 1, files.len(), r.rel);

        // Own path: unpack -> plane -> half/third (and MHC full for Bayer)
        let res = Raw::open(path).and_then(|mut raw| {
            let info = raw.info();
            let (plane, unpack, plane_ms) = raw.unpack_plane()?;
            Ok((info, plane, unpack, plane_ms))
        });
        match res {
            Err(e) => r.error = Some(e),
            Ok((info, plane, unpack, plane_ms)) => {
                r.model = format!("{} {}", info.make, info.model);
                r.mp = plane.w as f64 * plane.h as f64 / 1e6;
                r.unpack = unpack;
                r.plane = plane_ms;
                r.cfa = format!("{:?}", plane.cfa);
                let t = Instant::now();
                let half = if plane.cfa == Cfa::XTrans { demosaic::xtrans_third(&plane) } else { demosaic::bayer_half(&plane) };
                r.own_half = ms(t);
                r.own_half_dims = (half.w, half.h);
                let dump = std::env::var_os("D1B_DUMP").map(PathBuf::from);
                let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if let Some(d) = &dump {
                    dump_png(&half, None, &d.join(format!("{stem}_half.png")));
                }
                drop(half);
                if plane.cfa == Cfa::Bayer {
                    let t = Instant::now();
                    let full = demosaic::bayer_mhc(&plane);
                    std::hint::black_box(&full.data);
                    if let Some(d) = &dump {
                        dump_png(&full, Some((800, 800)), &d.join(format!("{stem}_mhc_crop.png")));
                    }
                    r.own_full = Some(unpack + plane_ms + ms(t));
                }
            }
        }
        // LibRaw half-size on the same file (same run, for a fair comparison)
        if let Ok(mut raw) = Raw::open(path) {
            if let Ok((u, p, _)) = raw.decode_timed(true, -1, false) {
                r.libraw_half = u + p;
            }
        }
        // X-Trans: LibRaw full-size with the 1-pass Markesteijn path
        if r.cfa == "XTrans" {
            if let Ok(mut raw) = Raw::open(path) {
                if let Ok((u, p, _)) = raw.decode_timed(false, 2, false) {
                    r.xtrans_1pass = Some(u + p);
                }
            }
        }
        // Largest embedded JPEG: full decode vs DCT-scaled decode
        if let Ok(mut raw) = Raw::open(path) {
            if let Ok(bytes) = raw.largest_thumb() {
                if bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
                    if let Ok(t) = jpeg_full(&bytes) {
                        r.jpeg_full_ms = t;
                    }
                    if let Ok((t, w, h)) = jpeg_scaled(&bytes, 320) {
                        r.jpeg_320_ms = t;
                        let _ = (w, h);
                    }
                    if let Ok((t, _, _)) = jpeg_scaled(&bytes, 2048) {
                        r.jpeg_2048_ms = t;
                    }
                    let mut d = jpeg_decoder::Decoder::new(Cursor::new(&bytes));
                    if d.read_info().is_ok() {
                        if let Some(info) = d.info() {
                            r.jpeg_edge = info.width.max(info.height) as u32;
                        }
                    }
                }
            }
        }
        rows.push(r);
    }
    eprintln!();

    // Export pipeline: Bayer files only, K = 1..3 images in flight.
    let bayer: Vec<PathBuf> = files.iter().zip(&rows).filter(|(_, r)| r.own_full.is_some()).map(|(f, _)| f.clone()).collect();
    let mut pipe = vec![];
    for k in 1..=3 {
        eprintln!("pipeline k={k} on {} Bayer files...", bayer.len());
        pipe.push((k, pipeline(&bayer, k)));
    }

    let mut md = report(&rows, label, files.len());
    let _ = writeln!(md, "\n## Xuất theo đường ống (Bayer, {} file, nhiều ảnh cùng lúc)\n", bayer.len());
    let _ = writeln!(md, "| Số ảnh cùng lúc | ảnh/s (bộ mẫu) | MP/s | Quy đổi @45 MP | Ngân sách ≥ 1 ảnh/s |\n|---|---|---|---|---|");
    for (k, (ips, mpps)) in &pipe {
        let _ = writeln!(md, "| {k} | {ips:.2} | {mpps:.1} | **{:.2} ảnh/s** | {} |", mpps / 45.0, if mpps / 45.0 >= 1.0 { "✅" } else { "❌" });
    }
    let _ = writeln!(md, "\nGồm cả open + unpack + mặt phẳng + MHC; chưa gồm toán màu, resize, encode.");
    std::fs::create_dir_all(out).unwrap();
    let path = out.join(format!("d1b-{label}.md"));
    std::fs::write(&path, &md).unwrap();
    println!("{md}\nwrote {}", path.display());
}

fn report(rows: &[R], label: &str, n: usize) -> String {
    let ok: Vec<&R> = rows.iter().filter(|r| r.error.is_none()).collect();
    let mut s = String::new();
    let _ = writeln!(s, "# Spike D1b — demosaic tự viết · `{label}`\n");
    let _ = writeln!(s, "{n} file, {} xử lý được, {} luồng rayon. Thời gian tính từ sau khi mở file (không gồm `open`). \"Tự viết\" = LibRaw chỉ `unpack`, phần còn lại bằng Rust song song.\n", ok.len(), rayon::current_num_threads());

    // Develop open (half)
    let own_open: Vec<f64> = ok.iter().map(|r| r.unpack + r.plane + r.own_half).collect();
    let lib_open: Vec<f64> = ok.iter().map(|r| r.libraw_half).filter(|x| *x > 0.0).collect();
    let big: Vec<&&R> = ok.iter().filter(|r| r.mp >= 40.0).collect();
    let own_open_big: Vec<f64> = big.iter().map(|r| r.unpack + r.plane + r.own_half).collect();
    // Export (Bayer full)
    let own_full: Vec<f64> = ok.iter().filter_map(|r| r.own_full).collect();
    let mp_bayer: f64 = ok.iter().filter(|r| r.own_full.is_some()).map(|r| r.mp).sum();
    let secs_bayer: f64 = own_full.iter().sum::<f64>() / 1000.0;
    let mpps = mp_bayer / secs_bayer; // megapixels per second, internal parallelism only

    let _ = writeln!(s, "## So với ngân sách\n");
    let _ = writeln!(s, "| Thao tác | Ngân sách | LibRaw | Tự viết | Kết quả |\n|---|---|---|---|---|");
    let _ = writeln!(s, "| Mở Develop cache nguội (ảnh làm việc) | < 1200 ms | trung vị {:.0} · P95 {:.0} ms | trung vị {:.0} · P95 {:.0} ms · máy ≥ 40 MP: tối đa {:.0} ms | {} |",
        pct(&lib_open, 50.0), pct(&lib_open, 95.0), pct(&own_open, 50.0), pct(&own_open, 95.0), pct(&own_open_big, 100.0),
        if pct(&own_open, 95.0) < 1200.0 { "✅ đạt" } else { "❌ không đạt" });
    let _ = writeln!(s, "| Xuất full-size, chỉ giải mã (Bayer) | ≥ 1 ảnh/s @45 MP | (lần 2: ~0,24 ảnh/s) | {:.1} MP/s → **{:.2} ảnh/s @45 MP** (song song trong 1 ảnh) | {} |\n",
        mpps, mpps / 45.0, if mpps / 45.0 >= 1.0 { "✅ đạt" } else { "❌ không đạt" });

    let _ = writeln!(s, "## Theo dòng máy (ms)\n");
    let _ = writeln!(s, "| Dòng máy | MP | CFA | unpack | → mặt phẳng f32 | → ảnh làm việc (kích thước) | **Mở Develop tự viết** | Mở Develop LibRaw | **Full tự viết** | Full LibRaw lần 2 | X-Trans LibRaw 1-pass |\n|---|---|---|---|---|---|---|---|---|---|---|");
    let mut models: Vec<&str> = ok.iter().map(|r| r.model.as_str()).collect();
    models.sort();
    models.dedup();
    for m in models {
        let rs: Vec<&&R> = ok.iter().filter(|r| r.model == m).collect();
        let f = rs[0];
        let med = |g: &dyn Fn(&R) -> Option<f64>| pct(&rs.iter().filter_map(|r| g(r)).collect::<Vec<_>>(), 50.0);
        let fmt = |x: f64| if x.is_finite() { format!("{x:.0}") } else { "—".into() };
        let _ = writeln!(s, "| {m} | {:.0} | {} | {} | {} | {} ({}×{}) | **{}** | {} | **{}** | {} | {} |",
            f.mp, f.cfa,
            fmt(med(&|r| Some(r.unpack))), fmt(med(&|r| Some(r.plane))), fmt(med(&|r| Some(r.own_half))), f.own_half_dims.0, f.own_half_dims.1,
            fmt(med(&|r| Some(r.unpack + r.plane + r.own_half))), fmt(med(&|r| (r.libraw_half > 0.0).then_some(r.libraw_half))),
            fmt(med(&|r| r.own_full)), fmt(med(&|r| r.baseline_full)), fmt(med(&|r| r.xtrans_1pass)));
    }

    let _ = writeln!(s, "\n## JPEG nhúng lớn nhất: decode toàn ảnh vs decode thu nhỏ theo DCT (ms, crate `jpeg-decoder`)\n");
    let _ = writeln!(s, "| Dòng máy | Cạnh dài | Toàn ảnh | → ≥ 320 px | → ≥ 2048 px |\n|---|---|---|---|---|");
    let mut seen = std::collections::HashSet::new();
    for r in rows.iter().filter(|r| r.jpeg_edge > 0) {
        if seen.insert(r.model.clone()) {
            let _ = writeln!(s, "| {} | {} | {:.0} | {:.0} | {:.0} |", r.model, r.jpeg_edge, r.jpeg_full_ms, r.jpeg_320_ms, r.jpeg_2048_ms);
        }
    }

    let errs: Vec<&R> = rows.iter().filter(|r| r.error.is_some()).collect();
    let _ = writeln!(s, "\n## Không xử lý được bằng đường tự viết ({})\n", errs.len());
    for r in &errs {
        let _ = writeln!(s, "- `{}`: {}", r.rel, r.error.as_deref().unwrap_or(""));
    }
    let _ = writeln!(s, "\n## Lưu ý\n");
    let _ = writeln!(s, "- Ảnh làm việc tự viết: Bayer gộp 2×2 (½ cạnh), X-Trans siêu điểm 3×3 (⅓ cạnh). Chưa gồm WB/ma trận màu/f16/zstd.");
    let _ = writeln!(s, "- Full tự viết = unpack + mặt phẳng + Malvar–He–Cutler, song song theo hàng trong một ảnh. Chất lượng so với AHD **chưa đánh giá**, để D3.");
    let _ = writeln!(s, "- \"Full LibRaw lần 2\" lấy từ lần chạy đa hãng trước (AHD; X-Trans là Markesteijn 3-pass).");
    s
}
