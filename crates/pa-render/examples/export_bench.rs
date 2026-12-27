//! Benchmark xuất full-size của `pa-render` trên bộ RAW mẫu (Phase 2, mục tiêu ≥ 1 ảnh/s
//! @45 MP trên máy 8 nhân, xem 01-architecture "Hiệu năng").
//!
//! Hai lượt đo:
//! 1. **Tuần tự**: từng ảnh một, in thời gian từng khâu ([`RenderTimings`]) để biết nút cổ chai.
//! 2. **Thông lượng**: `--jobs K` ảnh chạy đồng thời (mỗi ảnh vẫn song song bên trong bằng
//!    rayon), đo số ảnh/giây thật, không ngoại suy từ thời gian đơn ảnh (quy ước CLAUDE.md).
//!
//! ```text
//! cargo run -p pa-render --release --example export_bench -- <thư-mục-RAW>
//!     [--max N] [--jobs 1,2,3] [--resize PX] [--tiff] [--out <thư-mục-ghi-ảnh>] [--csv <file>]
//!     [--no-seq] [--sharpen screen|glossy|matte] [--zones]
//! ```
//!
//! `--zones` thêm Highlights / Shadows / Whites / Blacks vào recipe, để đo riêng chi phí của bước 4
//! (dựng mask + nhân hệ số từng điểm ảnh).
//!
//! Lượt thông lượng in thêm **mức dùng CPU** = thời gian CPU của tiến trình (user + kernel) /
//! (thời gian thực × số luồng logic). Gần 100% nghĩa là CPU đã bão hoà: chạy thêm ảnh đồng thời
//! hay chồng khâu không tăng được thông lượng, chỉ giảm khối lượng tính mới giúp được. Hiện chỉ
//! đo được trên Windows.
//!
//! Recipe dùng để đo là một preset cưới điển hình (WB, EV, curve, HSL, vibrance) để có
//! chi phí nướng LUT 65³ như khi xuất thật. File xuất ghi vào `--out` (mặc định thư mục tạm)
//! và bị xoá sau mỗi lượt.

use pa_color::{EditRecipe, HslBand, NOMINAL_BASELINE_EV};
use pa_render::{
    ExportFormat, ExportProfile, OutputSharpen, PhotoLayers, RenderTimings, SharpenMedium, render_raw_to_file_timed,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Phần mở rộng RAW được đo.
const RAW_EXTS: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef", "srw"];

/// Tham số dòng lệnh.
struct Args {
    /// Thư mục chứa RAW (quét đệ quy).
    root: PathBuf,
    /// Số ảnh tối đa.
    max: usize,
    /// Các mức đồng thời cần đo thông lượng.
    jobs: Vec<usize>,
    /// Profile xuất.
    profile: ExportProfile,
    /// Thư mục ghi ảnh xuất.
    out: PathBuf,
    /// File CSV kết quả tuần tự (tuỳ chọn).
    csv: Option<PathBuf>,
    /// Bỏ lượt tuần tự (chỉ đo thông lượng).
    no_seq: bool,
    /// Bật bước 4 (Highlights / Shadows / Whites / Blacks) trong recipe đo.
    zones: bool,
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("export_bench: {e}");
            std::process::exit(2);
        }
    };
    let mut files = Vec::new();
    collect_raw(&args.root, &mut files);
    files.sort();
    files.truncate(args.max);
    if files.is_empty() {
        eprintln!("export_bench: không tìm thấy RAW trong {}", args.root.display());
        std::process::exit(2);
    }
    fs::create_dir_all(&args.out).expect("tạo thư mục --out");
    let recipe = bench_recipe(args.zones);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    println!(
        "export_bench: {} ảnh · {} luồng · {} · {}{}",
        files.len(),
        threads,
        match args.profile.format {
            ExportFormat::Jpeg { quality } => format!("JPEG q{quality}"),
            ExportFormat::Tiff16 => "TIFF 16-bit".to_owned(),
            ExportFormat::Original => "file gốc".to_owned(),
        },
        args.profile
            .max_long_edge
            .map_or("full-size".to_owned(), |px| format!("cạnh dài {px}px")),
        if args.zones { " · có bước 4" } else { "" }
    );

    if !args.no_seq {
        sequential_pass(&args, &files, &recipe);
    }

    // ── Lượt 2: thông lượng với K ảnh đồng thời ──
    println!("\nthông lượng (ảnh chạy đồng thời → ảnh/s, MP/s, ước tính @45 MP):");
    for &k in &args.jobs {
        let next = AtomicUsize::new(0);
        let errors = Mutex::new(0usize);
        let mp_done = Mutex::new(0.0f64);
        let cpu0 = process_cpu_time();
        let start = Instant::now();
        std::thread::scope(|s| {
            for _ in 0..k {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(i) else { break };
                        let dest = args.out.join(format!(
                            "par_{i:04}.{}",
                            args.profile.format.extension().unwrap_or_default()
                        ));
                        match render_raw_to_file_timed(
                            path,
                            &recipe,
                            NOMINAL_BASELINE_EV,
                            None,
                            PhotoLayers::default(),
                            &dest,
                            &args.profile,
                        ) {
                            Ok((_, t)) => *mp_done.lock().expect("mutex") += t.pixels as f64 / 1e6,
                            Err(_) => *errors.lock().expect("mutex") += 1,
                        }
                        let _ = fs::remove_file(&dest);
                    }
                });
            }
        });
        let secs = start.elapsed().as_secs_f64();
        let cpu = match (cpu0, process_cpu_time()) {
            (Some(a), Some(b)) => format!(" · CPU {:.0}%", 100.0 * (b - a).as_secs_f64() / (secs * threads as f64)),
            _ => String::new(),
        };
        let mp = *mp_done.lock().expect("mutex");
        let ok = files.len() - *errors.lock().expect("mutex");
        println!(
            "  K={k}: {:.2} ảnh/s · {:.1} MP/s · ≈ {:.2} ảnh/s @45 MP{cpu}  ({ok} ảnh trong {secs:.1} s)",
            ok as f64 / secs,
            mp / secs,
            mp / secs / 45.0
        );
    }
}

/// Lượt 1: xuất tuần tự từng ảnh, in thời gian từng khâu, tuỳ chọn ghi CSV.
fn sequential_pass(args: &Args, files: &[PathBuf], recipe: &EditRecipe) {
    // ── Lượt 1: tuần tự, từng khâu ──
    println!(
        "\n{:<28} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "file", "MP", "unpack", "demosaic", "color", "resize", "sharpen", "encode", "tổng"
    );
    let mut rows = Vec::new();
    let mut sum = RenderTimings::default();
    let mut sum_mp = 0.0f64;
    for (i, path) in files.iter().enumerate() {
        let dest = args.out.join(format!(
            "seq_{i:04}.{}",
            args.profile.format.extension().unwrap_or_default()
        ));
        match render_raw_to_file_timed(
            path,
            recipe,
            NOMINAL_BASELINE_EV,
            None,
            PhotoLayers::default(),
            &dest,
            &args.profile,
        ) {
            Ok((_, t)) => {
                let mp = t.pixels as f64 / 1e6;
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                println!(
                    "{:<28} {:>6.1} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
                    truncate(&name, 28),
                    mp,
                    ms(t.unpack),
                    ms(t.demosaic),
                    ms(t.color),
                    ms(t.resize),
                    ms(t.sharpen),
                    ms(t.encode),
                    ms(t.total())
                );
                sum.unpack += t.unpack;
                sum.demosaic += t.demosaic;
                sum.color += t.color;
                sum.color_build += t.color_build;
                sum.tone_mask += t.tone_mask;
                sum.resize += t.resize;
                sum.sharpen += t.sharpen;
                sum.encode += t.encode;
                sum_mp += mp;
                rows.push((name, mp, t));
            }
            Err(e) => println!("{:<28} LỖI: {e}", truncate(&path.display().to_string(), 28)),
        }
        let _ = fs::remove_file(&dest);
    }
    if rows.is_empty() {
        eprintln!("export_bench: không xuất được ảnh nào");
        std::process::exit(1);
    }
    let n = rows.len() as u32;
    let total = sum.total();
    println!(
        "{:<28} {:>6.1} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "TRUNG BÌNH",
        sum_mp / f64::from(n),
        ms(sum.unpack / n),
        ms(sum.demosaic / n),
        ms(sum.color / n),
        ms(sum.resize / n),
        ms(sum.sharpen / n),
        ms(sum.encode / n),
        ms(total / n)
    );
    let share = |d: Duration| 100.0 * d.as_secs_f64() / total.as_secs_f64();
    println!(
        "{:<28} {:>6} {:>7.0}% {:>7.0}% {:>7.0}% {:>7.0}% {:>7.0}% {:>7.0}%",
        "tỉ trọng",
        "",
        share(sum.unpack),
        share(sum.demosaic),
        share(sum.color),
        share(sum.resize),
        share(sum.sharpen),
        share(sum.encode)
    );
    println!(
        "tốc độ khâu: demosaic {:.0} MP/s · color {:.0} MP/s (dựng pipeline {} + mask {} / ảnh, phần điểm ảnh {:.0} MP/s) · tuần tự {:.2} ảnh/s",
        sum_mp / sum.demosaic.as_secs_f64(),
        sum_mp / sum.color.as_secs_f64(),
        ms(sum.color_build / n),
        ms(sum.tone_mask / n),
        sum_mp / (sum.color - sum.color_build - sum.tone_mask).as_secs_f64(),
        f64::from(n) / total.as_secs_f64()
    );

    if let Some(csv) = &args.csv {
        let mut text = String::from("file,mp,unpack_ms,demosaic_ms,color_ms,resize_ms,sharpen_ms,encode_ms,total_ms\n");
        for (name, mp, t) in &rows {
            text.push_str(&format!(
                "{name},{mp:.2},{},{},{},{},{},{},{}\n",
                t.unpack.as_millis(),
                t.demosaic.as_millis(),
                t.color.as_millis(),
                t.resize.as_millis(),
                t.sharpen.as_millis(),
                t.encode.as_millis(),
                t.total().as_millis()
            ));
        }
        fs::write(csv, text).expect("ghi --csv");
        println!("đã ghi {}", csv.display());
    }
}

/// Recipe kiểu preset cưới (có curve + HSL để có chi phí nướng LUT như khi xuất thật); `zones` thêm
/// bước 4.
fn bench_recipe(zones: bool) -> EditRecipe {
    let mut r = EditRecipe::default();
    if zones {
        r.basic.highlights = -40.0;
        r.basic.shadows = 30.0;
        r.basic.whites = 10.0;
        r.basic.blacks = -10.0;
    }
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
    let Ok(entries) = fs::read_dir(dir) else { return };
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

/// Đọc tham số dòng lệnh.
fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let root = PathBuf::from(it.next().ok_or("thiếu <thư-mục-RAW>")?);
    let mut args = Args {
        root,
        max: 12,
        jobs: vec![1, 2, 3],
        profile: ExportProfile {
            format: ExportFormat::Jpeg { quality: 92 },
            ..ExportProfile::default()
        },
        out: std::env::temp_dir().join("pa-export-bench"),
        csv: None,
        no_seq: false,
        zones: false,
    };
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("thiếu giá trị cho {flag}"));
        match flag.as_str() {
            "--max" => args.max = val()?.parse().map_err(|e| format!("--max: {e}"))?,
            "--jobs" => {
                args.jobs = val()?
                    .split(',')
                    .map(|s| s.trim().parse::<usize>().map_err(|e| format!("--jobs: {e}")))
                    .collect::<Result<_, _>>()?;
            }
            "--resize" => args.profile.max_long_edge = Some(val()?.parse().map_err(|e| format!("--resize: {e}"))?),
            "--tiff" => args.profile.format = ExportFormat::Tiff16,
            "--out" => args.out = PathBuf::from(val()?),
            "--csv" => args.csv = Some(PathBuf::from(val()?)),
            "--no-seq" => args.no_seq = true,
            "--zones" => args.zones = true,
            "--sharpen" => {
                let medium = match val()?.as_str() {
                    "screen" => SharpenMedium::Screen,
                    "glossy" => SharpenMedium::Glossy,
                    "matte" => SharpenMedium::Matte,
                    other => return Err(format!("--sharpen: không hiểu '{other}'")),
                };
                args.profile.sharpen_output = Some(OutputSharpen {
                    medium,
                    ..OutputSharpen::default()
                });
            }
            other => return Err(format!("tham số lạ: {other}")),
        }
    }
    Ok(args)
}

/// Tổng thời gian CPU (user + kernel) của tiến trình từ lúc khởi động.
#[cfg(windows)]
fn process_cpu_time() -> Option<Duration> {
    /// `FILETIME` của Win32: số khoảng 100 ns, tách hai nửa 32-bit.
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            process: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let (mut c, mut e, mut k, mut u) = Default::default();
    // SAFETY: con trỏ tới biến cục bộ hợp lệ; handle giả của tiến trình hiện tại không cần đóng.
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    let ticks = |t: &FileTime| (u64::from(t.high) << 32) | u64::from(t.low);
    (ok != 0).then(|| Duration::from_nanos((ticks(&k) + ticks(&u)) * 100))
}

/// Tổng thời gian CPU của tiến trình: chưa hỗ trợ ngoài Windows.
#[cfg(not(windows))]
fn process_cpu_time() -> Option<Duration> {
    None
}

/// Thời gian dạng "1234 ms".
fn ms(d: Duration) -> String {
    format!("{} ms", d.as_millis())
}

/// Cắt chuỗi cho vừa cột.
fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n - 1).collect::<String>() + "…"
    }
}
