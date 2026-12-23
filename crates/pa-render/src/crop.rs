//! Cắt/xoay theo `EditRecipe.crop` khi xuất full-size, khớp 1-1 với
//! `packages/gl-pipeline/src/crop.ts` (preview WebGL2).
//!
//! Quy ước (toạ độ ảnh đã xoay theo EXIF, trục y hướng xuống, đơn vị pixel):
//! tâm khung cắt `pc = ((x + w/2)·W, (y + h/2)·H)`, kích thước theo trục riêng của khung
//! `w·W × h·H`, `angle` (độ) dương = ảnh quay theo chiều kim đồng hồ trong ảnh xuất. Điểm ảnh xuất
//! lệch `d` so với tâm khung lấy mẫu tại `p = pc + R(−angle)·d`.
//!
//! Không xoay (hoặc bội 360°): sao chép đúng pixel (không nội suy). Có xoay: nội suy song tuyến,
//! kẹp ở mép ảnh (giao diện đã ràng buộc khung cắt nằm trong ảnh).

use pa_color::CropRect;

const EPS: f32 = 1e-5;

/// Cách lấy mẫu điểm ảnh nguồn cho một vùng cắt.
#[derive(Debug, Clone, Copy)]
enum Sampling {
    /// Cắt chữ nhật không xoay: nguồn `(x0 + dx, y0 + dy)`.
    Offset { x0: usize, y0: usize },
    /// Có xoay: chỉ số pixel nguồn `sx = m[0]·dx + m[1]·dy + m[2]`, `sy = m[3]·dx + m[4]·dy + m[5]`.
    Affine { m: [f32; 6] },
}

/// Ánh xạ điểm ảnh xuất → nguồn cho một vùng cắt hợp lệ, khác toàn ảnh.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CropMap {
    /// Chiều rộng ảnh xuất (px).
    pub(crate) width: usize,
    /// Chiều cao ảnh xuất (px).
    pub(crate) height: usize,
    src_w: usize,
    src_h: usize,
    sampling: Sampling,
}

impl CropMap {
    /// Dựng ánh xạ cho ảnh nguồn `src_w × src_h` (đã xoay theo EXIF).
    ///
    /// Trả `None` khi không cần cắt: không có `crop`, phủ toàn ảnh không xoay, hoặc giá trị
    /// không hợp lệ (NaN, kích thước ≤ 0).
    pub(crate) fn new(crop: Option<&CropRect>, src_w: usize, src_h: usize) -> Option<Self> {
        let c = crop?;
        if src_w == 0 || src_h == 0 {
            return None;
        }
        let finite = [c.x, c.y, c.w, c.h, c.angle].iter().all(|v| v.is_finite());
        if !finite || c.w <= 0.0 || c.h <= 0.0 {
            return None;
        }
        let turns = c.angle / 360.0;
        let no_rotation = (turns - turns.round()).abs() < EPS / 360.0;
        let full = c.x.abs() < EPS && c.y.abs() < EPS && (c.w - 1.0).abs() < EPS && (c.h - 1.0).abs() < EPS;
        if full && no_rotation {
            return None;
        }

        let (fw, fh) = (src_w as f32, src_h as f32);
        let width = ((c.w * fw).round() as usize).max(1);
        let height = ((c.h * fh).round() as usize).max(1);

        let sampling = if no_rotation {
            let x0 = ((c.x * fw).round().max(0.0) as usize).min(src_w.saturating_sub(width));
            let y0 = ((c.y * fh).round().max(0.0) as usize).min(src_h.saturating_sub(height));
            Sampling::Offset { x0, y0 }
        } else {
            let rad = c.angle.to_radians();
            // Bỏ sai số f32 của sin/cos để xoay bội 90° cho hệ số đúng 0/±1.
            let snap = |v: f32| if v.abs() < 1e-6 { 0.0 } else { v };
            let (s, co) = (snap(rad.sin()), snap(rad.cos()));
            let pcx = (c.x + c.w / 2.0) * fw;
            let pcy = (c.y + c.h / 2.0) * fh;
            // Khung xuất dùng đúng `width × height` pixel (tỉ lệ 1:1 với nguồn) quanh `pc`.
            let hw = width as f32 / 2.0;
            let hh = height as f32 / 2.0;
            // Tâm điểm ảnh xuất (dx + ½, dy + ½) → điểm nguồn, rồi trừ ½ để ra chỉ số pixel.
            Sampling::Affine {
                m: [
                    co,
                    s,
                    pcx + co * (0.5 - hw) + s * (0.5 - hh) - 0.5,
                    -s,
                    co,
                    pcy - s * (0.5 - hw) + co * (0.5 - hh) - 0.5,
                ],
            }
        };
        let (width, height) = match sampling {
            Sampling::Offset { .. } => (width.min(src_w), height.min(src_h)),
            Sampling::Affine { .. } => (width, height),
        };
        Some(Self {
            width,
            height,
            src_w,
            src_h,
            sampling,
        })
    }

    /// Vùng cắt không xoay: mỗi hàng/cột xuất nằm trọn trên một hàng/cột nguồn.
    pub(crate) fn is_axis_aligned(&self) -> bool {
        matches!(self.sampling, Sampling::Offset { .. })
    }

    /// Toạ độ chuẩn hoá (0..1, theo ảnh nguồn đã xoay EXIF) của tâm điểm ảnh xuất `(dx, dy)`, cùng quy
    /// ước với UV của preview. Dùng để tra mask bước 4, vốn dựng trên ảnh **chưa cắt**.
    #[inline]
    pub(crate) fn source_uv(&self, dx: usize, dy: usize) -> [f32; 2] {
        let (sx, sy) = match self.sampling {
            Sampling::Offset { x0, y0 } => ((x0 + dx) as f32, (y0 + dy) as f32),
            Sampling::Affine { m } => {
                let (fdx, fdy) = (dx as f32, dy as f32);
                (m[0] * fdx + m[1] * fdy + m[2], m[3] * fdx + m[4] * fdy + m[5])
            }
        };
        [(sx + 0.5) / self.src_w as f32, (sy + 0.5) / self.src_h as f32]
    }

    /// Điểm ảnh xuất `(dx, dy)` lấy từ nguồn qua `fetch(x, y)` (chỉ gọi với toạ độ hợp lệ).
    #[inline]
    pub(crate) fn sample(&self, dx: usize, dy: usize, fetch: &impl Fn(usize, usize) -> [f32; 3]) -> [f32; 3] {
        match self.sampling {
            Sampling::Offset { x0, y0 } => fetch(x0 + dx, y0 + dy),
            Sampling::Affine { m } => {
                let (fdx, fdy) = (dx as f32, dy as f32);
                // Mẫu gần trùng tâm pixel (xoay bội 90°): dùng đúng pixel đó, không nội suy.
                let snap = |v: f32| {
                    let r = v.round();
                    if (v - r).abs() < 1e-3 { r } else { v }
                };
                let sx = snap(m[0] * fdx + m[1] * fdy + m[2]).clamp(0.0, (self.src_w - 1) as f32);
                let sy = snap(m[3] * fdx + m[4] * fdy + m[5]).clamp(0.0, (self.src_h - 1) as f32);
                let x0 = sx.floor() as usize;
                let y0 = sy.floor() as usize;
                let tx = sx - x0 as f32;
                let ty = sy - y0 as f32;
                if tx == 0.0 && ty == 0.0 {
                    return fetch(x0, y0);
                }
                let x1 = (x0 + 1).min(self.src_w - 1);
                let y1 = (y0 + 1).min(self.src_h - 1);
                let p00 = fetch(x0, y0);
                let p10 = fetch(x1, y0);
                let p01 = fetch(x0, y1);
                let p11 = fetch(x1, y1);
                std::array::from_fn(|i| {
                    let top = p00[i] + (p10[i] - p00[i]) * tx;
                    let bottom = p01[i] + (p11[i] - p01[i]) * tx;
                    top + (bottom - top) * ty
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32, angle: f32) -> CropRect {
        CropRect { x, y, w, h, angle }
    }

    /// Ảnh thử: giá trị mã hoá toạ độ để kiểm tra pixel lấy đúng chỗ.
    fn coord(x: usize, y: usize) -> [f32; 3] {
        [x as f32, y as f32, 0.0]
    }

    #[test]
    fn identity_and_invalid_crops_are_skipped() {
        assert!(CropMap::new(None, 10, 10).is_none());
        assert!(CropMap::new(Some(&rect(0.0, 0.0, 1.0, 1.0, 0.0)), 10, 10).is_none());
        assert!(CropMap::new(Some(&rect(0.0, 0.0, 1.0, 1.0, 360.0)), 10, 10).is_none());
        assert!(CropMap::new(Some(&rect(0.0, 0.0, 0.0, 1.0, 0.0)), 10, 10).is_none());
        assert!(CropMap::new(Some(&rect(f32::NAN, 0.0, 0.5, 1.0, 0.0)), 10, 10).is_none());
    }

    #[test]
    fn axis_aligned_crop_copies_exact_pixels() {
        let m = CropMap::new(Some(&rect(0.25, 0.5, 0.5, 0.25, 0.0)), 40, 20).expect("crop");
        assert_eq!((m.width, m.height), (20, 5));
        assert_eq!(m.sample(0, 0, &coord), [10.0, 10.0, 0.0]);
        assert_eq!(m.sample(19, 4, &coord), [29.0, 14.0, 0.0]);
        assert_eq!(m.source_uv(0, 0), [10.5 / 40.0, 10.5 / 20.0]);
    }

    #[test]
    fn axis_aligned_crop_never_reads_out_of_bounds() {
        let m = CropMap::new(Some(&rect(0.9, 0.9, 0.2, 0.2, 0.0)), 10, 10).expect("crop");
        let (w, h) = (m.width, m.height);
        let p = m.sample(w - 1, h - 1, &coord);
        assert!(p[0] <= 9.0 && p[1] <= 9.0);
    }

    /// Xoay 90° (nút xoay phải) phải ra đúng phép xoay pixel, không nội suy.
    #[test]
    fn quarter_turn_matches_pixel_rotation() {
        let (w, h) = (6, 4);
        // Khung cắt toàn ảnh xoay 90°: khung xuất `h × w` quanh tâm ảnh.
        let c = rect(
            0.5 - 0.5 * h as f32 / w as f32,
            0.5 - 0.5 * w as f32 / h as f32,
            h as f32 / w as f32,
            w as f32 / h as f32,
            90.0,
        );
        let m = CropMap::new(Some(&c), w, h).expect("crop");
        assert_eq!((m.width, m.height), (h, w));
        for dy in 0..m.height {
            for dx in 0..m.width {
                // Ảnh quay theo chiều kim đồng hồ: điểm xuất (dx, dy) ← nguồn (dy, h − 1 − dx).
                assert_eq!(m.sample(dx, dy, &coord), coord(dy, h - 1 - dx), "dx={dx} dy={dy}");
            }
        }
    }

    /// Xoay nhỏ: tâm khung xuất lấy mẫu tại tâm vùng cắt trên ảnh nguồn.
    #[test]
    fn small_rotation_keeps_center() {
        let m = CropMap::new(Some(&rect(0.25, 0.25, 0.5, 0.5, 5.0)), 101, 101).expect("crop");
        let (cx, cy) = (m.width / 2, m.height / 2);
        let p = m.sample(cx, cy, &coord);
        assert!((p[0] - 50.0).abs() < 0.6 && (p[1] - 50.0).abs() < 0.6, "{p:?}");
        // Toạ độ tra mask chỉ đúng vào điểm vừa lấy mẫu.
        for (dx, dy) in [(0, 0), (cx, cy), (m.width - 1, 3)] {
            let (p, uv) = (m.sample(dx, dy, &coord), m.source_uv(dx, dy));
            assert!((uv[0] * 101.0 - 0.5 - p[0]).abs() < 1e-2 && (uv[1] * 101.0 - 0.5 - p[1]).abs() < 1e-2);
        }
    }
}
