//! Spike D4: chạy YuNet + CLIP ViT-B/32 qua `ort` (ONNX Runtime) trên từng execution provider (EP).
//!
//! Chương trình chạy theo mô hình của `pa-ai-worker` (ADR-02): tiến trình cha sinh **một
//! tiến trình con cho mỗi EP**. Driver GPU có thể làm sập cả tiến trình bằng lỗi native
//! (lần chạy đầu tiên đã gặp: DirectML trên Intel abort với "LLVM ERROR: SPIRV"); khi đó chỉ
//! tiến trình con chết, cha ghi nhận và báo cáo.
//!
//! Mỗi tiến trình con:
//! 1. mở session cho cả hai model; nếu ORT trả lỗi thì tự hạ xuống CPU và ghi lại lỗi;
//! 2. chạy toàn bộ ảnh thử, đo thời gian từng lần chạy;
//! 3. ghi kết quả (thời gian, đầu ra thô) vào thư mục trao đổi tạm.
//!
//! Tiến trình cha so đầu ra từng EP với CPU (sai lệch tensor lớn nhất, ngưỡng < 1e-3;
//! cosine embedding; số mặt) rồi ghi báo cáo markdown vào `results/`.
//!
//! Cách dùng: `ort-ep [--images D:\dev\cache\d3-working] [--models D:\dev\models] [--max 40]
//!                    [--label TÊN] [--out results] [--eps cpu,dml:0,dml:1,dml:7]`
//! (`--child <ep> --dump <dir>` là chế độ nội bộ của tiến trình con.)
//!
//! `dml:7` là thiết bị không tồn tại, cố ý đưa vào để kiểm tra đường hạ cấp về CPU.

mod images;
mod models;

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Execution provider mà ONNX Runtime dùng để chạy model.
#[derive(Clone, Debug, PartialEq)]
enum Ep {
    /// Chạy trên CPU (luôn có, là đường dự phòng cuối cùng).
    Cpu,
    /// DirectML (Windows, qua DirectX 12) trên GPU số `i` theo thứ tự DXGI.
    Dml(i32),
    /// CUDA (chỉ GPU NVIDIA, cần driver đủ mới).
    Cuda,
}

impl Ep {
    /// Đọc từ chuỗi dòng lệnh: `cpu`, `cuda`, `dml:<số>`. Chuỗi không hợp lệ → `None`.
    fn parse(s: &str) -> Option<Ep> {
        match s {
            "cpu" => Some(Ep::Cpu),
            "cuda" => Some(Ep::Cuda),
            _ => s.strip_prefix("dml:").and_then(|v| v.parse().ok()).map(Ep::Dml),
        }
    }
    /// Chuỗi dòng lệnh tương ứng (ngược với `parse`), dùng khi gọi tiến trình con.
    fn arg(&self) -> String {
        match self {
            Ep::Cpu => "cpu".into(),
            Ep::Dml(i) => format!("dml:{i}"),
            Ep::Cuda => "cuda".into(),
        }
    }
    /// Tên hiển thị trong báo cáo.
    fn label(&self) -> String {
        match self {
            Ep::Cpu => "CPU".into(),
            Ep::Dml(i) => format!("DirectML #{i}"),
            Ep::Cuda => "CUDA".into(),
        }
    }
}

/// Đổi một lỗi bất kỳ thành chuỗi (spike gom mọi lỗi về `String` cho gọn).
fn s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Mở một session cho model ở `path` trên đúng EP `ep`, không hạ cấp.
///
/// Với GPU, EP được đăng ký kiểu `error_on_failure`: nếu không khởi tạo được thì trả lỗi
/// ngay, chứ không lặng lẽ chạy CPU. Nhờ vậy báo cáo biết chắc EP nào đang chạy thật.
fn open_one(env: &Environment, path: &Path, ep: &Ep) -> Result<Session, String> {
    let mut b = Session::builder(env).map_err(s)?.with_optimization_level(GraphOptimizationLevel::Level3).map_err(s)?;
    match ep {
        Ep::Cpu => {}
        Ep::Dml(id) => {
            #[cfg(feature = "directml")]
            {
                // DirectML requirements (ORT docs): no memory pattern, sequential execution.
                b = b
                    .with_memory_pattern(false)
                    .map_err(s)?
                    .with_parallel_execution(false)
                    .map_err(s)?
                    .with_execution_providers([ort::ep::DirectML::default().with_device_id(*id).build().error_on_failure()])
                    .map_err(s)?;
            }
            #[cfg(not(feature = "directml"))]
            return Err(format!("built without DirectML (device {id})"));
        }
        Ep::Cuda => {
            #[cfg(feature = "cuda")]
            {
                b = b.with_execution_providers([ort::ep::CUDA::default().build().error_on_failure()]).map_err(s)?;
            }
            #[cfg(not(feature = "cuda"))]
            return Err("built without CUDA (cần driver NVIDIA mới, xem A8)".into());
        }
    }
    b.commit_from_file(path).map_err(s)
}

/// Thử mở session trên `ep`; lỗi thì mở lại trên CPU. Đây là hành vi app thật cần có.
///
/// Trả về `(session, EP thực dùng, lỗi gặp phải nếu có, thời gian mở tính bằng ms)`.
/// Panic nếu cả CPU cũng không mở được (model hỏng).
fn open_with_fallback(env: &Environment, path: &Path, ep: &Ep) -> (Session, Ep, Option<String>, f64) {
    let t = Instant::now();
    match open_one(env, path, ep) {
        Ok(sess) => (sess, ep.clone(), None, t.elapsed().as_secs_f64() * 1000.0),
        Err(e) => {
            let sess = open_one(env, path, &Ep::Cpu).expect("CPU session must work");
            (sess, Ep::Cpu, Some(e), t.elapsed().as_secs_f64() * 1000.0)
        }
    }
}

/// Chạy model một lần với một tensor đầu vào duy nhất.
///
/// - `shape`: kích thước NCHW; `data`: dữ liệu phẳng tương ứng.
/// - Trả về mọi đầu ra kiểu f32 dưới dạng `(tên, mảng phẳng)`.
fn run_flat(sess: &mut Session, shape: [usize; 4], data: &[f32]) -> Result<Vec<(String, Vec<f32>)>, String> {
    let input = Tensor::from_array((shape, data.to_vec())).map_err(s)?;
    let out = sess.run(ort::inputs![input]).map_err(s)?;
    let mut v = Vec::new();
    for (name, val) in out.iter() {
        if let Ok((_, d)) = val.try_extract_tensor::<f32>() {
            v.push((name.to_string(), d.to_vec()));
        }
    }
    Ok(v)
}

/// Kết quả đo của một EP (do tiến trình con đo, tiến trình cha đọc lại để làm báo cáo).
#[derive(Default)]
struct EpRun {
    /// EP được yêu cầu.
    requested: String,
    /// EP thực sự chạy (khác `requested` nếu đã hạ cấp về CPU).
    used: String,
    /// Lỗi khiến phải hạ cấp (lỗi trả về từ ORT khi mở session), nếu có.
    fallback_error: Option<String>,
    /// Tiến trình con chết đột ngột (abort/crash): mã thoát + vài dòng stderr cuối.
    crash: Option<String>,
    /// Thời gian mở session (ms): [YuNet, CLIP].
    open_ms: [f64; 2],
    /// Thời gian chạy YuNet cho từng ảnh (ms).
    yunet_ms: Vec<f64>,
    /// Thời gian chạy CLIP cho từng ảnh (ms).
    clip_ms: Vec<f64>,
    /// CLIP chạy theo lô 8 ảnh: thời gian trung bình mỗi ảnh (ms), nếu model nhận batch.
    clip_batch8_ms_per_img: Option<f64>,
    /// Toàn bộ đầu ra YuNet của mọi ảnh, nối phẳng theo thứ tự cố định
    /// (ảnh theo tên file, output theo tên), để so từng phần tử với CPU.
    yunet_flat: Vec<f32>,
    /// Mỗi ảnh: số mặt tìm được sau giải mã + NMS.
    faces: Vec<usize>,
    /// Embedding CLIP 512 chiều của mọi ảnh, nối phẳng (chưa chuẩn hoá).
    clip_flat: Vec<f32>,
    /// Tiền xử lý trên CPU (ms/ảnh): [YuNet, CLIP].
    pre_ms: [f64; 2],
    /// Số ảnh đã chạy.
    n_images: usize,
    /// Thông lượng thật (ảnh/s) khi tiền xử lý song song (rayon) chạy cùng lúc với suy luận.
    pipelined_ips: Option<f64>,
}

/// Đo thông lượng thật của cả chuỗi: tiền xử lý song song trên mọi nhân (rayon) đẩy
/// vào hàng đợi, luồng chính lấy ra chạy YuNet rồi CLIP (batch 1).
///
/// Đây là cách app sẽ chạy phân tích culling: CPU và GPU làm việc cùng lúc. Với EP CPU, tiền
/// xử lý và suy luận tranh nhau nhân, nên số đo cũng phản ánh điều đó. Trả về ảnh/giây.
fn pipelined(imgs: &[(String, image::RgbImage)], ysess: &mut Session, csess: &mut Session) -> f64 {
    use rayon::prelude::*;
    let ys = models::YUNET_SIZE as usize;
    let cs = models::CLIP_SIZE as usize;
    let t = Instant::now();
    std::thread::scope(|sc| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<((Vec<f32>, f32), Vec<f32>)>(8);
        sc.spawn(move || {
            imgs.par_iter().for_each_with(tx, |tx, (_, im)| {
                let _ = tx.send((models::yunet_input(im), models::clip_input(im)));
            });
        });
        for ((yin, scale), cin) in rx {
            let mut yo = run_flat(ysess, [1, 3, ys, ys], &yin).expect("yunet");
            yo.sort_by(|a, b| a.0.cmp(&b.0));
            let get = |n: &str| yo.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or_default();
            let _ = models::yunet_decode(&get, scale, 0.6);
            run_flat(csess, [1, 3, cs, cs], &cin).expect("clip");
        }
    });
    imgs.len() as f64 / t.elapsed().as_secs_f64()
}

/// Phân vị `p` (0..100) của một dãy số; dãy rỗng → NaN.
fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() as f64 * p / 100.0).ceil() as usize).saturating_sub(1).min(s.len() - 1)]
}

/// Liệt kê GPU theo thứ tự DXGI (cũng là thứ tự `device_id` của DirectML), kèm VRAM.
#[cfg(windows)]
fn adapters() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::*;
    let mut out = Vec::new();
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            if let Ok(d) = a.GetDesc1() {
                let name = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string();
                out.push(format!("#{i}: {name} ({} MB VRAM)", d.DedicatedVideoMemory / (1 << 20)));
            }
            i += 1;
        }
    }
    out
}
#[cfg(not(windows))]
fn adapters() -> Vec<String> {
    vec![]
}

/// Tham số dòng lệnh, dùng chung cho tiến trình cha và con.
struct Cfg {
    /// Thư mục ảnh làm việc D3 (`index.json` + file f16).
    images_dir: PathBuf,
    /// Thư mục chứa hai file `.onnx`.
    models_dir: PathBuf,
    /// Số ảnh tối đa.
    max: usize,
    /// Nhãn báo cáo (`<ngày>-<máy>`).
    label: String,
    /// Thư mục ghi báo cáo.
    out: PathBuf,
    /// Danh sách EP cần đo (chỉ tiến trình cha dùng).
    eps: Vec<Ep>,
    /// Có giá trị → đây là tiến trình con, đo đúng một EP này.
    child: Option<Ep>,
    /// Thư mục trao đổi kết quả giữa con và cha.
    dump: PathBuf,
}

/// Đọc tham số dòng lệnh. Tham số lạ → panic (spike, không cần thông báo đẹp).
fn parse_args() -> Cfg {
    let mut c = Cfg {
        images_dir: PathBuf::from(r"D:\dev\cache\d3-working"),
        models_dir: PathBuf::from(r"D:\dev\models"),
        max: 40,
        label: "run".into(),
        out: PathBuf::from("results"),
        eps: vec![Ep::Cpu, Ep::Dml(0), Ep::Dml(1), Ep::Cuda, Ep::Dml(7)],
        child: None,
        dump: std::env::temp_dir().join("pa-d4-dump"),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--images" => c.images_dir = args.next().map(PathBuf::from).unwrap(),
            "--models" => c.models_dir = args.next().map(PathBuf::from).unwrap(),
            "--max" => c.max = args.next().and_then(|v| v.parse().ok()).unwrap(),
            "--label" => c.label = args.next().unwrap(),
            "--out" => c.out = args.next().map(PathBuf::from).unwrap(),
            "--eps" => c.eps = args.next().unwrap().split(',').filter_map(Ep::parse).collect(),
            "--child" => c.child = args.next().as_deref().and_then(Ep::parse),
            "--dump" => c.dump = args.next().map(PathBuf::from).unwrap(),
            _ => panic!("unknown arg {a}"),
        }
    }
    c
}

/// Điểm vào: có `--child` thì đo một EP, không thì làm tiến trình cha giám sát.
fn main() {
    let cfg = parse_args();
    match cfg.child.clone() {
        Some(ep) => child_main(&cfg, &ep),
        None => parent_main(&cfg),
    }
}

/// Tên file kết quả của một EP trong thư mục trao đổi (`cpu`, `dml-0`, `cuda`).
fn dump_stem(ep: &Ep) -> String {
    ep.arg().replace(':', "-")
}

/// Ghi mảng f32 thành file nhị phân little-endian.
fn write_f32(path: &Path, v: &[f32]) {
    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(path, bytes).unwrap();
}

/// Đọc file nhị phân f32 little-endian; thiếu file → mảng rỗng.
fn read_f32(path: &Path) -> Vec<f32> {
    std::fs::read(path)
        .map(|b| b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
        .unwrap_or_default()
}

/// Tiến trình con: nạp ảnh, đo một EP, ghi kết quả ra `dump`.
///
/// Nếu driver/EP làm sập tiến trình (abort trong code native, không bắt được bằng Rust),
/// chỉ tiến trình con chết; tiến trình cha thấy mã thoát ≠ 0 và ghi nhận.
fn child_main(cfg: &Cfg, ep: &Ep) {
    let yunet_path = cfg.models_dir.join("face_detection_yunet_2023mar.onnx");
    let clip_path = cfg.models_dir.join("clip-vit-b32-vision.onnx");

    let t = Instant::now();
    let mut imgs = images::load(&cfg.images_dir, 2048, cfg.max);
    imgs.sort_by(|a, b| a.0.cmp(&b.0));
    println!("   loaded {} images in {:.1} s", imgs.len(), t.elapsed().as_secs_f64());

    // Pre-processing is EP-independent; timed here once per child.
    let t = Instant::now();
    let yin: Vec<(Vec<f32>, f32)> = imgs.iter().map(|(_, im)| models::yunet_input(im)).collect();
    let yunet_pre = t.elapsed().as_secs_f64() * 1000.0 / imgs.len() as f64;
    let t = Instant::now();
    let cin: Vec<Vec<f32>> = imgs.iter().map(|(_, im)| models::clip_input(im)).collect();
    let clip_pre = t.elapsed().as_secs_f64() * 1000.0 / imgs.len() as f64;

    let env = ort::init().with_name("pa-d4").build().expect("ort env");
    let ys = models::YUNET_SIZE as usize;
    let cs = models::CLIP_SIZE as usize;
    let (mut ysess, used, err, yopen) = open_with_fallback(&env, &yunet_path, ep);
    let (mut csess, _, _, copen) = open_with_fallback(&env, &clip_path, ep);
    if let Some(e) = &err {
        println!("   fallback to CPU: {}", e.lines().next().unwrap_or(""));
    }
    let mut r = EpRun {
        requested: ep.label(),
        used: used.label(),
        fallback_error: err,
        open_ms: [yopen, copen],
        pre_ms: [yunet_pre, clip_pre],
        n_images: imgs.len(),
        ..Default::default()
    };
    // A fallen-back GPU run would just re-measure CPU: skip it.
    if r.fallback_error.is_none() || *ep == Ep::Cpu {
        for i in 0..3.min(imgs.len()) {
            run_flat(&mut ysess, [1, 3, ys, ys], &yin[i].0).expect("yunet");
            run_flat(&mut csess, [1, 3, cs, cs], &cin[i]).expect("clip");
        }
        for i in 0..imgs.len() {
            let t = Instant::now();
            let mut yo = run_flat(&mut ysess, [1, 3, ys, ys], &yin[i].0).expect("yunet");
            r.yunet_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            yo.sort_by(|a, b| a.0.cmp(&b.0));
            let get = |n: &str| yo.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or_default();
            r.faces.push(models::yunet_decode(&get, yin[i].1, 0.6).len());
            for (_, v) in &yo {
                r.yunet_flat.extend_from_slice(v);
            }

            let t = Instant::now();
            let co = run_flat(&mut csess, [1, 3, cs, cs], &cin[i]).expect("clip");
            r.clip_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            let emb = co.iter().find(|(k, _)| k == "image_embeds").or(co.first()).map(|(_, v)| v.clone()).unwrap();
            r.clip_flat.extend_from_slice(&emb);
        }
        // CLIP batch of 8 (dynamic batch axis in this export)
        if imgs.len() >= 8 {
            let batch: Vec<f32> = cin[..8].concat();
            if run_flat(&mut csess, [8, 3, cs, cs], &batch).is_ok() {
                let t = Instant::now();
                for _ in 0..3 {
                    run_flat(&mut csess, [8, 3, cs, cs], &batch).unwrap();
                }
                r.clip_batch8_ms_per_img = Some(t.elapsed().as_secs_f64() * 1000.0 / 24.0);
            }
        }
        r.pipelined_ips = Some(pipelined(&imgs, &mut ysess, &mut csess));
        println!(
            "   yunet {:.1} ms  clip {:.1} ms  faces {}  pipelined {:.1} img/s",
            pct(&r.yunet_ms, 50.0),
            pct(&r.clip_ms, 50.0),
            r.faces.iter().sum::<usize>(),
            r.pipelined_ips.unwrap_or(0.0)
        );
    }

    std::fs::create_dir_all(&cfg.dump).unwrap();
    let stem = dump_stem(ep);
    write_f32(&cfg.dump.join(format!("{stem}.yunet.f32")), &r.yunet_flat);
    write_f32(&cfg.dump.join(format!("{stem}.clip.f32")), &r.clip_flat);
    let meta = serde_json::json!({
        "requested": r.requested, "used": r.used, "fallback_error": r.fallback_error,
        "open_ms": r.open_ms, "yunet_ms": r.yunet_ms, "clip_ms": r.clip_ms,
        "clip_batch8_ms_per_img": r.clip_batch8_ms_per_img, "faces": r.faces,
        "pre_ms": r.pre_ms, "n_images": r.n_images, "pipelined_ips": r.pipelined_ips,
    });
    std::fs::write(cfg.dump.join(format!("{stem}.json")), meta.to_string()).unwrap();
}

/// Đọc lại kết quả tiến trình con đã ghi. Thiếu/hỏng file → `None`.
fn load_run(dump: &Path, ep: &Ep) -> Option<EpRun> {
    let stem = dump_stem(ep);
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dump.join(format!("{stem}.json"))).ok()?).ok()?;
    let f64s = |k: &str| -> Vec<f64> { j[k].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default() };
    let open = f64s("open_ms");
    let pre = f64s("pre_ms");
    Some(EpRun {
        requested: j["requested"].as_str()?.into(),
        used: j["used"].as_str()?.into(),
        fallback_error: j["fallback_error"].as_str().map(Into::into),
        crash: None,
        open_ms: [open[0], open[1]],
        yunet_ms: f64s("yunet_ms"),
        clip_ms: f64s("clip_ms"),
        clip_batch8_ms_per_img: j["clip_batch8_ms_per_img"].as_f64(),
        yunet_flat: read_f32(&dump.join(format!("{stem}.yunet.f32"))),
        faces: f64s("faces").into_iter().map(|v| v as usize).collect(),
        clip_flat: read_f32(&dump.join(format!("{stem}.clip.f32"))),
        pre_ms: [pre[0], pre[1]],
        n_images: j["n_images"].as_u64()? as usize,
        pipelined_ips: j["pipelined_ips"].as_f64(),
    })
}

/// Tiến trình cha: với mỗi EP, sinh một tiến trình con, chờ nó xong, rồi gom kết quả.
///
/// Đây là mô hình của `pa-ai-worker` (ADR-02): worker sập thì app không sập; giám sát thấy
/// mã thoát lạ thì ghi nhận lỗi và lần sau chạy lại worker với EP CPU.
fn parent_main(cfg: &Cfg) {
    let gpus = adapters();
    for a in &gpus {
        println!("GPU {a}");
    }
    let _ = std::fs::remove_dir_all(&cfg.dump);
    let exe = std::env::current_exe().unwrap();
    let mut runs: Vec<EpRun> = Vec::new();
    for ep in &cfg.eps {
        println!("== {}", ep.label());
        let t = Instant::now();
        let out = std::process::Command::new(&exe)
            .args(["--child", &ep.arg(), "--dump"])
            .arg(&cfg.dump)
            .arg("--images")
            .arg(&cfg.images_dir)
            .arg("--models")
            .arg(&cfg.models_dir)
            .args(["--max", &cfg.max.to_string()])
            .output()
            .expect("spawn child");
        print!("{}", String::from_utf8_lossy(&out.stdout));
        let loaded = if out.status.success() { load_run(&cfg.dump, ep) } else { None };
        match loaded {
            Some(r) => runs.push(r),
            None => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let tail: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
                let tail = tail[tail.len().saturating_sub(2)..].join(" / ");
                let code = out.status.code().map_or("không có mã".into(), |c| format!("0x{:08X}", c as u32));
                println!("   CHILD CRASHED after {:.1} s: exit {code}: {tail}", t.elapsed().as_secs_f64());
                runs.push(EpRun {
                    requested: ep.label(),
                    used: "CPU (khởi động lại worker)".into(),
                    crash: Some(format!("exit {code} sau {:.1} s: {tail}", t.elapsed().as_secs_f64())),
                    ..Default::default()
                });
            }
        }
    }
    report(cfg, &gpus, &runs);
}

/// Ghi báo cáo markdown `results/ort-ep-<label>.md` và in ra màn hình.
fn report(cfg: &Cfg, gpus: &[String], runs: &[EpRun]) {
    let label = &cfg.label;
    let base = runs.iter().find(|r| r.n_images > 0);
    let (n_images, pre) = base.map_or((0, [0.0, 0.0]), |r| (r.n_images, r.pre_ms));
    let mut md = String::new();
    let _ = writeln!(md, "# Spike D4 — ort-ep · {label}\n");
    let _ = writeln!(md, "Tiêu chí (03-planning): kết quả GPU khớp CPU (sai lệch tensor < 1e-3); GPU lỗi thì tự hạ xuống CPU; ghi tốc độ ảnh/giây.\n");
    let _ = writeln!(md, "Mỗi EP chạy trong **một tiến trình con riêng** (mô phỏng `pa-ai-worker`, ADR-02); tiến trình cha giám sát mã thoát.\n");
    let _ = writeln!(md, "## Môi trường\n");
    let _ = writeln!(md, "- **ort:** 2.0.0-rc.15 (ONNX Runtime 1.31, binary tải sẵn), feature: {}", if cfg!(feature = "cuda") { "directml + cuda" } else { "directml" });
    for a in gpus {
        let _ = writeln!(md, "- **GPU {a}**");
    }
    let _ = writeln!(md, "- **CPU:** {} luồng logic", std::thread::available_parallelism().map_or(0, |n| n.get()));
    let _ = writeln!(md, "- **Ảnh:** {n_images} ảnh thật (preview 2048 px từ ảnh làm việc D3)");
    let _ = writeln!(md, "- **Model:** YuNet 2023mar (`face_detection_yunet_2023mar.onnx`, 640×640) · CLIP ViT-B/32 vision (`Xenova/clip-vit-base-patch32`, 224, embedding 512)");
    let _ = writeln!(md, "- **Tiền xử lý (CPU, 1 luồng):** YuNet {:.1} ms/ảnh · CLIP {:.1} ms/ảnh\n", pre[0], pre[1]);

    let _ = writeln!(md, "## Tốc độ (ms/ảnh, batch 1, trung vị / P95)\n");
    let _ = writeln!(md, "| EP yêu cầu | EP thực dùng | mở session (YuNet / CLIP) | YuNet | CLIP | CLIP batch 8 | ảnh/s tuần tự (1 luồng) | **ảnh/s pipeline** (tiền xử lý song song) |");
    let _ = writeln!(md, "|---|---|---:|---:|---:|---:|---:|---:|");
    for r in runs {
        if r.crash.is_some() {
            let _ = writeln!(md, "| {} | **sập tiến trình** → {} | — | — | — | — | — | — |", r.requested, r.used);
            continue;
        }
        if r.yunet_ms.is_empty() {
            let _ = writeln!(md, "| {} | **{}** (hạ cấp) | {:.0} / {:.0} ms | — | — | — | — | — |", r.requested, r.used, r.open_ms[0], r.open_ms[1]);
            continue;
        }
        let per = pct(&r.yunet_ms, 50.0) + pct(&r.clip_ms, 50.0) + r.pre_ms[0] + r.pre_ms[1];
        let _ = writeln!(
            md,
            "| {} | {} | {:.0} / {:.0} ms | {:.1} / {:.1} | {:.1} / {:.1} | {} | {:.1} | **{}** |",
            r.requested,
            r.used,
            r.open_ms[0],
            r.open_ms[1],
            pct(&r.yunet_ms, 50.0),
            pct(&r.yunet_ms, 95.0),
            pct(&r.clip_ms, 50.0),
            pct(&r.clip_ms, 95.0),
            r.clip_batch8_ms_per_img.map_or("—".into(), |v| format!("{v:.1}")),
            1000.0 / per,
            r.pipelined_ips.map_or("—".into(), |v| format!("{v:.1}"))
        );
    }

    let _ = writeln!(md, "\n## Khớp với CPU\n");
    let _ = writeln!(md, "| EP | YuNet max \\|Δ\\| (mọi output) | CLIP max \\|Δ\\| | CLIP cosine min | số mặt (CPU → EP) | < 1e-3 |");
    let _ = writeln!(md, "|---|---:|---:|---:|---:|:-:|");
    if let Some(cpu) = runs.iter().find(|r| r.requested == "CPU" && !r.yunet_flat.is_empty()) {
        for r in runs.iter().filter(|r| r.requested != "CPU" && !r.yunet_flat.is_empty()) {
            let ymax = cpu.yunet_flat.iter().zip(&r.yunet_flat).fold(0f32, |m, (p, q)| m.max((p - q).abs()));
            let cmax = cpu.clip_flat.iter().zip(&r.clip_flat).fold(0f32, |m, (p, q)| m.max((p - q).abs()));
            let mut cos_min = 1f32;
            for (a, b) in cpu.clip_flat.chunks(512).zip(r.clip_flat.chunks(512)) {
                let (na, nb) = (models::l2norm(a), models::l2norm(b));
                cos_min = cos_min.min(na.iter().zip(&nb).map(|(x, y)| x * y).sum());
            }
            let (fa, fb): (usize, usize) = (cpu.faces.iter().sum(), r.faces.iter().sum());
            let _ = writeln!(
                md,
                "| {} | {:.2e} | {:.2e} | {:.6} | {fa} → {fb} | {} |",
                r.requested,
                ymax,
                cmax,
                cos_min,
                if ymax < 1e-3 && cmax < 1e-3 { "✅" } else { "❌" }
            );
        }
    }
    let _ = writeln!(md, "\n## Hạ cấp và sập tiến trình\n");
    for r in runs {
        if let Some(e) = &r.fallback_error {
            let _ = writeln!(md, "- {}: ORT trả lỗi khi mở session → tự dùng **{}**. Lỗi: `{}`", r.requested, r.used, e.lines().next().unwrap_or(""));
        }
        if let Some(c) = &r.crash {
            let _ = writeln!(md, "- {}: **tiến trình con sập** (lỗi native, không bắt được trong tiến trình) → cha ghi nhận, chạy lại bằng CPU. `{c}`", r.requested);
        }
    }
    std::fs::create_dir_all(&cfg.out).unwrap();
    let path = cfg.out.join(format!("ort-ep-{label}.md"));
    std::fs::write(&path, &md).unwrap();
    println!("\n{md}\nwrote {}", path.display());
}
