//! Test tích hợp: `pa_ai::Supervisor` điều khiển binary `pa-ai-worker` thật.
//!
//! - Sập cứng giả lập bằng `TestAbort` (worker `abort()` như driver DirectML trên Intel UHD ở D4):
//!   supervisor phải hạ EP, chạy lại yêu cầu, và vẫn phục vụ tiếp sau khi sập trên CPU.
//! - Với model thật (YuNet trong `PA_AI_MODELS`, mặc định `D:\dev\models`; bỏ qua nếu thiếu):
//!   nạp theo kế hoạch EP tự động (GPU rời nếu có), chạy, giả lập sập, kiểm tra model được nạp lại
//!   trên EP sau và kết quả khớp (sai lệch < 1e-3, ADR-02).

use pa_ai::protocol::TEST_OPS_ENV;
use pa_ai::{
    AiError, ExecutionProvider, InferBatch, LoadModel, Supervisor, SupervisorConfig, Tensor, TensorData, TensorSource,
};
use std::path::PathBuf;

/// Cấu hình trỏ tới worker do Cargo build cho test này, bật thao tác test.
fn config() -> SupervisorConfig {
    let mut cfg = SupervisorConfig::new(env!("CARGO_BIN_EXE_pa-ai-worker"));
    cfg.env.push((TEST_OPS_ENV.to_string(), "1".to_string()));
    cfg
}

#[test]
fn probe_then_cpu_worker_answers_health() {
    let mut cfg = config();
    cfg.plan = Some(vec![ExecutionProvider::Cpu]);
    let sup = Supervisor::start(cfg).expect("start");
    assert_eq!(sup.current_ep(), ExecutionProvider::Cpu);
    let h = sup.health().expect("health");
    assert_eq!(h.ep, ExecutionProvider::Cpu);
    assert!(h.models.is_empty());
    // Model không tồn tại: lỗi của yêu cầu, worker vẫn sống.
    let e = sup
        .load_model(LoadModel {
            model: "thiếu".into(),
            path: PathBuf::from("D:/không có/model.onnx"),
        })
        .unwrap_err();
    assert!(matches!(e, AiError::Worker(_)), "{e}");
    assert!(sup.health().is_ok());
    assert!(sup.crashes().is_empty());
}

/// Hai worker CPU nối tiếp: sập lần 1 → chạy lại trên EP sau; sập cả EP cuối → lỗi `Crashed`;
/// yêu cầu kế tiếp vẫn sinh worker mới (CPU không bị chặn vĩnh viễn).
#[test]
fn hard_crash_moves_to_next_ep_and_recovers() {
    let mut cfg = config();
    cfg.plan = Some(vec![ExecutionProvider::Cpu, ExecutionProvider::Cpu]);
    let sup = Supervisor::start(cfg).expect("start");
    let e = sup.test_abort().unwrap_err();
    assert!(matches!(e, AiError::Crashed { .. }), "{e}");
    let crashes = sup.crashes();
    assert_eq!(crashes.len(), 2, "{crashes:?}");
    assert!(crashes[0].reason.contains("TestAbort"), "{}", crashes[0].reason);
    assert!(sup.blocked_adapters().is_empty(), "CPU không bị chặn");
    assert_eq!(sup.health().expect("worker mới").ep, ExecutionProvider::Cpu);
}

/// Thư mục model (gitignored, xem spike D4).
fn models_dir() -> PathBuf {
    std::env::var_os("PA_AI_MODELS").map_or_else(|| PathBuf::from(r"D:\dev\models"), PathBuf::from)
}

#[test]
fn real_model_survives_crash_and_matches_after_fallback() {
    let path = models_dir().join("face_detection_yunet_2023mar.onnx");
    if !path.is_file() {
        eprintln!("bỏ qua: không có {}", path.display());
        return;
    }
    let sup = Supervisor::start(config()).expect("start");
    let plan = sup.plan();
    eprintln!("kế hoạch EP: {plan:?}; GPU: {:?}", sup.adapters());
    assert_eq!(plan.last(), Some(&ExecutionProvider::Cpu));

    let info = sup
        .load_model(LoadModel {
            model: "yunet".into(),
            path,
        })
        .expect("nạp YuNet");
    eprintln!(
        "YuNet trên {} ({:.0} ms, hạ cấp: {:?})",
        info.ep, info.open_ms, info.fallback_reason
    );
    let input = &info.inputs[0];
    let shape: Vec<i64> = input
        .shape
        .iter()
        .enumerate()
        .map(|(i, &d)| {
            if d > 0 {
                d
            } else if i == 0 {
                1
            } else {
                640
            }
        })
        .collect();
    let n: i64 = shape.iter().product();
    let values: Vec<f32> = (0..n).map(|i| ((i * 37) % 251) as f32).collect();
    let batch = InferBatch {
        model: "yunet".into(),
        inputs: vec![(
            input.name.clone(),
            TensorSource::Inline {
                tensor: Tensor::f32(shape, values),
            },
        )],
    };
    let first = sup.infer(batch.clone()).expect("chạy lần 1");
    assert!(!first.outputs.is_empty());

    if plan.len() > 1 {
        // Giả lập driver sập trên GPU: supervisor chuyển EP, nạp lại YuNet, yêu cầu sau chạy được.
        let _ = sup.test_abort();
        assert_eq!(sup.crashes()[0].ep, plan[0]);
        assert_eq!(sup.health().expect("health").models, ["yunet"]);
        let second = sup.infer(batch).expect("chạy lần 2 sau khi hạ EP");
        let max_diff = first
            .outputs
            .iter()
            .zip(&second.outputs)
            .flat_map(|(a, b)| match (&a.tensor.data, &b.tensor.data) {
                (TensorData::F32(x), TensorData::F32(y)) => {
                    x.iter().zip(y).map(|(p, q)| (p - q).abs()).collect::<Vec<_>>()
                }
                _ => Vec::new(),
            })
            .fold(0.0f32, f32::max);
        eprintln!("lệch tối đa {} so với {}: {max_diff:e}", plan[0], sup.current_ep());
        assert!(max_diff < 1e-3, "lệch {max_diff}");
        assert!(
            !sup.blocked_adapters().is_empty(),
            "GPU làm sập phải vào danh sách chặn"
        );
    }
}
