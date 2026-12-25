//! Từ xác suất da tới mask: nơi nào được làm mịn, và mức độ.
//!
//! Model gộp cả mắt và môi vào "da mặt". Làm mịn chúng thì ảnh mất hồn ngay, nên phải chừa ra bằng các elip dựng
//! từ 5 điểm mốc của YuNet, xoay theo đường nối hai mắt.

use pa_ai::Face;
use rayon::prelude::*;

/// Xác suất da từ mức này bắt đầu tính, tới [`SURE`] thì tính trọn. Cao hơn 0,5 để không lem sang tóc và áo.
const MAYBE: f32 = 0.5;
/// Chắc chắn là da.
const SURE: f32 = 0.9;
/// Hai mắt gần nhau hơn tỉ lệ này của bề rộng mặt thì là mặt nghiêng: dùng mức này để elip không co lại.
const MIN_EYE_DISTANCE: f32 = 0.35;

/// Mẫu elip chừa ra, kích thước theo khoảng cách hai mắt.
struct Keep {
    /// Dịch tâm lên trên.
    lift: f32,
    /// Bán trục ngang và dọc.
    radii: [f32; 2],
    /// Từ khoảng cách này (1 = đường elip) thì bắt đầu làm mịn, tới mức thứ hai thì làm trọn.
    edge: [f32; 2],
}

/// Mắt kèm lông mày.
const EYE: Keep = Keep {
    lift: 0.1,
    radii: [0.38, 0.30],
    edge: [0.85, 1.25],
};
/// Môi; bán trục ngang tính theo bề rộng miệng.
const MOUTH: Keep = Keep {
    lift: 0.0,
    radii: [0.62, 0.26],
    edge: [0.85, 1.2],
};
/// Miệng hẹp hơn tỉ lệ này của khoảng cách hai mắt thì dùng mức này.
const MIN_MOUTH: f32 = 0.5;

/// Hàm bậc mượt từ 0 (ở `from`) tới 1 (ở `to`).
fn smoothstep([from, to]: [f32; 2], x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mask làm mịn `width × height`, 0..1.
///
/// - `faces`: **mọi** mặt trong ảnh, kể cả mặt nhỏ, để mắt và môi của ai cũng được giữ.
/// - `probability(u, v)`: xác suất da tại toạ độ chuẩn hoá.
pub(crate) fn skin_mask(
    width: usize,
    height: usize,
    faces: &[Face],
    probability: impl Fn(f32, f32) -> f32 + Sync,
) -> Vec<f32> {
    let mut mask = vec![0.0f32; width * height];
    mask.par_chunks_exact_mut(width).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) / height as f32;
        for (x, m) in row.iter_mut().enumerate() {
            *m = smoothstep([MAYBE, SURE], probability((x as f32 + 0.5) / width as f32, v));
        }
    });
    for face in faces {
        keep_features(&mut mask, width, height, face);
    }
    mask
}

/// Chừa mắt, lông mày và môi của một mặt.
fn keep_features(mask: &mut [f32], width: usize, height: usize, face: &Face) {
    let l = &face.landmarks;
    let point = |i: usize| [l[i * 2] * width as f32, l[i * 2 + 1] * height as f32];
    let middle = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let between = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let (right, left) = (point(0), point(1));
    let distance = between(right, left);
    if distance < 1.0 {
        return;
    }
    // Trục ngang của mặt; trục dọc vuông góc với nó, hướng xuống cằm.
    let across = [(left[0] - right[0]) / distance, (left[1] - right[1]) / distance];
    let d = distance.max(MIN_EYE_DISTANCE * face.bbox[2] * width as f32);
    let mut keep = |centre: [f32; 2], radii: [f32; 2], shape: &Keep| {
        let lift = shape.lift * d;
        let centre = [centre[0] + across[1] * lift, centre[1] - across[0] * lift];
        let reach = radii[0].max(radii[1]) * shape.edge[1];
        let span = |c: f32, n: usize| (c - reach).max(0.0) as usize..((c + reach).ceil().max(0.0) as usize).min(n);
        for y in span(centre[1], height) {
            for x in span(centre[0], width) {
                let (dx, dy) = (x as f32 + 0.5 - centre[0], y as f32 + 0.5 - centre[1]);
                let along = (dx * across[0] + dy * across[1]) / radii[0];
                let down = (dy * across[0] - dx * across[1]) / radii[1];
                mask[y * width + x] *= smoothstep(shape.edge, along.hypot(down));
            }
        }
    };
    for eye in [right, left] {
        keep(eye, EYE.radii.map(|r| r * d), &EYE);
    }
    let (mouth_right, mouth_left) = (point(3), point(4));
    let mouth = between(mouth_right, mouth_left).max(MIN_MOUTH * d);
    let radii = [MOUTH.radii[0] * mouth, MOUTH.radii[1] * d];
    keep(middle(mouth_right, mouth_left), radii, &MOUTH);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(landmarks: [f32; 10]) -> Face {
        Face {
            score: 0.9,
            bbox: [0.3, 0.3, 0.4, 0.4],
            landmarks,
            sharpness: None,
            eyes: None,
        }
    }

    #[test]
    fn eyes_and_mouth_are_left_alone() {
        let f = face([0.4, 0.45, 0.6, 0.45, 0.5, 0.55, 0.43, 0.62, 0.57, 0.62]);
        let m = skin_mask(200, 200, &[f], |_, _| 1.0);
        let at = |u: f32, v: f32| m[(v * 200.0) as usize * 200 + (u * 200.0) as usize];
        for (u, v) in [(0.4, 0.45), (0.6, 0.45), (0.5, 0.62), (0.4, 0.4)] {
            assert_eq!(at(u, v), 0.0, "({u}, {v})");
        }
        for (u, v) in [(0.5, 0.35), (0.38, 0.56), (0.5, 0.7), (0.1, 0.1)] {
            assert_eq!(at(u, v), 1.0, "({u}, {v})");
        }
    }

    /// Đầu nghiêng 90°: elip xoay theo, lông mày vẫn ở phía "trên" của mặt.
    #[test]
    fn features_follow_the_tilt() {
        let f = face([0.5, 0.4, 0.5, 0.6, 0.4, 0.5, 0.35, 0.43, 0.35, 0.57]);
        let m = skin_mask(200, 200, &[f], |_, _| 1.0);
        let at = |u: f32, v: f32| m[(v * 200.0) as usize * 200 + (u * 200.0) as usize];
        assert_eq!(at(0.55, 0.4), 0.0, "lông mày ở bên phải khung hình");
        assert_eq!(at(0.35, 0.5), 0.0, "miệng");
        assert_eq!(at(0.42, 0.5), 1.0, "mũi");
    }

    #[test]
    fn unsure_areas_are_out() {
        let m = skin_mask(4, 1, &[], |u, _| u);
        assert_eq!((m[0], m[1], m[3]), (0.0, 0.0, smoothstep([0.5, 0.9], 0.875)));
    }
}
