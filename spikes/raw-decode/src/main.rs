//! Phase 0 spike D1 — LibRaw decode timings.
//!
//! Usage: raw-decode <input_dir> [--half N] [--full N] [--label NAME] [--out DIR]
//!        raw-decode <input_dir> --export-working <dir> [--edge 2560] [--max 40]   (D3)
//!        raw-decode <input_dir> --demosaic-quality N [--label NAME]             (D3)
//!
//! Passes (read-only on the input directory):
//!   1. per-file, sequential: open, embedded thumbnail, JPEG decode, resize to 320 px
//!   2. import throughput, parallel: same work across all files (images/s)
//!   3. half-size demosaic on N evenly spaced files
//!   4. full-size demosaic on N evenly spaced files

mod d1b;
mod demosaic;
mod ffi;
mod raw;
mod working;

use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

const RAW_EXT: &[&str] = &[
    "arw", "cr2", "cr3", "nef", "nrw", "raf", "dng", "rw2", "orf", "pef", "srw", "3fr", "iiq", "rwl",
];
const THUMB_EDGE: u32 = 320;
const PREVIEW_TARGET: u32 = 2048;

// Budgets from docs/design/01-architecture.md (performance table) and 03-planning.md (D1).
const BUDGET_PREVIEW_MS: f64 = 50.0;
const BUDGET_IMPORT_IPS: f64 = 30.0;
const BUDGET_DEVELOP_COLD_MS: f64 = 1200.0;
const BUDGET_EXPORT_IPS: f64 = 1.0;

struct Args {
    input: PathBuf,
    half: usize,
    full: usize,
    label: String,
    out: PathBuf,
    /// If > 0: only run a full-size demosaic comparison on this many files, then exit.
    demosaic_bench: usize,
    /// Run spike D1b (own demosaic) instead of the D1 passes.
    d1b: bool,
    /// Earlier raw-decode CSV used as LibRaw full-size baseline in D1b.
    baseline: Option<PathBuf>,
    /// D3: write Rec.2020 linear f16 working images here, then exit.
    export_working: Option<PathBuf>,
    /// D3: long edge of exported working images.
    edge: usize,
    /// D3: max number of files to export.
    max: usize,
    /// D3: if > 0, score demosaic quality on this many Bayer files, then exit.
    demosaic_quality: usize,
}

/// Full-size unpack vs process split for several LibRaw demosaic algorithms.
fn demosaic_bench(files: &[PathBuf], n: usize, out: &Path, label: &str) {
    let algos: &[(i32, &str, bool)] = &[
        (0, "linear", false), (1, "VNG", false), (2, "PPG", false), (3, "AHD (mặc định)", false),
        (4, "DCB", false), (11, "DHT", false), (12, "AAHD", false),
        (0, "linear · hậu xử lý tối thiểu", true), (2, "PPG · hậu xử lý tối thiểu", true), (3, "AHD · hậu xử lý tối thiểu", true),
    ];
    let idx = spaced_indices(files.len(), n);
    let mut s = format!("# Spike D1 — so sánh demosaic full-size · `{label}`\n\n{} file, tuần tự, 16-bit, WB máy. Thời gian là trung vị (ms). \"Hậu xử lý tối thiểu\" = tắt ma trận màu, gamma, tự cân sáng của LibRaw (phần `pa-color` sẽ tự làm).\n\n| Thuật toán | unpack | process (demosaic + màu) | Tổng | So với AHD |\n|---|---|---|---|---|\n", idx.len());
    let mut rows = vec![];
    for &(q, name, minimal) in algos {
        let (mut u, mut p) = (vec![], vec![]);
        for &i in &idx {
            if let Ok(mut r) = raw::Raw::open(&files[i]) {
                if let Ok((um, pm, _)) = r.decode_timed(false, q, minimal) {
                    u.push(um);
                    p.push(pm);
                }
            }
        }
        println!("  {name:<16} unpack {:>6.0} ms  process {:>6.0} ms", pct(&u, 50.0), pct(&p, 50.0));
        rows.push((name, pct(&u, 50.0), pct(&p, 50.0)));
    }
    let ahd = rows.iter().find(|r| r.0 == "AHD (mặc định)").map(|r| r.1 + r.2).unwrap_or(f64::NAN);
    for (name, u, p) in rows {
        let _ = writeln!(s, "| {name} | {u:.0} | {p:.0} | {:.0} | {:.0}% |", u + p, (u + p) / ahd * 100.0);
    }
    std::fs::create_dir_all(out).unwrap();
    let path = out.join(format!("demosaic-{label}.md"));
    std::fs::write(&path, &s).unwrap();
    println!("\n{s}\nwrote {}", path.display());
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut a = Args {
        input: PathBuf::new(),
        half: 20,
        full: 5,
        label: "run".into(),
        out: PathBuf::from("results"),
        demosaic_bench: 0,
        d1b: false,
        baseline: None,
        export_working: None,
        edge: 2560,
        max: 40,
        demosaic_quality: 0,
    };
    let mut input = None;
    while let Some(x) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("missing value for {name}"));
        match x.as_str() {
            "--half" => a.half = val("--half")?.parse().map_err(|e| format!("--half: {e}"))?,
            "--full" => a.full = val("--full")?.parse().map_err(|e| format!("--full: {e}"))?,
            "--label" => a.label = val("--label")?,
            "--d1b" => a.d1b = true,
            "--baseline" => a.baseline = Some(PathBuf::from(val("--baseline")?)),
            "--demosaic-bench" => a.demosaic_bench = val("--demosaic-bench")?.parse().map_err(|e| format!("--demosaic-bench: {e}"))?,
            "--out" => a.out = PathBuf::from(val("--out")?),
            "--export-working" => a.export_working = Some(PathBuf::from(val("--export-working")?)),
            "--edge" => a.edge = val("--edge")?.parse().map_err(|e| format!("--edge: {e}"))?,
            "--max" => a.max = val("--max")?.parse().map_err(|e| format!("--max: {e}"))?,
            "--demosaic-quality" => a.demosaic_quality = val("--demosaic-quality")?.parse().map_err(|e| format!("--demosaic-quality: {e}"))?,
            "-h" | "--help" => return Err(String::new()),
            _ if input.is_none() => input = Some(PathBuf::from(x)),
            _ => return Err(format!("unexpected argument: {x}")),
        }
    }
    a.input = input.ok_or("missing <input_dir>")?;
    Ok(a)
}

#[derive(Default, Clone)]
struct Row {
    rel: String,
    model: String,
    error: Option<String>,
    width: u32,
    height: u32,
    flip: i32,
    iso: f32,
    thumb_count: usize,
    thumbs: String,
    smart_w: u16,
    smart_h: u16,
    smart_ms: f64,
    thumb_w: u16,
    thumb_h: u16,
    thumb_kb: f64,
    thumb_is_jpeg: bool,
    open_ms: f64,
    thumb_ms: f64,
    jpeg_ms: f64,
    resize_ms: f64,
    half_ms: Option<f64>,
    half_dims: Option<(u32, u32)>,
    full_ms: Option<f64>,
    unpack_ms: Option<f64>,
    full_dims: Option<(u32, u32)>,
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn find_raws(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| RAW_EXT.contains(&e.to_ascii_lowercase().as_str()))
        })
        .collect();
    v.sort();
    v
}

/// Embedded thumbnail -> decoded JPEG -> 320 px thumbnail. Returns (jpeg_ms, resize_ms).
fn make_thumbnail(bytes: &[u8]) -> Result<(f64, f64), String> {
    let t = Instant::now();
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        .map_err(|e| format!("jpeg decode: {e}"))?;
    let jpeg_ms = ms(t);
    let t = Instant::now();
    let small = img.thumbnail(THUMB_EDGE, THUMB_EDGE);
    std::hint::black_box(&small);
    Ok((jpeg_ms, ms(t)))
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 2 && b[0] == 0xFF && b[1] == 0xD8
}

/// Pass 1: sequential, per-file latency.
fn pass_preview(path: &Path, root: &Path) -> Row {
    let mut row = Row {
        rel: path.strip_prefix(root).unwrap_or(path).display().to_string(),
        ..Default::default()
    };
    let t = Instant::now();
    let mut raw = match raw::Raw::open(path) {
        Ok(r) => r,
        Err(e) => {
            row.error = Some(format!("open: {e}"));
            return row;
        }
    };
    row.open_ms = ms(t);
    let info = raw.info();
    row.model = format!("{} {}", info.make, info.model);
    row.width = info.width;
    row.height = info.height;
    row.flip = info.flip;
    row.iso = info.iso;
    let list = raw.thumb_list();
    row.thumb_count = list.len();
    let mut dims: Vec<(u16, u16)> = list.iter().map(|t| (t.width, t.height)).collect();
    dims.sort_by_key(|d| d.0 as u32 * d.1 as u32);
    row.thumbs = dims.iter().map(|(w, h)| format!("{w}x{h}")).collect::<Vec<_>>().join(" ");
    // "Smart" import path: smallest embedded preview >= 320 px, then decode + resize.
    if let Ok(mut r2) = raw::Raw::open(path) {
        let t = Instant::now();
        if let Ok((_, w, h, b)) = r2.unpack_thumb_at_least(THUMB_EDGE as u16) {
            if is_jpeg(b) && make_thumbnail(b).is_ok() {
                row.smart_ms = ms(t);
                row.smart_w = w;
                row.smart_h = h;
            }
        }
    }

    let t = Instant::now();
    let (w, h, bytes) = match raw.unpack_thumb() {
        Ok(x) => x,
        Err(e) => {
            row.error = Some(format!("thumb: {e}"));
            return row;
        }
    };
    row.thumb_ms = ms(t);
    row.thumb_w = w;
    row.thumb_h = h;
    row.thumb_kb = bytes.len() as f64 / 1024.0;
    row.thumb_is_jpeg = is_jpeg(bytes);
    if row.thumb_is_jpeg {
        match make_thumbnail(bytes) {
            Ok((j, r)) => {
                row.jpeg_ms = j;
                row.resize_ms = r;
            }
            Err(e) => row.error = Some(e),
        }
    } else {
        row.error = Some("embedded thumbnail is not JPEG (bitmap) — needs separate path".into());
    }
    row
}

/// Pass 2 unit of work: what the import job does per file (minus WebP encode + DB write).
fn import_one(path: &Path) -> bool {
    let Ok(mut raw) = raw::Raw::open(path) else { return false };
    let Ok((_, _, bytes)) = raw.unpack_thumb() else { return false };
    is_jpeg(bytes) && make_thumbnail(bytes).is_ok()
}

fn import_one_smart(path: &Path) -> bool {
    let Ok(mut raw) = raw::Raw::open(path) else { return false };
    let Ok((_, _, _, bytes)) = raw.unpack_thumb_at_least(THUMB_EDGE as u16) else { return false };
    is_jpeg(bytes) && make_thumbnail(bytes).is_ok()
}

fn decode_one(path: &Path, half: bool) -> Result<(f64, (u32, u32)), String> {
    let mut raw = raw::Raw::open(path)?;
    let t = Instant::now();
    let dims = raw.decode(half)?;
    Ok((ms(t), dims))
}

fn spaced_indices(n: usize, k: usize) -> Vec<usize> {
    if n == 0 || k == 0 {
        return vec![];
    }
    let k = k.min(n);
    (0..k).map(|i| i * n / k).collect()
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((p / 100.0) * (s.len() - 1) as f64).round() as usize;
    s[i]
}

fn verdict(ok: bool) -> &'static str {
    if ok { "✅ đạt" } else { "❌ không đạt" }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprintln!("usage: raw-decode <input_dir> [--half N] [--full N] [--label NAME] [--out DIR]");
            std::process::exit(2);
        }
    };

    let files = find_raws(&args.input);
    let threads = rayon::current_num_threads();
    println!("LibRaw {} ({} cameras) | {} RAW files | {} threads", raw::version(), raw::camera_count(), files.len(), threads);
    if files.is_empty() {
        eprintln!("no RAW files under {}", args.input.display());
        std::process::exit(1);
    }
    if let Some(dir) = &args.export_working {
        working::export_working(&files, &args.input, dir, args.edge, args.max);
        return;
    }
    if args.demosaic_quality > 0 {
        working::demosaic_quality(&files, &args.input, args.demosaic_quality, &args.out, &args.label);
        return;
    }
    if args.d1b {
        d1b::run(&files, &args.input, &args.out, &args.label, args.baseline.as_deref());
        return;
    }
    if args.demosaic_bench > 0 {
        demosaic_bench(&files, args.demosaic_bench, &args.out, &args.label);
        return;
    }

    // Pass 1
    println!("[1/4] per-file preview (sequential)...");
    let mut rows: Vec<Row> = files.iter().map(|p| pass_preview(p, &args.input)).collect();

    // Pass 2
    println!("[2/4] import throughput (parallel, {threads} threads)...");
    let t = Instant::now();
    let ok_import = files.par_iter().filter(|p| import_one(p)).count();
    let import_s = t.elapsed().as_secs_f64();
    let import_ips = ok_import as f64 / import_s;
    let t = Instant::now();
    let ok_smart = files.par_iter().filter(|p| import_one_smart(p)).count();
    let smart_ips = ok_smart as f64 / t.elapsed().as_secs_f64();

    // Pass 3 & 4
    let half_idx = spaced_indices(files.len(), args.half);
    println!("[3/4] half-size decode on {} files...", half_idx.len());
    for &i in &half_idx {
        match decode_one(&files[i], true) {
            Ok((t, d)) => {
                rows[i].half_ms = Some(t);
                rows[i].half_dims = Some(d);
            }
            Err(e) => rows[i].error.get_or_insert(format!("half: {e}")).push_str(""),
        }
    }
    let full_idx = spaced_indices(files.len(), args.full);
    println!("[4/4] full-size decode on {} files (sequential, then parallel)...", full_idx.len());
    for &i in &full_idx {
        match raw::Raw::open(&files[i]).and_then(|mut r| r.decode_timed(false, -1, false)) {
            Ok((u, p, d)) => {
                rows[i].unpack_ms = Some(u);
                rows[i].full_ms = Some(u + p);
                rows[i].full_dims = Some(d);
            }
            Err(e) => rows[i].error.get_or_insert(format!("full: {e}")).push_str(""),
        }
    }
    // Measured (not estimated) parallel full-size throughput: 2 files per thread.
    let par_idx = spaced_indices(files.len(), threads * 2);
    let t = Instant::now();
    let par_ok = par_idx.par_iter().filter(|&&i| decode_one(&files[i], false).is_ok()).count();
    let full_par = FullPar { files: par_ok, secs: t.elapsed().as_secs_f64() };

    std::fs::create_dir_all(&args.out).expect("create output dir");
    let csv_path = args.out.join(format!("raw-decode-{}.csv", args.label));
    let md_path = args.out.join(format!("raw-decode-{}.md", args.label));
    std::fs::write(&csv_path, to_csv(&rows)).expect("write csv");
    let md = to_markdown(&args, &rows, threads, ok_import, import_s, import_ips, smart_ips, &full_par);
    std::fs::write(&md_path, &md).expect("write md");
    println!("\n{md}");
    println!("wrote {} and {}", md_path.display(), csv_path.display());
}

fn to_csv(rows: &[Row]) -> String {
    let mut s = String::from(
        "file,model,width,height,flip,iso,thumb_count,thumbs,smart_w,smart_h,smart_ms,thumb_w,thumb_h,thumb_kb,open_ms,thumb_ms,preview_ms,jpeg_ms,resize_ms,half_ms,half_w,half_h,unpack_ms,full_ms,full_w,full_h,error\n",
    );
    let o = |v: Option<f64>| v.map(|x| format!("{x:.1}")).unwrap_or_default();
    for r in rows {
        let (hw, hh) = r.half_dims.map(|(w, h)| (w.to_string(), h.to_string())).unwrap_or_default();
        let (fw, fh) = r.full_dims.map(|(w, h)| (w.to_string(), h.to_string())).unwrap_or_default();
        let _ = writeln!(
            s,
            "\"{}\",\"{}\",{},{},{},{},{},\"{}\",{},{},{:.1},{},{},{:.0},{:.1},{:.1},{:.1},{:.1},{:.1},{},{},{},{},{},{},{},\"{}\"",
            r.rel.replace('"', "'"), r.model, r.width, r.height, r.flip, r.iso, r.thumb_count, r.thumbs, r.smart_w, r.smart_h, r.smart_ms, r.thumb_w, r.thumb_h,
            r.thumb_kb, r.open_ms, r.thumb_ms, r.open_ms + r.thumb_ms, r.jpeg_ms, r.resize_ms,
            o(r.half_ms), hw, hh, o(r.unpack_ms), o(r.full_ms), fw, fh,
            r.error.clone().unwrap_or_default().replace('"', "'")
        );
    }
    s
}

struct FullPar {
    files: usize,
    secs: f64,
}

fn to_markdown(
    a: &Args,
    rows: &[Row],
    threads: usize,
    ok_import: usize,
    import_s: f64,
    import_ips: f64,
    smart_ips: f64,
    full_par: &FullPar,
) -> String {
    let ok: Vec<&Row> = rows.iter().filter(|r| r.error.is_none()).collect();
    let preview: Vec<f64> = ok.iter().map(|r| r.open_ms + r.thumb_ms).collect();
    let jpeg: Vec<f64> = ok.iter().map(|r| r.jpeg_ms).collect();
    let resize: Vec<f64> = ok.iter().map(|r| r.resize_ms).collect();
    let half: Vec<f64> = rows.iter().filter_map(|r| r.half_ms).collect();
    let full: Vec<f64> = rows.iter().filter_map(|r| r.full_ms).collect();
    let small_preview = ok.iter().filter(|r| (r.thumb_w.max(r.thumb_h) as u32) < PREVIEW_TARGET).count();
    let mp = ok.first().map(|r| r.width as f64 * r.height as f64 / 1e6).unwrap_or(0.0);
    let full_med = pct(&full, 50.0);
    let export_ips = full_par.files as f64 / full_par.secs;
    // Budget is stated for 45 MP; scale linearly by pixel count to compare.
    let export_ips_45 = export_ips * mp / 45.0;
    let half_45 = pct(&half, 95.0) * 45.0 / mp.max(1.0);

    let mut s = String::new();
    let _ = writeln!(s, "# Spike D1 — raw-decode · `{}`\n", a.label);
    let _ = writeln!(s, "| Môi trường | Giá trị |\n|---|---|");
    let _ = writeln!(s, "| LibRaw | {} ({} dòng máy) |", raw::version(), raw::camera_count());
    let _ = writeln!(s, "| Luồng (rayon) | {threads} |");
    let _ = writeln!(s, "| Số file RAW | {} (lỗi: {}) |", rows.len(), rows.len() - ok.len());
    let _ = writeln!(s, "| Độ phân giải | ~{mp:.1} MP |");
    let _ = writeln!(s, "| Mẫu half-size / full-size | {} / {} file |\n", half.len(), full.len());

    let _ = writeln!(s, "## So với ngân sách hiệu năng\n");
    let _ = writeln!(s, "| Thao tác | Ngân sách | Đo được | Kết quả |\n|---|---|---|---|");
    let p50 = pct(&preview, 50.0);
    let p95 = pct(&preview, 95.0);
    let _ = writeln!(s, "| Embedded preview (open + thumb) | ≤ {BUDGET_PREVIEW_MS:.0} ms/ảnh | trung vị {p50:.1} ms · P95 {p95:.1} ms | {} |", verdict(p95 <= BUDGET_PREVIEW_MS));
    let _ = writeln!(s, "| Nhập + thumbnail 320 px (song song) | ≥ {BUDGET_IMPORT_IPS:.0} ảnh/s | **{import_ips:.1} ảnh/s** ({ok_import} ảnh / {import_s:.1} s) | {} |", verdict(import_ips >= BUDGET_IMPORT_IPS));
    let _ = writeln!(s, "| Nhập + thumbnail, **chọn ảnh nhúng nhỏ nhất ≥ {THUMB_EDGE} px** | ≥ {BUDGET_IMPORT_IPS:.0} ảnh/s | **{smart_ips:.1} ảnh/s** | {} |", verdict(smart_ips >= BUDGET_IMPORT_IPS));
    let hp50 = pct(&half, 50.0);
    let hp95 = pct(&half, 95.0);
    let _ = writeln!(s, "| Mở Develop, cache nguội (≈ giải mã half-size) | < {BUDGET_DEVELOP_COLD_MS:.0} ms (45 MP) | trung vị {hp50:.0} ms · P95 {hp95:.0} ms ({mp:.0} MP) → quy đổi 45 MP ≈ {half_45:.0} ms | {} |", verdict(half_45 < BUDGET_DEVELOP_COLD_MS));
    let _ = writeln!(s, "| Xuất full-size (chỉ phần giải mã, đo song song {threads} luồng) | ≥ {BUDGET_EXPORT_IPS:.0} ảnh/s (45 MP) | **{export_ips:.2} ảnh/s** ({} ảnh / {:.1} s, {mp:.0} MP) → quy đổi 45 MP ≈ {export_ips_45:.2} ảnh/s; 1 ảnh tuần tự: {full_med:.0} ms | {} |\n", full_par.files, full_par.secs, verdict(export_ips_45 >= BUDGET_EXPORT_IPS));

    let _ = writeln!(s, "## Chi tiết các bước (trung vị · P95, ms)\n");
    let _ = writeln!(s, "| Bước | Trung vị | P95 |\n|---|---|---|");
    for (name, v) in [
        ("open (đọc metadata)", ok.iter().map(|r| r.open_ms).collect::<Vec<_>>()),
        ("unpack embedded thumbnail", ok.iter().map(|r| r.thumb_ms).collect()),
        ("decode JPEG nhúng", jpeg.clone()),
        ("resize → 320 px", resize.clone()),
        ("half-size demosaic", half.clone()),
        ("full-size demosaic", full.clone()),
    ] {
        let _ = writeln!(s, "| {name} | {:.1} | {:.1} |", pct(&v, 50.0), pct(&v, 95.0));
    }

    let _ = writeln!(s, "\n## Theo dòng máy\n");
    let _ = writeln!(s, "| Dòng máy | Số file | Kích thước | Các ảnh nhúng | Thumbnail 320 (ms): lớn nhất → chọn thông minh | Half-size (ms) | Unpack (ms) | Full-size AHD (ms) |\n|---|---|---|---|---|---|---|---|");
    let mut by_model: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        by_model.entry(if r.model.is_empty() { "(không đọc được)" } else { &r.model }).or_default().push(r);
    }
    for (m, rs) in &by_model {
        let f = rs[0];
        let pv: Vec<f64> = rs.iter().filter(|r| r.error.is_none()).map(|r| r.open_ms + r.thumb_ms).collect();
        let hv: Vec<f64> = rs.iter().filter_map(|r| r.half_ms).collect();
        let fv: Vec<f64> = rs.iter().filter_map(|r| r.full_ms).collect();
        let uv: Vec<f64> = rs.iter().filter_map(|r| r.unpack_ms).collect();
        let big: Vec<f64> = rs.iter().filter(|r| r.error.is_none()).map(|r| r.open_ms + r.thumb_ms + r.jpeg_ms + r.resize_ms).collect();
        let smart: Vec<f64> = rs.iter().filter(|r| r.smart_ms > 0.0).map(|r| r.smart_ms + r.open_ms).collect();
        let _ = writeln!(
            s,
            "| {m} | {} | {}×{} | {} | {:.0} → {:.0} ({}×{}) | {:.0} | {:.0} | {:.0} |",
            rs.len(), f.width, f.height, f.thumbs.replace(' ', ", "), pct(&big, 50.0), pct(&smart, 50.0), f.smart_w, f.smart_h,
            pct(&hv, 50.0), pct(&uv, 50.0), pct(&fv, 50.0)
        );
    }

    let _ = writeln!(s, "\n## JPEG nhúng so với preview mục tiêu {PREVIEW_TARGET} px\n");
    let mut sizes: BTreeMap<(u16, u16), usize> = BTreeMap::new();
    for r in &ok {
        *sizes.entry((r.thumb_w, r.thumb_h)).or_default() += 1;
    }
    for ((w, h), n) in &sizes {
        let _ = writeln!(s, "- {w}×{h}: {n} file");
    }
    let _ = writeln!(s, "- **{small_preview}/{} file có JPEG nhúng nhỏ hơn {PREVIEW_TARGET} px** → cần đường dự phòng (05 §1).", ok.len());
    if let Some(r) = rows.iter().find(|r| r.half_dims.is_some()) {
        let (w, h) = r.half_dims.unwrap();
        let _ = writeln!(s, "- Kích thước half-size: {w}×{h}.");
    }

    let errs: Vec<&Row> = rows.iter().filter(|r| r.error.is_some()).collect();
    let _ = writeln!(s, "\n## Lỗi ({})\n", errs.len());
    for r in errs.iter().take(30) {
        let _ = writeln!(s, "- `{}`: {}", r.rel, r.error.as_deref().unwrap_or(""));
    }
    if errs.is_empty() {
        let _ = writeln!(s, "Không có.");
    }

    let _ = writeln!(s, "\n## Lưu ý khi đọc số liệu\n");
    let _ = writeln!(s, "- Pass 1 chạy trước (đĩa gần như nguội), pass 2 chạy sau (đĩa có thể đã nằm trong cache của OS) → thông lượng nhập là con số cache ấm.");
    let _ = writeln!(s, "- Nhập chưa gồm encode WebP và ghi SQLite. Develop chưa gồm chuyển f16 tuyến tính + nén zstd. Xuất chưa gồm toán màu, resize, encode.");
    let _ = writeln!(s, "- Demosaic dùng mặc định của LibRaw (AHD), 16-bit, WB của máy.");
    s
}
