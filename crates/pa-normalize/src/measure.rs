//! Đo một ảnh: thống kê sáng và màu của cả khung, màu và độ sáng da trên từng khuôn mặt.
//!
//! Đầu vào là **ảnh đo**: ảnh làm việc Rec.2020 tuyến tính (đã nhân WB lúc chụp) thu nhỏ còn cạnh dài
//! khoảng 512 px. Đo trên dữ liệu RAW tuyến tính chứ không trên JPEG của máy, vì JPEG đã qua đường
//! cong và WB của hãng. Kết quả nhỏ (vài chục số) nên lưu lại được; đổi mục tiêu hay chia lại cảnh
//! không cần mở lại file RAW.

use crate::light::CameraWhite;
use crate::stats::{median, quantile, weighted_median};
use crate::target::luminance;
use pa_ai::Face;
use serde::{Deserialize, Serialize};

/// Điểm có kênh lớn nhất vượt mức này (1,0 = cảm biến bão hoà) coi là cháy, màu không còn tin được.
const CLIP_LEVEL: f32 = 0.98;

/// Các phân vị luminance được lưu trong [`ColorStats::percentiles`] (0..1).
pub const PERCENTILES: [f32; 7] = [0.01, 0.05, 0.25, 0.5, 0.75, 0.95, 0.99];

/// Độ lệch chuẩn của trọng số tâm khung, theo tỉ lệ cạnh ảnh.
const CENTER_SIGMA: f32 = 0.25;

/// Bề rộng cửa sổ tìm màu xám (độ lệch chuẩn, đơn vị ln của tỉ lệ kênh).
const GRAY_SIGMA: f32 = 0.15;
/// Số vòng lặp tìm màu xám; vị trí ổn định sau 4–6 vòng.
const GRAY_ROUNDS: usize = 8;

/// Ảnh đo: `width × height` điểm Rec.2020 tuyến tính theo hàng.
#[derive(Debug, Clone, Copy)]
pub struct ImageView<'a> {
    /// Số cột.
    pub width: usize,
    /// Số hàng.
    pub height: usize,
    /// Điểm ảnh R, G, B theo hàng.
    pub rgb: &'a [[f32; 3]],
}

/// Thống kê sáng và màu của một ảnh, cùng thông tin WB để quy về nguồn sáng tuyệt đối.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorStats {
    /// WB và ma trận màu của máy cho ảnh này.
    pub white: CameraWhite,
    /// Luminance tuyến tính trung vị, ưu tiên giữa khung (0,18 = xám giữa).
    pub center: f32,
    /// Phân vị luminance toàn ảnh tại [`PERCENTILES`].
    pub percentiles: [f32; 7],
    /// Tỉ lệ điểm ảnh bị cháy (0..1).
    pub clipped: f32,
    /// `[ln(R/G), ln(B/G)]` của màu được coi là xám trong ảnh làm việc.
    pub gray: [f32; 2],
    /// Phần ảnh ủng hộ màu xám đó (0..1). Thấp nghĩa là khung hình rực màu, không có gì trung tính.
    pub gray_share: f32,
}

/// Màu và độ sáng da của một khuôn mặt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkinSample {
    /// `[ln(R/G), ln(B/G)]` trung vị của vùng da trong ảnh làm việc.
    pub chroma: [f32; 2],
    /// Luminance tuyến tính trung vị của vùng da.
    pub luminance: f32,
    /// Bề rộng khung mặt so với cạnh dài của ảnh (0..1).
    pub size: f32,
    /// Độ tin cậy của bộ phát hiện mặt (0..1).
    pub score: f32,
}

/// `[ln(R/G), ln(B/G)]` của một màu có mọi kênh dương.
fn chroma(rgb: [f32; 3]) -> [f32; 2] {
    [(rgb[0] / rgb[1]).ln(), (rgb[2] / rgb[1]).ln()]
}

/// Đo thống kê sáng và màu của cả khung hình. Khoảng 30 ms cho ảnh 512 px, đơn luồng: gọi từ job
/// nền. Ảnh rỗng cho thống kê bằng 0.
pub fn measure_color(img: ImageView<'_>, white: CameraWhite) -> ColorStats {
    let luma: Vec<f32> = img.rgb.iter().map(|&p| luminance(p)).collect();
    let mut sorted = luma.clone();
    let percentiles = PERCENTILES.map(|q| quantile(&mut sorted, q).unwrap_or(0.0));

    let axis = |i: usize, n: usize| {
        let d = (i as f32 + 0.5) / n as f32 - 0.5;
        (-d * d / (2.0 * CENTER_SIGMA * CENTER_SIGMA)).exp()
    };
    let columns: Vec<f32> = (0..img.width).map(|x| axis(x, img.width)).collect();
    let rows: Vec<f32> = (0..img.height).map(|y| axis(y, img.height)).collect();
    let center = weighted_median(
        luma.iter()
            .enumerate()
            .map(|(i, &y)| (y, columns[i % img.width] * rows[i / img.width])),
    );

    let clipped = |p: &[f32; 3]| p.iter().any(|&v| v > CLIP_LEVEL);
    let clip_count = img.rgb.iter().filter(|p| clipped(p)).count();
    // Bỏ điểm cháy và 5% tối nhất (nhiễu đọc chiếm phần lớn tín hiệu).
    let floor = percentiles[1].max(1e-4);
    let usable: Vec<([f32; 2], f32)> = img
        .rgb
        .iter()
        .zip(&luma)
        .filter(|&(p, &y)| y > floor && !clipped(p) && p.iter().all(|&v| v > 1e-5))
        .map(|(&p, &y)| (chroma(p), y.sqrt()))
        .collect();
    let (gray, gray_share) = robust_gray(&usable);

    ColorStats {
        white,
        center: center.unwrap_or(0.0),
        percentiles,
        clipped: clip_count as f32 / img.rgb.len().max(1) as f32,
        gray,
        gray_share,
    }
}

/// Màu xám bền vững: đỉnh của phân bố sắc độ quanh trung vị (mean-shift, cửa sổ [`GRAY_SIGMA`]).
/// `points` là `(sắc độ, trọng số)`. Trả sắc độ và phần trọng số nằm trong cửa sổ.
///
/// Khác xám thế giới thường ở chỗ một mảng màu lớn (váy vàng chanh, bó hoa) không kéo lệch kết quả,
/// và khác "vùng sáng nhất là trắng" ở chỗ vùng sáng nhất hay chính là các mảng màu đó.
fn robust_gray(points: &[([f32; 2], f32)]) -> ([f32; 2], f32) {
    let axis = |k: usize| median(points.iter().map(|(c, _)| c[k]).collect());
    let (Some(u), Some(v)) = (axis(0), axis(1)) else {
        return ([0.0; 2], 0.0);
    };
    let total: f64 = points.iter().map(|&(_, w)| f64::from(w)).sum();
    let mut at = [u, v];
    let mut inside = 0.0f64;
    for _ in 0..GRAY_ROUNDS {
        let mut sum = [0.0f64; 3];
        for &(c, w) in points {
            let d2 = (c[0] - at[0]).powi(2) + (c[1] - at[1]).powi(2);
            let w = f64::from(w * (-d2 / (2.0 * GRAY_SIGMA * GRAY_SIGMA)).exp());
            sum[0] += f64::from(c[0]) * w;
            sum[1] += f64::from(c[1]) * w;
            sum[2] += w;
        }
        if sum[2] <= 0.0 {
            break;
        }
        at = [(sum[0] / sum[2]) as f32, (sum[1] / sum[2]) as f32];
        inside = sum[2];
    }
    (at, if total > 0.0 { (inside / total) as f32 } else { 0.0 })
}

/// Đo da của từng khuôn mặt trong ảnh; mặt quá nhỏ hoặc không có điểm da hợp lệ bị bỏ qua. Chi phí
/// không đáng kể so với [`measure_color`].
pub fn measure_skin(img: ImageView<'_>, faces: &[Face]) -> Vec<SkinSample> {
    faces.iter().filter_map(|f| skin_of(img, f)).collect()
}

/// Màu da từ ba đĩa nhỏ: hai má (giữa mắt và khoé miệng, lệch ra ngoài) và giữa trán. Vị trí suy từ
/// 5 điểm mốc nên theo được mặt nghiêng, và tránh mắt, môi, tóc, nền.
fn skin_of(img: ImageView<'_>, face: &Face) -> Option<SkinSample> {
    let (w, h) = (img.width as f32, img.height as f32);
    let point = |i: usize| [face.landmarks[i * 2] * w, face.landmarks[i * 2 + 1] * h];
    let [right_eye, left_eye, _nose, right_mouth, left_mouth] = std::array::from_fn(point);
    let mix = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    // a + k·(b − c)
    let shift = |a: [f32; 2], k: f32, b: [f32; 2], c: [f32; 2]| [a[0] + k * (b[0] - c[0]), a[1] + k * (b[1] - c[1])];
    let (eyes, mouth) = (mix(right_eye, left_eye), mix(right_mouth, left_mouth));
    let patches = [
        shift(mix(right_eye, right_mouth), 0.06, right_eye, left_eye),
        shift(mix(left_eye, left_mouth), 0.06, left_eye, right_eye),
        shift(eyes, 0.45, eyes, mouth),
    ];
    let width_px = face.bbox[2] * w;
    let radius = (0.11 * width_px).max(1.2);

    let mut pixels: Vec<([f32; 3], f32)> = Vec::new();
    for [cx, cy] in patches {
        if !(cx.is_finite() && cy.is_finite()) {
            return None;
        }
        let range = |c: f32, n: usize| {
            let from = (c - radius).floor().max(0.0) as usize;
            let to = ((c + radius).ceil() + 1.0).clamp(0.0, n as f32) as usize;
            from..to
        };
        for y in range(cy, img.height) {
            for x in range(cx, img.width) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let p = img.rgb[y * img.width + x];
                if dx * dx + dy * dy <= radius * radius && p.iter().all(|&v| v > 0.0) {
                    pixels.push((p, luminance(p)));
                }
            }
        }
    }
    if pixels.len() < 4 {
        return None;
    }
    // Bỏ phần tối (bóng, tóc, lông mày) và phần sáng nhất (bóng dầu).
    let mut lumas: Vec<f32> = pixels.iter().map(|&(_, y)| y).collect();
    let (low, high) = (quantile(&mut lumas, 0.25)?, quantile(&mut lumas, 0.85)?);
    pixels.retain(|&(_, y)| y >= low && y <= high);
    let ratios = |k: usize| median(pixels.iter().map(|&(p, _)| chroma(p)[k]).collect());
    Some(SkinSample {
        chroma: [ratios(0)?, ratios(1)?],
        luminance: median(pixels.iter().map(|&(_, y)| y).collect())?,
        size: width_px / w.max(h),
        score: face.score,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 120;
    const H: usize = 80;

    /// Ảnh `W × H` từ hàm `(x, y) → RGB`.
    fn image(f: impl Fn(usize, usize) -> [f32; 3]) -> Vec<[f32; 3]> {
        (0..W * H).map(|i| f(i % W, i / W)).collect()
    }

    fn view(rgb: &[[f32; 3]]) -> ImageView<'_> {
        ImageView {
            width: W,
            height: H,
            rgb,
        }
    }

    fn close(a: f32, b: f32, tolerance: f32) {
        assert!((a - b).abs() <= tolerance, "{a} ≠ {b}");
    }

    /// Tường xám ám vàng chiếm 60% khung, váy vàng chanh 40%: màu xám tìm được là tường.
    #[test]
    fn a_large_coloured_area_does_not_pull_the_gray() {
        let wall = [0.30f32, 0.27, 0.20];
        let img = image(|x, y| {
            let k = 0.7 + 0.6 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
            if x < W * 6 / 10 {
                wall.map(|v| v * k)
            } else {
                [0.5 * k, 0.6 * k, 0.08 * k]
            }
        });
        let s = measure_color(view(&img), CameraWhite::SRGB);
        close(s.gray[0], (wall[0] / wall[1]).ln(), 0.02);
        close(s.gray[1], (wall[2] / wall[1]).ln(), 0.02);
        assert!(s.gray_share > 0.4 && s.gray_share < 0.75, "{}", s.gray_share);
    }

    /// Trọng số tâm: chủ thể sáng giữa khung quyết định `center`, viền tối chỉ hiện ở phân vị.
    #[test]
    fn center_follows_the_subject() {
        let img = image(|x, y| {
            let inside = x.abs_diff(W / 2) < W / 4 && y.abs_diff(H / 2) < H * 2 / 5;
            [if inside { 0.4 } else { 0.02 }; 3]
        });
        let s = measure_color(view(&img), CameraWhite::SRGB);
        close(s.center, 0.4, 1e-3);
        close(s.percentiles[3], 0.02, 1e-3);
        close(s.percentiles[6], 0.4, 1e-3);
        assert_eq!(s.clipped, 0.0);
    }

    /// Điểm cháy được đếm nhưng không tham gia ước lượng màu xám.
    #[test]
    fn clipped_pixels_are_counted_not_trusted() {
        let img = image(|x, _| if x < W / 4 { [1.0, 0.6, 1.0] } else { [0.2, 0.2, 0.2] });
        let s = measure_color(view(&img), CameraWhite::SRGB);
        close(s.clipped, 0.25, 1e-3);
        close(s.gray[0], 0.0, 1e-3);
        close(s.gray[1], 0.0, 1e-3);
    }

    fn face() -> Face {
        Face {
            score: 0.9,
            bbox: [0.3, 0.2, 0.4, 0.6],
            // Mắt phải, mắt trái, mũi, khoé miệng phải, khoé miệng trái.
            landmarks: [0.42, 0.42, 0.58, 0.42, 0.5, 0.52, 0.44, 0.65, 0.56, 0.65],
            sharpness: None,
            eyes: None,
        }
    }

    /// Da đo từ má và trán, bỏ qua mắt, tóc và nền khác màu.
    #[test]
    fn skin_comes_from_cheeks_and_forehead() {
        let skin = [0.42f32, 0.30, 0.22];
        let img = image(|x, y| {
            let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
            let eye = (v - 0.42).abs() < 0.03 && (u - 0.5).abs() < 0.12;
            let mouth = (v - 0.65).abs() < 0.03 && (u - 0.5).abs() < 0.07;
            if !(0.3..0.7).contains(&u) || !(0.2..0.8).contains(&v) {
                [0.05, 0.2, 0.6]
            } else if eye {
                [0.02; 3]
            } else if mouth {
                [0.4, 0.1, 0.1]
            } else {
                skin
            }
        });
        let s = measure_skin(view(&img), &[face()]);
        assert_eq!(s.len(), 1);
        close(s[0].chroma[0], (skin[0] / skin[1]).ln(), 0.01);
        close(s[0].chroma[1], (skin[2] / skin[1]).ln(), 0.01);
        close(s[0].luminance, luminance(skin), 0.005);
        close(s[0].size, 0.4, 1e-6);
    }

    /// Mặt nằm ngoài khung, toạ độ hỏng hoặc ảnh rỗng: không có mẫu, không panic.
    #[test]
    fn unusable_faces_are_skipped() {
        let img = image(|_, _| [0.3; 3]);
        let mut outside = face();
        outside.landmarks = [3.0; 10];
        let mut broken = face();
        broken.landmarks[0] = f32::NAN;
        assert!(measure_skin(view(&img), &[outside, broken]).is_empty());

        let empty = ImageView {
            width: 0,
            height: 0,
            rgb: &[],
        };
        let s = measure_color(empty, CameraWhite::SRGB);
        assert_eq!((s.center, s.gray_share, s.clipped), (0.0, 0.0, 0.0));
        assert!(measure_skin(empty, &[face()]).is_empty());
    }
}
