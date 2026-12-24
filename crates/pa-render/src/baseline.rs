//! Nền phơi sáng của một ảnh RAW (05-pipeline-spec §2, bước 3): số EV cộng vào ảnh để recipe mặc định ra
//! sáng bằng JPEG mà chính máy ảnh dựng từ cùng file.
//!
//! Mỗi dòng máy chừa vùng sáng một kiểu (0,5–1,9 EV trên 16 dòng máy đã đo), và cùng một máy còn đổi theo
//! ISO mở rộng hay chế độ chừa sáng (Highlight Tone Priority, DR200…). Vì vậy app đo trên **từng ảnh** từ
//! JPEG nhúng trong RAW thay vì tra bảng theo dòng máy: máy mới ra vẫn đúng mà không cần cập nhật app.
//!
//! Cách đo: thu nhỏ ảnh làm việc và JPEG về cùng một lưới ~96 px, dựng ảnh làm việc bằng đường cong của
//! engine 2, rồi tìm EV cho độ chênh luma nhỏ nhất. Độ chênh mỗi điểm bị chặn trên, nên vài chi tiết lệch vị
//! trí (JPEG đã sửa méo ống kính) không kéo kết quả đi.
//!
//! Kết quả chỉ phụ thuộc file ảnh và các hằng số ở đây, nên chúng là một phần của engine 2: đổi hằng số là
//! đổi ảnh ra của recipe cũ, phải tăng `engine_version`.

use crate::working::{LinearImage, average_cells};
use image::RgbImage;
use pa_color::{Mat3, REC2020_TO_SRGB, ToneMap, linear_to_srgb, mul_vec, srgb_to_linear};

/// Cạnh dài của lưới so sánh (ô). Lưới 64 hoặc 48 cho kết quả lệch thêm 0,01 EV.
const GRID_EDGE: usize = 96;
/// Khoảng EV được dò. Rộng hơn hẳn các giá trị đã gặp (0,2–1,9).
const RANGE: (f32, f32) = (-1.5, 4.5);
/// Bước dò thô (EV).
const COARSE_STEP: f32 = 0.25;
/// Dò thô chỉ lấy một phần bấy nhiêu số ô; dò tinh lấy đủ.
const COARSE_SKIP: usize = 4;
/// Số lần chia khoảng khi dò tinh: từ ±0,25 EV xuống dưới 0,005 EV.
const FINE_STEPS: usize = 10;
/// Chặn trên của độ chênh luma mỗi ô (mức 0–255).
const MAX_DIFF: f32 = 40.0;
/// Độ chênh trung bình lớn hơn mức này nghĩa là JPEG không phải của ảnh này hoặc bị xử lý quá khác. Ghép
/// đúng cặp ra 3–19 (24 file mẫu), ghép nhầm ảnh ra 30 (trung vị).
const MAX_ERROR: f32 = 24.0;
/// Tỉ lệ khung khác nhau quá mức này thì coi là máy đã cắt JPEG (chế độ 16:9, 1:1).
const ASPECT_TOLERANCE: f32 = 0.02;
/// Mức luma (0–255) của JPEG còn cho biết độ sáng; ngoài khoảng này là đen hoặc cháy.
const USEFUL_CODES: std::ops::RangeInclusive<f32> = 16.0..=240.0;
/// Phần ô ít nhất phải nằm trong [`USEFUL_CODES`].
const MIN_USEFUL: f32 = 0.05;
/// Hệ số luma Rec.709.
const LUMA_709: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Kết quả đo nền phơi sáng của một ảnh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaselineFit {
    /// Nền phơi sáng (EV), làm tròn tới 0,01.
    pub ev: f32,
    /// Độ chênh luma trung bình còn lại so với JPEG của máy (mức 0–255).
    pub error: f32,
}

/// Đo nền phơi sáng.
///
/// - `working`: ảnh làm việc của RAW ([`crate::WorkingImage::downscale`]), cạnh dài nên từ 96 px.
/// - `camera`: JPEG máy ảnh dựng từ cùng file, đã xoay đúng chiều hiển thị, cỡ bất kỳ.
///
/// Trả `None` khi không đo được: ảnh gần như đen hoặc cháy hết, JPEG không khớp ảnh. Khi đó dùng
/// [`pa_color::NOMINAL_BASELINE_EV`]. Một luồng, vài chục ms mỗi ảnh; chạy nhiều ảnh thì song song theo ảnh.
pub fn measure_baseline(working: &LinearImage, camera: &RgbImage) -> Option<BaselineFit> {
    let cells = Cells::new(working, camera)?;

    let steps = ((RANGE.1 - RANGE.0) / COARSE_STEP).round() as usize;
    let (coarse, _) = (0..=steps)
        .map(|i| RANGE.0 + i as f32 * COARSE_STEP)
        .map(|ev| (ev, cells.error(ev, COARSE_SKIP)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if coarse <= RANGE.0 || coarse >= RANGE.1 {
        return None;
    }

    let ev = golden_section(coarse - COARSE_STEP, coarse + COARSE_STEP, FINE_STEPS, |ev| {
        cells.error(ev, 1)
    });
    let ev = (ev * 100.0).round() / 100.0;
    let error = cells.error(ev, 1);
    (error <= MAX_ERROR).then_some(BaselineFit { ev, error })
}

/// Hai ảnh trên cùng một lưới: màu Rec.2020 tuyến tính của ảnh làm việc và mức luma sRGB (0–255) của JPEG.
struct Cells(Vec<([f32; 3], f32)>);

impl Cells {
    /// `None` khi ảnh rỗng hoặc gần như không có vùng nào cho biết độ sáng.
    fn new(working: &LinearImage, camera: &RgbImage) -> Option<Self> {
        let (jw, jh) = (camera.width() as usize, camera.height() as usize);
        if working.rgb.is_empty() || jw == 0 || jh == 0 {
            return None;
        }
        // JPEG là phần giữa của khung RAW nếu máy chụp ở tỉ lệ khác.
        let aspect = jw as f32 / jh as f32;
        let (fw, fh) = (working.width as f32, working.height as f32);
        let (cw, ch) = if (fw / fh / aspect - 1.0).abs() <= ASPECT_TOLERANCE {
            (fw, fh)
        } else if fw / fh > aspect {
            (fh * aspect, fh)
        } else {
            (fw, fw / aspect)
        };
        let (cw, ch) = ((cw.round() as usize).max(1), (ch.round() as usize).max(1));
        let (x0, y0) = ((working.width - cw) / 2, (working.height - ch) / 2);

        let scale = (GRID_EDGE as f32 / cw.max(ch) as f32).min(1.0);
        let side = |v: usize| ((v as f32 * scale).round() as usize).max(1);
        let grid = (side(cw), side(ch));
        let scene = average_cells((cw, ch), grid, |x, y| working.rgb[(y0 + y) * working.width + x0 + x]);
        let to_linear: [f32; 256] = std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0));
        let shown = average_cells((jw, jh), grid, |x, y| {
            camera
                .get_pixel(x as u32, y as u32)
                .0
                .map(|v| to_linear[usize::from(v)])
        });

        let codes: Vec<f32> = shown.into_iter().map(luma_code).collect();
        let useful = codes.iter().filter(|c| USEFUL_CODES.contains(c)).count();
        (useful as f32 >= MIN_USEFUL * codes.len() as f32).then(|| Self(scene.into_iter().zip(codes).collect()))
    }

    /// Độ chênh luma trung bình (mức 0–255) khi dựng ảnh với nền `ev`, lấy một trong mỗi `skip` ô.
    fn error(&self, ev: f32, skip: usize) -> f32 {
        let (gain, map) = (ev.exp2(), ToneMap::film(ev, 0.0));
        let (sum, n) = self.0.iter().step_by(skip).fold((0.0, 0.0), |(sum, n), (rgb, code)| {
            let shown = display(&REC2020_TO_SRGB, rgb.map(|v| map.eval(v * gain)));
            (sum + (luma_code(shown) - code).abs().min(MAX_DIFF), n + 1.0)
        });
        sum / n
    }
}

/// Màu hiển thị Rec.709 tuyến tính, cắt về `[0, 1]` như pipeline.
fn display(m: &Mat3, rgb: [f32; 3]) -> [f32; 3] {
    mul_vec(m, rgb).map(|v| v.clamp(0.0, 1.0))
}

/// Mức luma sRGB (0–255) của một màu Rec.709 tuyến tính.
fn luma_code(rgb: [f32; 3]) -> f32 {
    let luma: f32 = LUMA_709.iter().zip(rgb).map(|(k, v)| k * v).sum();
    linear_to_srgb(luma) * 255.0
}

/// Điểm cực tiểu của hàm một đáy `f` trong `[lo, hi]` sau `steps` lần thu hẹp theo tỉ lệ vàng.
fn golden_section(mut lo: f32, mut hi: f32, steps: usize, f: impl Fn(f32) -> f32) -> f32 {
    const RATIO: f32 = 0.618_034;
    let (mut a, mut b) = (hi - RATIO * (hi - lo), lo + RATIO * (hi - lo));
    let (mut fa, mut fb) = (f(a), f(b));
    for _ in 0..steps {
        if fa < fb {
            (hi, b, fb) = (b, a, fa);
            a = hi - RATIO * (hi - lo);
            fa = f(a);
        } else {
            (lo, a, fa) = (a, b, fb);
            b = lo + RATIO * (hi - lo);
            fb = f(b);
        }
    }
    0.5 * (lo + hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_color::{ColorPipeline, EditRecipe};

    /// Cảnh thử 300×200: nền chuyển sáng nhiều stop, có mảng màu.
    fn scene() -> LinearImage {
        let (width, height) = (300usize, 200usize);
        let rgb = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let light = (x as f32 / width as f32 * 7.0 - 7.0).exp2();
                match (y / 25) % 4 {
                    0 => [light * 1.1, light, light * 0.8],
                    1 => [light * 0.6, light, light * 0.7],
                    2 => [light * 0.7, light * 0.9, light * 1.2],
                    _ => [light; 3],
                }
            })
            .collect();
        LinearImage { width, height, rgb }
    }

    /// JPEG mà một máy ảnh có nền `ev` sẽ dựng: đúng pipeline mặc định của app.
    fn camera_jpeg(img: &LinearImage, ev: f32) -> RgbImage {
        let pipeline = ColorPipeline::build(&EditRecipe::default(), ev, None);
        RgbImage::from_fn(img.width as u32, img.height as u32, |x, y| {
            let p = pipeline.process_pixel(img.rgb[y as usize * img.width + x as usize]);
            image::Rgb(p.map(|v| (v * 255.0).round() as u8))
        })
    }

    #[test]
    fn recovers_the_baseline_a_camera_used() {
        let img = scene();
        for ev in [-0.4f32, 0.23, 1.16, 1.9, 3.1] {
            let fit = measure_baseline(&img, &camera_jpeg(&img, ev)).expect("đo được");
            assert!((fit.ev - ev).abs() <= 0.011, "{} ≠ {ev}", fit.ev);
            assert!(fit.error < 1.0, "sai số {}", fit.error);
        }
    }

    /// Kiểu ảnh đen trắng của máy vẫn cho cùng kết quả, vì chỉ so độ sáng.
    #[test]
    fn a_monochrome_picture_style_does_not_matter() {
        let img = scene();
        let mut jpeg = camera_jpeg(&img, 1.3);
        for p in jpeg.pixels_mut() {
            let linear = p.0.map(|v| srgb_to_linear(f32::from(v) / 255.0));
            p.0 = [luma_code(linear).round() as u8; 3];
        }
        let fit = measure_baseline(&img, &jpeg).expect("đo được");
        assert!((fit.ev - 1.3).abs() <= 0.02, "{}", fit.ev);
    }

    /// Máy chụp ở tỉ lệ khác RAW: JPEG là phần giữa khung hình.
    #[test]
    fn a_cropped_jpeg_is_compared_with_the_middle_of_the_frame() {
        let img = scene();
        let full = camera_jpeg(&img, 1.5);
        for (w, h) in [(200, 200), (300, 169)] {
            let (x, y) = ((300 - w) / 2, (200 - h) / 2);
            let jpeg = image::imageops::crop_imm(&full, x, y, w, h).to_image();
            let fit = measure_baseline(&img, &jpeg).expect("đo được");
            assert!((fit.ev - 1.5).abs() <= 0.03, "{w}×{h}: {}", fit.ev);
            assert!(fit.error < 3.0, "{w}×{h}: sai số {}", fit.error);
        }
    }

    #[test]
    fn frames_without_information_are_refused() {
        let img = scene();
        for level in [0u8, 255] {
            let flat = RgbImage::from_pixel(300, 200, image::Rgb([level; 3]));
            assert_eq!(measure_baseline(&img, &flat), None, "JPEG toàn mức {level}");
        }
        assert_eq!(measure_baseline(&img, &RgbImage::new(0, 0)), None);
        let empty = LinearImage {
            width: 0,
            height: 0,
            rgb: Vec::new(),
        };
        assert_eq!(measure_baseline(&empty, &camera_jpeg(&img, 1.2)), None);
    }

    /// JPEG của một ảnh khác (lật ngang nên sáng tối ngược nhau) bị từ chối thay vì cho ra số bừa.
    #[test]
    fn a_jpeg_of_another_picture_is_refused() {
        let img = scene();
        let other = image::imageops::flip_horizontal(&camera_jpeg(&img, 1.2));
        assert_eq!(measure_baseline(&img, &other), None);
    }
}
