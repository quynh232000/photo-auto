//! Đo thông lượng phân tích culling (05 §4.1) trên một thư mục ảnh JPEG (thường là
//! `cache/previews` của một dự án), qua supervisor + worker thật.
//!
//! ```powershell
//! $env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
//! cargo build --release -p pa-ai-worker --bins --examples
//! & D:\dev\target\photo-auto\release\examples\analyze_bench.exe <thư mục jpg> [--max 200] [--threads 3] [--cpu]
//! ```
//!
//! - `--threads K`: K luồng, mỗi luồng giải mã JPEG + tiền xử lý rồi gửi worker. Supervisor xếp
//!   các yêu cầu tuần tự, nên K > 1 cho tiền xử lý chồng lên suy luận.
//! - `--cpu`: ép kế hoạch EP chỉ có CPU.
//!
//! Đọc model ở `PA_AI_MODELS` (mặc định `D:\dev\models`). Chỉ đọc ảnh, không ghi gì.

use pa_ai::{Analyzer, ExecutionProvider, Supervisor, SupervisorConfig, prepare};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dir: Option<PathBuf> = None;
    let (mut max, mut threads, mut cpu) = (200usize, 3usize, false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--max" => max = args.next().and_then(|v| v.parse().ok()).unwrap_or(max),
            "--threads" => threads = args.next().and_then(|v| v.parse().ok()).unwrap_or(threads).max(1),
            "--cpu" => cpu = true,
            _ => dir = Some(PathBuf::from(a)),
        }
    }
    let Some(dir) = dir else {
        eprintln!("cách dùng: analyze_bench <thư mục jpg> [--max N] [--threads K] [--cpu]");
        std::process::exit(2);
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("đọc thư mục")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
        })
        .collect();
    files.sort();
    files.truncate(max);

    // Worker nằm cạnh exe ví dụ: target/<profile>/examples/ → target/<profile>/pa-ai-worker.
    let exe = std::env::current_exe().expect("exe");
    let worker = exe
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join(pa_ai::WORKER_EXE_NAME))
        .expect("thư mục worker");
    let mut cfg = SupervisorConfig::new(worker);
    if cpu {
        cfg.plan = Some(vec![ExecutionProvider::Cpu]);
    }
    let models = std::env::var_os("PA_AI_MODELS").map_or_else(|| PathBuf::from(r"D:\dev\models"), PathBuf::from);
    let t_start = Instant::now();
    let sup = Supervisor::start(cfg).expect("khởi động worker");
    let analyzer = Analyzer::start(sup, &[models]).expect("nạp model");
    println!(
        "khởi động AI: {:.0} ms, kế hoạch {:?}",
        t_start.elapsed().as_secs_f64() * 1e3,
        analyzer.supervisor().plan()
    );
    for m in analyzer.models() {
        println!(
            "  {} trên {} ({:.0} ms mở, hạ cấp: {:?})",
            m.model, m.ep, m.open_ms, m.fallback_reason
        );
    }

    let next = AtomicUsize::new(0);
    let stats = Mutex::new((Vec::<[f64; 4]>::new(), 0usize, 0usize));
    let t0 = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(i) else { break };
                    let td = Instant::now();
                    let img = match image::open(path) {
                        Ok(i) => i.into_rgb8(),
                        Err(e) => {
                            eprintln!("{}: {e}", path.display());
                            continue;
                        }
                    };
                    let decode_ms = td.elapsed().as_secs_f64() * 1e3;
                    let a = analyzer.analyze(prepare(&img)).expect("phân tích");
                    let mut st = stats.lock().unwrap();
                    st.0.push([
                        decode_ms,
                        a.timings.prepare_ms,
                        a.timings.faces_ms,
                        a.timings.embedding_ms,
                    ]);
                    st.1 += a.faces.len();
                    st.2 += usize::from(!a.faces.is_empty());
                }
            });
        }
    });
    let wall = t0.elapsed().as_secs_f64();
    let (rows, faces, with_faces) = stats.into_inner().unwrap();
    let n = rows.len().max(1) as f64;
    let mean = |k: usize| rows.iter().map(|r| r[k]).sum::<f64>() / n;
    println!(
        "{} ảnh, {threads} luồng, EP cuối {}: {:.1} ảnh/s ({:.2} s)",
        rows.len(),
        analyzer.supervisor().current_ep(),
        rows.len() as f64 / wall,
        wall
    );
    println!(
        "  trung bình ms/ảnh: giải mã {:.1} · tiền xử lý {:.1} · mặt {:.1} · embedding {:.1}",
        mean(0),
        mean(1),
        mean(2),
        mean(3)
    );
    println!(
        "  {faces} mặt trên {with_faces} ảnh; sập: {}",
        analyzer.supervisor().crashes().len()
    );
}
