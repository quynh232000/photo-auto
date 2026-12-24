//! Test tích hợp: `pa_ai::Analyzer` với worker thật và model culling thật (YuNet, landmarker, embedding trong
//! `PA_AI_MODELS`, mặc định `D:\dev\models`; bỏ qua nếu thiếu).
//!
//! Kiểm: model nạp được theo kế hoạch EP tự động, embedding 960 chiều chuẩn hoá L2, ảnh giống
//! nhau cho cosine ≈ 1, ảnh khác hẳn cho cosine thấp hơn rõ, và kết quả giữ nguyên sau khi worker
//! sập và hạ về CPU.

use pa_ai::protocol::TEST_OPS_ENV;
use pa_ai::{Analyzer, CULLING_MODELS, Supervisor, SupervisorConfig, cosine, embedding_input, prepare};
use std::path::PathBuf;

/// Thư mục model (gitignored, xem spike D4).
fn models_dir() -> PathBuf {
    std::env::var_os("PA_AI_MODELS").map_or_else(|| PathBuf::from(r"D:\dev\models"), PathBuf::from)
}

/// Ảnh tổng hợp: gradient màu + các khối, `seed` đổi bố cục.
fn synthetic(seed: u32) -> image::RgbImage {
    image::RgbImage::from_fn(1024, 683, |x, y| {
        let block = ((x / (64 + seed * 16)) + (y / 48)) % 3;
        let base = [(x * 255 / 1024) as u8, (y * 255 / 683) as u8, (128 + seed * 40) as u8];
        if block == 0 {
            image::Rgb([base[2], base[0], base[1]])
        } else {
            image::Rgb(base)
        }
    })
}

#[test]
fn analyzer_runs_real_models_and_survives_crash() {
    let dir = models_dir();
    if CULLING_MODELS.iter().any(|m| !dir.join(m.file).is_file()) {
        eprintln!("bỏ qua: thiếu model trong {}", dir.display());
        return;
    }
    let mut cfg = SupervisorConfig::new(env!("CARGO_BIN_EXE_pa-ai-worker"));
    cfg.env.push((TEST_OPS_ENV.to_string(), "1".to_string()));
    let sup = Supervisor::start(cfg).expect("start");
    let analyzer = Analyzer::start(sup, &[dir]).expect("nạp model");
    for m in analyzer.models() {
        eprintln!(
            "{} trên {} ({:.0} ms, hạ cấp: {:?})",
            m.model, m.ep, m.open_ms, m.fallback_reason
        );
    }

    let a = analyzer.analyze(prepare(&synthetic(0))).expect("phân tích");
    assert_eq!(a.embedding.len(), 960);
    assert!((cosine(&a.embedding, &a.embedding) - 1.0).abs() < 1e-4);
    assert!(a.faces.is_empty(), "ảnh tổng hợp không có mặt: {:?}", a.faces);
    assert_eq!(a.quality.sharpness_cells.len(), 16);
    eprintln!("timings {:?}", a.timings);

    let only = analyzer.embed(embedding_input(&synthetic(0))).expect("chỉ embedding");
    assert!(cosine(&a.embedding, &only) > 0.999);

    let same = analyzer.analyze(prepare(&synthetic(0))).expect("lần 2");
    let other = analyzer.analyze(prepare(&synthetic(3))).expect("ảnh khác");
    let c_same = cosine(&a.embedding, &same.embedding);
    let c_other = cosine(&a.embedding, &other.embedding);
    assert!(c_same > 0.999, "{c_same}");
    assert!(c_other < c_same - 0.02, "{c_other} vs {c_same}");

    // Sập giả lập: supervisor hạ EP (GPU → CPU, hoặc CPU → CPU mới), nạp lại cả hai model.
    // TestAbort được chạy lại trên mọi EP nên cuối cùng trả `Crashed`; điều cần kiểm là phục hồi.
    let _ = analyzer.supervisor().test_abort();
    assert!(!analyzer.supervisor().crashes().is_empty());
    let after = analyzer.analyze(prepare(&synthetic(0))).expect("sau khi sập");
    let c_after = cosine(&a.embedding, &after.embedding);
    eprintln!("sau sập: EP {} cosine {c_after}", analyzer.supervisor().current_ep());
    assert!(c_after > 0.999, "{c_after}");
}
