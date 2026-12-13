//! Creative LUT dùng để thử bước 10.
//!
//! Lấy file `.cube` đầu tiên trong `D:\dev\lut-samples` (đổi bằng biến `PA_LUT_DIR`). Nếu không có,
//! tự sinh một LUT "film" 33³ cố ý phi tuyến, để nội suy tứ diện thật sự bị thử thách.

use crate::color::Lut;
use std::path::Path;

/// Đọc nội dung file `.cube` (Adobe/Resolve) dạng 3D. Bỏ qua TITLE/DOMAIN.
/// Lỗi nếu thiếu `LUT_3D_SIZE` hoặc số dòng giá trị không khớp.
pub fn parse_cube(text: &str) -> Result<Lut, String> {
    let mut size = 0usize;
    let mut data = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(v) = l.strip_prefix("LUT_3D_SIZE") {
            size = v.trim().parse().map_err(|e| format!("LUT_3D_SIZE: {e}"))?;
            continue;
        }
        if l.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            continue; // TITLE, DOMAIN_MIN/MAX, LUT_1D_SIZE…
        }
        let v: Vec<f32> = l.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        if v.len() == 3 {
            data.extend(v);
        }
    }
    if size < 2 || data.len() != size * size * size * 3 {
        return Err(format!("bad cube: size {size}, {} values", data.len()));
    }
    Ok(Lut { size, data })
}

/// Sinh LUT tổng hợp n³: vùng sáng ấm, vùng tối xanh ngọc, nâng đen, đường S nhẹ, xoay hue ở tông giữa.
pub fn synthetic(size: usize) -> Lut {
    let mut data = Vec::with_capacity(size * size * size * 3);
    let s = (size - 1) as f32;
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                let (r, g, b) = (r as f32 / s, g as f32 / s, b as f32 / s);
                let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let sc = |x: f32| x * x * (3.0 - 2.0 * x); // smoothstep S
                let mut o = [r, g, b].map(|x| 0.04 + 0.92 * (0.65 * x + 0.35 * sc(x)));
                // split tone
                let sh = (1.0 - l).powi(2) * 0.06;
                let hi = l.powi(2) * 0.05;
                o[0] += hi - sh * 0.5;
                o[1] += hi * 0.4 + sh * 0.2;
                o[2] += sh - hi * 0.6;
                // hue twist: rotate chroma a little, more in the mids
                let m = (o[0] + o[1] + o[2]) / 3.0;
                let a = 0.25 * (std::f32::consts::PI * l).sin();
                let (ca, sa) = (a.cos(), a.sin());
                let (u, v) = (o[0] - m, o[2] - m);
                o[0] = m + u * ca - v * sa;
                o[2] = m + u * sa + v * ca;
                data.extend(o.map(|x| x.clamp(0.0, 1.0)));
            }
        }
    }
    Lut { size, data }
}

/// Chọn LUT để thử. Trả về (LUT, tên mô tả để ghi vào báo cáo).
pub fn load() -> (Lut, String) {
    let dir = std::env::var_os("PA_LUT_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| Path::new(r"D:\dev\lut-samples").to_path_buf());
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut cubes: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cube")))
            .collect();
        cubes.sort();
        for p in cubes {
            if let Ok(t) = std::fs::read_to_string(&p) {
                if let Ok(l) = parse_cube(&t) {
                    let name = format!("{} ({}³)", p.file_name().unwrap().to_string_lossy(), l.size);
                    return (l, name);
                }
            }
        }
    }
    (synthetic(33), "tổng hợp \"film\" 33³ (không có .cube mẫu)".into())
}
