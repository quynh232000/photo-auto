//! Cắt viền phẳng quanh ảnh: nền đen hoặc trắng, thanh trạng thái và nút bấm của ảnh chụp màn hình.

use image::RgbImage;
use image::imageops::{FilterType, resize};

/// Cạnh dài khi dò viền (px).
const EDGE: u32 = 400;
/// Số hàng lấy ở mép trên và mép dưới để biết màu nền.
const BORDER_ROWS: u32 = 3;
/// Lệch từng kênh tới mức này (0–255) vẫn là màu nền khi xét mép.
const SAME: i16 = 6;
/// Lệch quá mức này là nội dung.
const DIFFERENT: i16 = 8;
/// Phần mép trên, dưới phải là màu nền thì mới coi là có viền.
const MIN_BORDER: f32 = 0.7;
/// Hàng (cột) có từ chừng này điểm khác nền là thuộc ảnh; chữ và nút bấm chiếm ít hơn.
const MIN_CONTENT: f32 = 0.4;
/// Cho phép ảnh có vài hàng trùng màu nền (px ở cỡ dò).
const MAX_GAP: usize = 3;

/// Vùng chữ nhật trong ảnh (px).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Mép trái.
    pub x: u32,
    /// Mép trên.
    pub y: u32,
    /// Bề rộng.
    pub w: u32,
    /// Bề cao.
    pub h: u32,
}

/// Đoạn `true` dài nhất `[đầu, cuối)`, cho phép đứt quãng tối đa [`MAX_GAP`].
fn longest_run(ok: impl Iterator<Item = bool>) -> Option<(usize, usize)> {
    let (mut best, mut current) = (None::<(usize, usize)>, None::<(usize, usize)>);
    for i in ok.enumerate().filter_map(|(i, v)| v.then_some(i)) {
        current = match current {
            Some((start, end)) if i - end <= MAX_GAP => Some((start, i + 1)),
            _ => Some((i, i + 1)),
        };
        if let Some((s, e)) = current
            && best.is_none_or(|(bs, be)| e - s > be - bs)
        {
            best = Some((s, e));
        }
    }
    best
}

/// Trung vị của từng kênh.
fn median(mut px: Vec<[u8; 3]>) -> [i16; 3] {
    let mid = px.len() / 2;
    [0, 1, 2].map(|c| {
        px.sort_unstable_by_key(|p| p[c]);
        i16::from(px[mid][c])
    })
}

/// Vùng ảnh thật bên trong viền phẳng; `None` khi ảnh không có viền, hoặc phần còn lại quá nhỏ để tin.
pub fn trim_border(img: &RgbImage) -> Option<Rect> {
    let (w0, h0) = img.dimensions();
    if w0 < 32 || h0 < 32 {
        return None;
    }
    let s = f64::from(EDGE) / f64::from(w0.max(h0));
    let small = if s < 1.0 {
        let side = |v: u32| ((f64::from(v) * s).round() as u32).max(8);
        resize(img, side(w0), side(h0), FilterType::Triangle)
    } else {
        img.clone()
    };
    let (w, h) = small.dimensions();
    let border: Vec<[u8; 3]> = (0..BORDER_ROWS)
        .chain(h - BORDER_ROWS..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| small.get_pixel(x, y).0)
        .collect();
    let bg = median(border.clone());
    let gap = |p: &[u8; 3]| (0..3).map(|c| (i16::from(p[c]) - bg[c]).abs()).max().unwrap_or(0);
    let same = border.iter().filter(|p| gap(p) <= SAME).count();
    if (same as f32) < MIN_BORDER * border.len() as f32 {
        return None;
    }
    let content = |x: u32, y: u32| gap(&small.get_pixel(x, y).0) > DIFFERENT;
    let (y0, y1) = longest_run((0..h).map(|y| {
        let n = (0..w).filter(|&x| content(x, y)).count();
        n as f32 > MIN_CONTENT * w as f32
    }))?;
    let (x0, x1) = longest_run((0..w).map(|x| {
        let n = (y0..y1).filter(|&y| content(x, y as u32)).count();
        n as f32 > MIN_CONTENT * (y1 - y0) as f32
    }))?;
    if ((y1 - y0) as f32) < 0.1 * h as f32 || ((x1 - x0) as f32) < 0.2 * w as f32 {
        return None;
    }
    let (kx, ky) = (f64::from(w0) / f64::from(w), f64::from(h0) / f64::from(h));
    let (x, y) = ((x0 as f64 * kx) as u32, (y0 as f64 * ky) as u32);
    let rect = Rect {
        x,
        y,
        w: ((x1 as f64 * kx) as u32).min(w0) - x,
        h: ((y1 as f64 * ky) as u32).min(h0) - y,
    };
    (rect.w < w0 || rect.h < h0).then_some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn noise(x: u32, y: u32) -> Rgb<u8> {
        let v = (x * 31 + y * 17) % 180;
        Rgb([40 + v as u8, 200 - v as u8, 90])
    }

    #[test]
    fn finds_the_photo_inside_a_screenshot() {
        let mut page = RgbImage::from_pixel(1080, 2340, Rgb([0, 0, 0]));
        for y in 800..1520 {
            for x in 0..1080 {
                page.put_pixel(x, y, noise(x, y));
            }
        }
        // Thanh trạng thái và một hàng nút.
        for (x0, y0) in [(60, 40), (110, 2180), (700, 2180)] {
            for y in y0..y0 + 50 {
                for x in x0..x0 + 90 {
                    page.put_pixel(x, y, Rgb([235, 235, 235]));
                }
            }
        }
        let r = trim_border(&page).expect("có viền");
        assert!(r.y.abs_diff(800) <= 6 && r.h.abs_diff(720) <= 12, "{r:?}");
        assert_eq!((r.x, r.w), (0, 1080));
    }

    #[test]
    fn leaves_ordinary_and_flat_photos_alone() {
        let photo = RgbImage::from_fn(900, 600, noise);
        assert_eq!(trim_border(&photo), None);
        assert_eq!(trim_border(&RgbImage::from_pixel(900, 600, Rgb([255, 255, 255]))), None);
        assert_eq!(trim_border(&RgbImage::new(3, 3)), None);
    }
}
