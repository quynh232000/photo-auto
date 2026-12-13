//! Spike D3 (phía Rust của app Tauri): một đặc tả màu, hai bản cài đặt.
//! Preview dùng GLSL, export dùng Rust CPU.
//!
//! Luồng chạy:
//! 1. Trang web render từng cặp (ảnh, recipe) bằng WebGL2 vào framebuffer RGBA32F.
//! 2. Trang đọc kết quả về và gửi sang lệnh `submit`.
//! 3. Rust render cùng cặp đó trên CPU, tính ΔE2000 từng điểm ảnh, trả thống kê.
//! 4. Trang đo fps khi kéo thanh trượt ở 2560 px.
//! 5. Trang gọi `save_results`, Rust ghi báo cáo markdown.
//!
//! Ảnh làm việc lấy từ `raw-decode --export-working` (Rec.2020 tuyến tính, RGBA f16).

mod color;
mod lut;
mod metrics;
mod recipe;

use color::{Lut, Params};
use metrics::Hist;
use rayon::prelude::*;
use serde::Serialize;
use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, State};

#[derive(Clone, Serialize, serde::Deserialize)]
/// Một dòng trong `index.json` của thư mục ảnh làm việc.
struct ImageEntry {
    file: String,
    width: u32,
    height: u32,
    camera: String,
    #[serde(default)]
    source: String,
}

#[derive(Clone, Serialize)]
/// Recipe gửi sang trang web: tên + tham số đã quy đổi.
struct RecipeInfo {
    name: String,
    params: Params,
}

#[derive(Clone, Serialize)]
/// Toàn bộ cấu hình của một lần chạy, gửi sang trang web qua `get_job`.
struct JobInfo {
    auto: bool,
    label: String,
    gpu: String,
    images: Vec<ImageEntry>,
    recipes: Vec<RecipeInfo>,
    lut_size: usize,
    lut_name: String,
    /// Chỉ số ảnh dùng để đo fps (ảnh có chiều rộng gần 2560 px nhất).
    fps_image: usize,
}

#[derive(Clone, Serialize)]
/// Thống kê so sánh của một cặp (ảnh, recipe).
struct SubmitResult {
    de_mean: f64,
    de_p99: f64,
    de_max: f64,
    /// Độ lệch lớn nhất trên một kênh, tính theo mã 8-bit (0..255).
    max_code_diff: f64,
    cpu_ms: f64,
}

/// Một dòng kết quả lưu lại để làm báo cáo.
struct Row {
    /// 0 = tính trực tiếp; 1 = bước 7–10 nướng thành LUT 3D (cả GPU lẫn CPU).
    variant: usize,
    image: usize,
    recipe: usize,
    res: SubmitResult,
    hist: Hist,
    /// Chỉ có ở chế độ nướng: sai số Rust nướng so với Rust tính trực tiếp.
    approx: Option<Hist>,
}

/// Trạng thái dùng chung của app (Tauri `manage`).
struct Job {
    info: JobInfo,
    dir: PathBuf,
    lut: Lut,
    out_dir: PathBuf,
    /// Ảnh đang nạp trong RAM: (chỉ số, RGB tuyến tính Rec.2020 f32). Chỉ giữ một ảnh.
    current: Mutex<Option<(usize, Arc<Vec<f32>>)>>,
    rows: Mutex<Vec<Row>>,
}

/// Đọc file ảnh làm việc RGBA f16 → mảng RGB f32 (bỏ kênh alpha).
fn load_rgb(dir: &std::path::Path, e: &ImageEntry) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(dir.join(&e.file)).map_err(|err| format!("{}: {err}", e.file))?;
    let n = e.width as usize * e.height as usize;
    if bytes.len() != n * 8 {
        return Err(format!("{}: size mismatch", e.file));
    }
    let mut out = vec![0f32; n * 3];
    out.par_chunks_mut(3).zip(bytes.par_chunks(8)).for_each(|(o, b)| {
        for c in 0..3 {
            o[c] = half::f16::from_le_bytes([b[2 * c], b[2 * c + 1]]).to_f32();
        }
    });
    Ok(out)
}

/// Lấy ảnh thứ `idx` (nạp từ đĩa nếu chưa có trong bộ nhớ).
fn image(job: &Job, idx: usize) -> Result<Arc<Vec<f32>>, String> {
    let mut cur = job.current.lock().unwrap();
    if let Some((i, d)) = cur.as_ref() {
        if *i == idx {
            return Ok(d.clone());
        }
    }
    let e = job.info.images.get(idx).ok_or("bad image index")?;
    let d = Arc::new(load_rgb(&job.dir, e)?);
    *cur = Some((idx, d.clone()));
    Ok(d)
}

const BAKE_SIZE: usize = 65;

/// Render cả ảnh trên CPU (song song bằng rayon).
/// `baked`: nếu có thì bước 7–10 lấy từ LUT này, giống chế độ "nướng" bên GLSL.
fn render_cpu(p: &Params, lut: &Lut, baked: Option<&Lut>, src: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; src.len()];
    out.par_chunks_mut(3).zip(src.par_chunks(3)).for_each(|(o, s)| {
        let px = [s[0], s[1], s[2]];
        o.copy_from_slice(&match baked {
            Some(b) => color::render_pixel_baked(p, b, px),
            None => color::render_pixel(p, Some(lut), px),
        });
    });
    out
}

/// So hai ảnh sRGB f32 cùng kích thước (`w` = chiều rộng).
/// Trả về (histogram ΔE2000 của mọi điểm ảnh, độ lệch lớn nhất trên một kênh).
fn compare(a: &[f32], b: &[f32], w: usize) -> (Hist, f32) {
    a.par_chunks(w * 3)
        .zip(b.par_chunks(w * 3))
        .map(|(x, y)| {
            let mut h = Hist::default();
            let mut md = 0f32;
            for (p, q) in x.chunks_exact(3).zip(y.chunks_exact(3)) {
                let (p, q) = ([p[0], p[1], p[2]], [q[0], q[1], q[2]]);
                for k in 0..3 {
                    md = md.max((p[k] - q[k]).abs());
                }
                h.add(metrics::delta_e2000(metrics::lab(p), metrics::lab(q)));
            }
            (h, md)
        })
        .reduce(
            || (Hist::default(), 0f32),
            |(mut a, ma), (b, mb)| {
                a.merge(&b);
                (a, ma.max(mb))
            },
        )
}

/// Lệnh `submit`: nhận kết quả GPU và so với CPU.
///
/// - Body nhị phân: RGB u16 (giá trị × 65535), theo hàng từ trên xuống.
/// - Header `x-image`, `x-recipe`: chỉ số ảnh và recipe; `x-variant`: 0 tính trực tiếp, 1 nướng.
/// - Trả về thống kê ΔE của lần này, đồng thời lưu lại để làm báo cáo.
#[tauri::command]
async fn submit(job: State<'_, Arc<Job>>, request: tauri::ipc::Request<'_>) -> Result<SubmitResult, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("expected raw body".into());
    };
    let hdr = |k: &str| -> Result<usize, String> {
        request.headers().get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).ok_or(format!("missing {k}"))
    };
    let (ii, ri) = (hdr("x-image")?, hdr("x-recipe")?);
    let variant = hdr("x-variant").unwrap_or(0);
    let gpu: Vec<u16> = body.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    let job = job.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<SubmitResult, String> {
        let src = image(&job, ii)?;
        if gpu.len() != src.len() {
            return Err(format!("GPU output has {} values, expected {}", gpu.len(), src.len()));
        }
        let p = &job.info.recipes[ri].params;
        let t = Instant::now();
        let baked = (variant == 1).then(|| color::bake(p, Some(&job.lut), BAKE_SIZE));
        let cpu = render_cpu(p, &job.lut, baked.as_ref(), &src);
        let cpu_ms = t.elapsed().as_secs_f64() * 1000.0;
        // baked mode: how far is the baked spec from the exact maths? (CPU vs CPU)
        let approx = baked.as_ref().map(|_| compare(&render_cpu(p, &job.lut, None, &src), &cpu, job.info.images[ii].width as usize).0);
        let w = job.info.images[ii].width as usize;
        if let Some(d) = std::env::var_os("D3_DUMP") {
            // debug: write both renders as 8-bit PNG
            let h = cpu.len() / 3 / w;
            let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            let c8: Vec<u8> = cpu.iter().map(|&v| to8(v)).collect();
            let g8: Vec<u8> = gpu.iter().map(|&v| to8(v as f32 / 65535.0)).collect();
            let d = PathBuf::from(d);
            let _ = std::fs::create_dir_all(&d);
            let _ = image::save_buffer(d.join(format!("{ii}_{ri}_cpu.png")), &c8, w as u32, h as u32, image::ExtendedColorType::Rgb8);
            let _ = image::save_buffer(d.join(format!("{ii}_{ri}_gpu.png")), &g8, w as u32, h as u32, image::ExtendedColorType::Rgb8);
        }
        let (hist, max_diff) = cpu
            .par_chunks(w * 3)
            .zip(gpu.par_chunks(w * 3))
            .map(|(c, g)| {
                let mut h = Hist::default();
                let mut md = 0f32;
                for (cp, gp) in c.chunks_exact(3).zip(g.chunks_exact(3)) {
                    let gf = [gp[0], gp[1], gp[2]].map(|v| v as f32 / 65535.0);
                    let cf = [cp[0], cp[1], cp[2]];
                    for k in 0..3 {
                        md = md.max((gf[k] - cf[k]).abs());
                    }
                    h.add(metrics::delta_e2000(metrics::lab(cf), metrics::lab(gf)));
                }
                (h, md)
            })
            .reduce(
                || (Hist::default(), 0f32),
                |(mut a, ma), (b, mb)| {
                    a.merge(&b);
                    (a, ma.max(mb))
                },
            );
        let res = SubmitResult {
            de_mean: hist.mean(),
            de_p99: hist.quantile(0.99),
            de_max: hist.max,
            max_code_diff: max_diff as f64 * 255.0,
            cpu_ms,
        };
        job.rows.lock().unwrap().push(Row { variant, image: ii, recipe: ri, res: res.clone(), hist, approx });
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
/// Lệnh `get_job`: trả cấu hình lần chạy cho trang web.
fn get_job(job: State<'_, Arc<Job>>) -> JobInfo {
    job.info.clone()
}

/// Phân vị `p` (0..100); sắp xếp lại mảng đầu vào.
fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() as f64 * p / 100.0).ceil() as usize).saturating_sub(1).min(v.len() - 1)]
}

/// Lệnh `save_results`: gộp mọi lần `submit` thành báo cáo markdown, ghi vào thư mục `--out`.
/// `env_md`, `fps_md`: phần môi trường và phần fps do trang web soạn. Chế độ `--auto` thì thoát app sau đó.
#[tauri::command]
fn save_results(app: AppHandle, job: State<'_, Arc<Job>>, env_md: String, fps_md: String) -> Result<String, String> {
    let rows = job.rows.lock().unwrap();
    let info = &job.info;
    let mut s = String::new();
    let _ = writeln!(s, "# Spike D3 — color-equivalence · {}\n", info.label);
    let _ = writeln!(s, "Tiêu chí (ADR-03): ΔE2000 trung bình ≤ 0,5 và P99 ≤ 1,5 giữa GLSL và Rust CPU, cùng độ phân giải; kéo thanh trượt ≥ 50 fps ở 2560 px.\n");
    let _ = writeln!(s, "## Môi trường\n\n{env_md}");
    let _ = writeln!(s, "- **LUT:** {}", info.lut_name);
    let n_img = rows.iter().map(|r| r.image).max().map_or(0, |m| m + 1);
    let _ = writeln!(s, "- **Bộ thử:** {} ảnh × {} recipe = {} lần render mỗi phía\n", n_img, info.recipes.len(), rows.len());

    for (variant, title) in [
        (0usize, "tính chính xác (GLSL vs Rust)"),
        (1, "bước 7–10 nướng thành LUT 3D 65³ (GLSL nướng vs Rust nướng)"),
    ] {
        let rows: Vec<&Row> = rows.iter().filter(|r| r.variant == variant).collect();
        if rows.is_empty() {
            continue;
        }
        let mut all = Hist::default();
        for r in rows.iter().copied() {
            all.merge(&r.hist);
        }
        let ok = all.mean() <= 0.5 && all.quantile(0.99) <= 1.5;
        let _ = writeln!(s, "## Tương đương màu — {title}\n");
        let _ = writeln!(
            s,
            "**Toàn bộ {:.1} triệu điểm ảnh:** ΔE TB **{:.4}**, P99 **{:.3}**, max {:.3} → {}\n",
            all.n as f64 / 1e6,
            all.mean(),
            all.quantile(0.99),
            all.max,
            if ok { "✅ đạt" } else { "❌ không đạt" }
        );
        let _ = writeln!(s, "| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max | lệch max (mã 8-bit) | CPU ms (trung vị) |");
        let _ = writeln!(s, "|---|---:|---:|---:|---:|---:|---:|");
        for (ri, rc) in info.recipes.iter().enumerate() {
            let mut h = Hist::default();
            let mut md = 0f64;
            let mut cpu: Vec<f64> = Vec::new();
            for r in rows.iter().copied().filter(|r| r.recipe == ri) {
                h.merge(&r.hist);
                md = md.max(r.res.max_code_diff);
                cpu.push(r.res.cpu_ms);
            }
            if h.n == 0 {
                continue;
            }
            let _ = writeln!(
                s,
                "| {} | {:.4} | {:.3} | {:.3} | {:.3} | {:.2} | {:.0} |",
                rc.name,
                h.mean(),
                h.quantile(0.99),
                h.quantile(0.9999),
                h.max,
                md,
                pct(&mut cpu, 50.0)
            );
        }
        // worst images
        let mut worst: Vec<&Row> = rows.clone();
        worst.sort_by(|a, b| b.res.de_max.total_cmp(&a.res.de_max));
        let _ = writeln!(s, "\nCặp (ảnh, recipe) có ΔE max lớn nhất:\n");
        for r in worst.iter().take(5) {
            let e = &info.images[r.image];
            let _ = writeln!(
                s,
                "- {} ({}) · {}: max {:.3}, P99 {:.3}, lệch {:.2} mã 8-bit",
                e.file, e.camera, info.recipes[r.recipe].name, r.res.de_max, r.res.de_p99, r.res.max_code_diff
            );
        }
    }
    let _ = writeln!(s, "## Sai số do nướng LUT 65³ (Rust nướng vs Rust tính chính xác)\n");
    let _ = writeln!(s, "| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max |");
    let _ = writeln!(s, "|---|---:|---:|---:|---:|");
    let mut approx_all = Hist::default();
    for (ri, rc) in info.recipes.iter().enumerate() {
        let mut h = Hist::default();
        for r in rows.iter().filter(|r| r.recipe == ri) {
            if let Some(a) = &r.approx {
                h.merge(a);
            }
        }
        if h.n > 0 {
            approx_all.merge(&h);
            let _ = writeln!(s, "| {} | {:.4} | {:.3} | {:.3} | {:.3} |", rc.name, h.mean(), h.quantile(0.99), h.quantile(0.9999), h.max);
        }
    }
    let _ = writeln!(s, "| **tất cả** | **{:.4}** | **{:.3}** | **{:.3}** | **{:.3}** |\n", approx_all.mean(), approx_all.quantile(0.99), approx_all.quantile(0.9999), approx_all.max);
    let mut cpu_v: [Vec<f64>; 2] = [vec![], vec![]];
    for r in rows.iter() {
        cpu_v[r.variant.min(1)].push(r.res.cpu_ms);
    }
    let mp0: f64 = info.images.first().map_or(0.0, |e| e.width as f64 * e.height as f64 / 1e6);
    let (e_ms, b_ms) = (pct(&mut cpu_v[0], 50.0), pct(&mut cpu_v[1], 50.0));
    let _ = writeln!(
        s,
        "CPU export (rayon, {} luồng, ~{:.1} MP/ảnh): tính chính xác {:.0} ms (~{:.0} MP/s) · nướng LUT {:.0} ms gồm cả nướng (~{:.0} MP/s)\n",
        rayon::current_num_threads(), mp0, e_ms, mp0 / e_ms * 1000.0, b_ms, mp0 / b_ms * 1000.0
    );
    let mut cpu_all: Vec<f64> = rows.iter().map(|r| r.res.cpu_ms).collect();
    let mp: f64 = info.images.first().map_or(0.0, |e| e.width as f64 * e.height as f64 / 1e6);
    let _ = writeln!(
        s,
        "\nCPU (rayon, {} luồng): trung vị {:.0} ms / ảnh ~{:.1} MP → ~{:.0} MP/s cho toàn pipeline v0 (không gồm giải mã, resize, encode).\n",
        rayon::current_num_threads(),
        pct(&mut cpu_all, 50.0),
        mp,
        mp / (pct(&mut cpu_all, 50.0) / 1000.0)
    );
    let _ = writeln!(s, "{fps_md}");

    std::fs::create_dir_all(&job.out_dir).map_err(|e| e.to_string())?;
    let path = job.out_dir.join(format!("color-equivalence-{}.md", info.label));
    std::fs::write(&path, s).map_err(|e| e.to_string())?;
    if info.auto {
        app.exit(0);
    }
    Ok(path.display().to_string())
}

/// Phản hồi 404 cho `pa://` (có header CORS để trang đọc được thông báo lỗi).
fn not_found(msg: String) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Cow::Owned(msg.into_bytes()))
        .unwrap()
}

/// Handler của `pa://`: `/img/<i>` trả byte RGBA f16 của ảnh thứ i; `/lut` trả creative LUT (RGB f32 LE).
fn serve(job: &Job, path: &str) -> Response<Cow<'static, [u8]>> {
    let path = path.trim_start_matches('/');
    let body = if path == "lut" {
        job.lut.data.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()
    } else if let Some(i) = path.strip_prefix("img/").and_then(|v| v.parse::<usize>().ok()) {
        let Some(e) = job.info.images.get(i) else { return not_found("bad index".into()) };
        match std::fs::read(job.dir.join(&e.file)) {
            Ok(b) => b,
            Err(err) => return not_found(err.to_string()),
        }
    } else {
        return not_found("bad path".into());
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Cow::Owned(body))
        .unwrap()
}

/// Điểm vào: đọc tham số dòng lệnh, nạp danh sách ảnh và LUT, đăng ký `pa://` và các lệnh, chạy app.
///
/// Tham số: `--auto`, `--label`, `--gpu`, `--out`, `--images <thư mục>`, `--max-images N`.
pub fn run() {
    let mut auto = false;
    let mut label = "local".to_string();
    let mut gpu = "default".to_string();
    let mut out_dir = PathBuf::from("results");
    let mut dir = PathBuf::from(r"D:\dev\cache\d3-working");
    let mut max_images = usize::MAX;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--auto" => auto = true,
            "--label" => label = args.next().unwrap_or(label),
            "--gpu" => gpu = args.next().unwrap_or(gpu),
            "--out" => out_dir = args.next().map(PathBuf::from).unwrap_or(out_dir),
            "--images" => dir = args.next().map(PathBuf::from).unwrap_or(dir),
            "--max-images" => max_images = args.next().and_then(|v| v.parse().ok()).unwrap_or(max_images),
            _ => {}
        }
    }
    let index = std::fs::read_to_string(dir.join("index.json")).unwrap_or_else(|_| "[]".into());
    let mut images: Vec<ImageEntry> = serde_json::from_str(&index).expect("index.json");
    images.truncate(max_images);
    let fps_image = images
        .iter()
        .enumerate()
        .min_by_key(|(_, e)| (e.width as i64 - 2560).abs())
        .map_or(0, |(i, _)| i);
    let (lut, lut_name) = lut::load();
    let recipes = recipe::all().iter().map(|r| RecipeInfo { name: r.name.to_string(), params: r.params() }).collect();
    let job = Arc::new(Job {
        info: JobInfo { auto, label, gpu, images, recipes, lut_size: lut.size, lut_name, fps_image },
        dir,
        lut,
        out_dir,
        current: Mutex::new(None),
        rows: Mutex::new(Vec::new()),
    });

    let for_protocol = job.clone();
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("pa", move |_ctx, request, responder| {
            let job = for_protocol.clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&job, request.uri().path())));
        })
        .manage(job)
        .invoke_handler(tauri::generate_handler![get_job, submit, save_results])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
