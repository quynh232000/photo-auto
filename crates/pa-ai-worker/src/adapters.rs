//! Liệt kê GPU theo thứ tự DXGI (Windows); thứ tự này cũng là `device_id` của DirectML.
//!
//! Chỉ đọc mô tả adapter, không tạo thiết bị D3D12, nên an toàn kể cả trên driver lỗi.

use pa_ai::AdapterInfo;

/// Cờ `DXGI_ADAPTER_FLAG_SOFTWARE` (Microsoft Basic Render Driver).
#[cfg(windows)]
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

/// GPU theo thứ tự DXGI; rỗng nếu không tạo được factory hoặc không phải Windows.
#[cfg(windows)]
pub fn list() -> Vec<AdapterInfo> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    let mut out = Vec::new();
    // SAFETY: gọi API COM DXGI chỉ đọc; factory và adapter được thả khi ra khỏi phạm vi.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return out;
        };
        let mut i = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            if let Ok(d) = adapter.GetDesc1() {
                let name = String::from_utf16_lossy(&d.Description)
                    .trim_end_matches('\0')
                    .to_string();
                out.push(AdapterInfo {
                    index: i,
                    name,
                    vendor_id: d.VendorId,
                    device_id: d.DeviceId,
                    dedicated_vram: d.DedicatedVideoMemory as u64,
                    software: d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0,
                });
            }
            i += 1;
        }
    }
    out
}

/// Ngoài Windows chưa liệt kê GPU (CoreML tự chọn thiết bị).
#[cfg(not(windows))]
pub fn list() -> Vec<AdapterInfo> {
    Vec::new()
}
