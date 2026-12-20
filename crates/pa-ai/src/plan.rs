//! Kế hoạch chọn EP (ADR-02, sau spike D4): thứ tự các EP supervisor sẽ thử, từ nhanh nhất tới
//! CPU.
//!
//! - **Windows:** GPU rời qua DirectML (nhiều VRAM trước) → CPU. GPU tích hợp **không** dùng mặc
//!   định (DirectML trên Intel UHD làm sập tiến trình ở D4), adapter phần mềm (Microsoft Basic
//!   Render Driver) luôn bỏ qua. Thứ tự DXGI không đáng tin: trên laptop Optimus #0 là Intel.
//! - **macOS:** CoreML → CPU.
//! - Adapter nằm trong danh sách chặn (đã từng làm worker sập, khoá [`AdapterInfo::key`]) bị bỏ.

use crate::protocol::{AdapterInfo, ExecutionProvider};

/// PCI vendor id của Intel.
const VENDOR_INTEL: u32 = 0x8086;

/// VRAM riêng tối thiểu để coi là GPU rời (byte). GPU tích hợp thường báo 128–512 MB.
const MIN_DISCRETE_VRAM: u64 = 1 << 30;

/// VRAM riêng tối thiểu để coi một GPU Intel là rời (Arc có 4–16 GB; UHD/Iris báo ≤ 1 GB).
const MIN_INTEL_DISCRETE_VRAM: u64 = 2 << 30;

/// Adapter có phải GPU rời dùng được cho AI không (theo heuristic VRAM + vendor ở trên).
pub fn is_discrete(a: &AdapterInfo) -> bool {
    if a.software {
        return false;
    }
    let min = if a.vendor_id == VENDOR_INTEL {
        MIN_INTEL_DISCRETE_VRAM
    } else {
        MIN_DISCRETE_VRAM
    };
    a.dedicated_vram >= min
}

/// Lập kế hoạch EP cho máy hiện tại.
///
/// - `adapters`: GPU do worker liệt kê ([`crate::protocol::Hello::adapters`]).
/// - `compiled_eps`: EP được biên dịch vào worker (vd. `["cpu", "directml"]`).
/// - `blocked`: khoá adapter đã bị chặn ([`AdapterInfo::key`]).
///
/// Luôn kết thúc bằng [`ExecutionProvider::Cpu`] và không có phần tử trùng.
pub fn auto_plan(adapters: &[AdapterInfo], compiled_eps: &[String], blocked: &[String]) -> Vec<ExecutionProvider> {
    let has = |ep: &str| compiled_eps.iter().any(|e| e == ep);
    let mut plan = Vec::new();
    if has("directml") {
        let mut gpus: Vec<&AdapterInfo> = adapters
            .iter()
            .filter(|a| is_discrete(a) && !blocked.contains(&a.key()))
            .collect();
        gpus.sort_by_key(|a| std::cmp::Reverse(a.dedicated_vram));
        plan.extend(
            gpus.into_iter()
                .map(|a| ExecutionProvider::DirectMl { device_id: a.index }),
        );
    }
    if has("coreml") && !blocked.iter().any(|b| b == "coreml") {
        plan.push(ExecutionProvider::CoreMl);
    }
    plan.push(ExecutionProvider::Cpu);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(index: u32, name: &str, vendor_id: u32, vram_mb: u64, software: bool) -> AdapterInfo {
        AdapterInfo {
            index,
            name: name.into(),
            vendor_id,
            device_id: 0x1234,
            dedicated_vram: vram_mb << 20,
            software,
        }
    }

    /// Máy dev (D4): #0 Intel UHD, #1 GTX 1650 Ti, #2 Basic Render → chỉ dùng #1 rồi CPU.
    #[test]
    fn optimus_laptop_prefers_discrete_and_skips_igpu_and_software() {
        let adapters = [
            gpu(0, "Intel(R) UHD Graphics", 0x8086, 128, false),
            gpu(1, "NVIDIA GeForce GTX 1650 Ti", 0x10de, 3_996, false),
            gpu(2, "Microsoft Basic Render Driver", 0x1414, 0, true),
        ];
        let eps = ["cpu".to_string(), "directml".to_string()];
        assert_eq!(
            auto_plan(&adapters, &eps, &[]),
            [ExecutionProvider::DirectMl { device_id: 1 }, ExecutionProvider::Cpu]
        );
        // GPU đã bị chặn (từng làm sập worker) → chỉ còn CPU.
        assert_eq!(
            auto_plan(&adapters, &eps, &[adapters[1].key()]),
            [ExecutionProvider::Cpu]
        );
        // Worker không có DirectML → CPU.
        assert_eq!(
            auto_plan(&adapters, &["cpu".to_string()], &[]),
            [ExecutionProvider::Cpu]
        );
    }

    /// Nhiều GPU rời: VRAM lớn trước; Intel Arc (8 GB) được coi là rời.
    #[test]
    fn multiple_discrete_sorted_by_vram() {
        let adapters = [
            gpu(0, "Intel(R) Arc(TM) A750", 0x8086, 8_192, false),
            gpu(1, "NVIDIA GeForce RTX 3050", 0x10de, 6_144, false),
            gpu(2, "AMD Radeon(TM) Graphics", 0x1002, 512, false),
        ];
        let eps = ["cpu".to_string(), "directml".to_string()];
        assert_eq!(
            auto_plan(&adapters, &eps, &[]),
            [
                ExecutionProvider::DirectMl { device_id: 0 },
                ExecutionProvider::DirectMl { device_id: 1 },
                ExecutionProvider::Cpu
            ]
        );
    }

    #[test]
    fn macos_uses_coreml_then_cpu() {
        let eps = ["cpu".to_string(), "coreml".to_string()];
        assert_eq!(
            auto_plan(&[], &eps, &[]),
            [ExecutionProvider::CoreMl, ExecutionProvider::Cpu]
        );
        assert_eq!(auto_plan(&[], &eps, &["coreml".to_string()]), [ExecutionProvider::Cpu]);
    }
}
