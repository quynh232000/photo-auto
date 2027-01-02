//! Màu riêng cho vùng tối, vùng giữa, vùng sáng (bước 9a, 05-pipeline-spec §2.3), như Color Grading của Lightroom.
//!
//! Chạy sau HSL và Độ rực / Bão hoà nên nhuộm được cả ảnh đen trắng, và trước LUT sáng tạo. Vùng của một điểm ảnh xét
//! theo **mức xám** của nó: giá trị sRGB 0..1 của màu xám có cùng độ sáng OkLab, tức trục ngang của histogram.
//!
//! 1. **Độ sáng:** nhân độ sáng tuyến tính lên hay xuống. Tăng sáng vùng tối thì nâng nhẹ cả điểm đen (ảnh mờ kiểu
//!    phim); tăng sáng vùng sáng thì đẩy dần về trắng chứ không cháy; giảm sáng vùng sáng thì hạ cả điểm trắng. Các
//!    vùng chạy lần lượt, mỗi lần là một hàm tăng, nên kéo hết cỡ cũng không đảo thứ tự sáng tối.
//! 2. **Màu:** kéo điểm ảnh về phía màu đã chọn, lượng kéo tỉ lệ với hiệu giữa màu đó và mức xám của điểm. Vì vậy lục
//!    và vàng làm sáng lên, lam và tím làm trầm xuống; đen vẫn là đen, trắng vẫn là trắng.
//!
//! Công thức là của dự án; hằng số chỉnh cho ra màu gần Lightroom theo ảnh trước và sau mà các bài hướng dẫn đã công
//! bố. Nguồn, sai số, và vì sao cố ý không nhuộm bằng đường cong riêng từng kênh: 05-pipeline-spec §2.3.
//!
//! Chỉ chạy lúc nướng LUT hiển thị 65³, không chạy cho từng điểm ảnh. Cùng công thức với `grade.ts` và `BAKE_LUT_FRAG`
//! của `packages/gl-pipeline`; đổi một bên là phải đổi bên kia.

use crate::delta_e::linear_to_srgb;
use crate::matrix::{Mat3, mul_vec};
use crate::oklch::linear_rec709_to_oklab;
use crate::recipe::ColorGrade;
use crate::zones::smoothstep;

/// Rec.709 tuyến tính → ba màu gốc của ProPhoto, trắng D65. Nhuộm ở không gian rộng này thì lam không ngả tím.
const REC709_TO_WIDE: Mat3 = [
    [0.529_289_6, 0.330_117_67, 0.140_592_77],
    [0.098_359_72, 0.873_476_7, 0.028_163_6],
    [0.016_876_12, 0.117_658_74, 0.865_465_14],
];
/// Nghịch đảo của [`REC709_TO_WIDE`].
const WIDE_TO_REC709: Mat3 = [
    [2.034_302_5, -0.727_509_14, -0.306_793_33],
    [-0.228_800_92, 1.231_714_7, -0.002_913_77],
    [-0.008_562_68, -0.153_263_79, 1.161_826_5],
];

/// Độ mạnh của màu ở vùng tối, giữa, sáng khi Đậm nhạt = 100.
const TINT: [f32; 3] = [2.5, 1.95, 2.5];
/// Tâm khoảng chuyển từ tối sang giữa, theo mức xám. Khoảng chuyển từ giữa sang sáng là ảnh gương qua 0.5.
const ZONE_CENTER: f32 = 0.29;
/// Nửa bề rộng khoảng chuyển khi Pha trộn = 0, và phần rộng thêm khi Pha trộn = 100.
const ZONE_HALF_WIDTH: [f32; 2] = [0.19, 0.1];
/// Cân bằng = 100 thì mức xám lấy số mũ `2^-1.2`: nhiều chỗ được coi là vùng sáng hơn.
const BALANCE_POWER: f32 = 1.2;
/// Vùng tối: phần độ sáng nhân thêm hay bớt khi Độ sáng = ±100.
const SHADOWS_GAIN: f32 = 0.95;
/// Vùng tối: độ sáng tuyến tính mà điểm đen được nâng lên khi Độ sáng = 100.
const BLACK_LIFT: f32 = 0.006;
/// Vùng giữa: như [`SHADOWS_GAIN`], còn nhân với `1 − mức xám`.
const MIDTONES_GAIN: f32 = 0.75;
/// Vùng sáng: phần quãng đường tới trắng khi Độ sáng = 100.
const HIGHLIGHTS_TO_WHITE: f32 = 0.9;
/// Vùng sáng: phần độ sáng bớt đi khi Độ sáng = −100.
const HIGHLIGHTS_DIM: f32 = 0.25;

/// Phép chỉnh màu theo vùng, đã đổi sẵn từ các thanh trượt.
#[derive(Debug, Clone, PartialEq)]
pub struct Grade {
    /// Số mũ của mức xám trước khi chia vùng, theo Cân bằng.
    exponent: f32,
    /// Khoảng mức xám mà vùng tối tắt dần.
    shadows: [f32; 2],
    /// Khoảng mức xám mà vùng sáng hiện dần.
    highlights: [f32; 2],
    /// Độ sáng -1..=1 của vùng tối, giữa, sáng: của từng vùng, rồi của cả ảnh.
    light: [[f32; 3]; 2],
    /// Màu kéo về của vùng tối, giữa, sáng, đã nhân độ mạnh và gồm cả màu của cả ảnh; số cuối là độ mạnh.
    tints: [[f32; 4]; 3],
}

impl Grade {
    /// Chuẩn bị phép chỉnh; `None` khi không vùng nào làm đổi ảnh.
    pub fn new(grade: &ColorGrade) -> Option<Self> {
        if !grade.is_active() {
            return None;
        }
        let [shadows, midtones, highlights, global] = grade.zones();
        let zones = [shadows, midtones, highlights];
        let light = |l: f32| (l / 100.0).clamp(-1.0, 1.0);
        let tints = std::array::from_fn(|i| {
            [zones[i], global].iter().fold([0.0; 4], |sum: [f32; 4], zone| {
                let strength = TINT[i] * (zone.s / 100.0).clamp(0.0, 1.0);
                let [r, g, b] = pure_hue(zone.h).map(|v| v * strength);
                [sum[0] + r, sum[1] + g, sum[2] + b, sum[3] + strength]
            })
        });
        let half = ZONE_HALF_WIDTH[0] + ZONE_HALF_WIDTH[1] * (grade.blending / 100.0).clamp(0.0, 1.0);
        let around = |center: f32| [center - half, center + half];
        Some(Self {
            exponent: (-BALANCE_POWER * (grade.balance / 100.0).clamp(-1.0, 1.0)).exp2(),
            shadows: around(ZONE_CENTER),
            highlights: around(1.0 - ZONE_CENTER),
            light: [zones.map(|zone| light(zone.l)), [light(global.l); 3]],
            tints,
        })
    }

    /// Trọng số của vùng tối, giữa, sáng tại một mức xám 0..=1; tổng luôn bằng 1.
    fn weights(&self, tone: f32) -> [f32; 3] {
        let tone = tone.powf(self.exponent);
        let shadows = 1.0 - smoothstep(self.shadows, tone);
        let highlights = smoothstep(self.highlights, tone);
        [shadows, 1.0 - shadows - highlights, highlights]
    }

    /// Độ sáng theo vùng của điểm có độ sáng tuyến tính `gray`: `(phần nhân, phần cộng xám)`.
    fn lighten(&self, gray: f32) -> (f32, f32) {
        let (mut gain, mut lift) = (1.0, 0.0);
        for light in &self.light {
            for (i, l) in light.iter().enumerate() {
                let tone = linear_to_srgb(gray * gain + lift);
                let amount = l * self.weights(tone)[i];
                let up = amount.max(0.0);
                let (g, o) = match i {
                    0 => (1.0 + SHADOWS_GAIN * amount, BLACK_LIFT * up),
                    1 => (1.0 + MIDTONES_GAIN * (1.0 - tone) * amount, 0.0),
                    _ if amount > 0.0 => (1.0 - HIGHLIGHTS_TO_WHITE * amount, HIGHLIGHTS_TO_WHITE * amount),
                    _ => (1.0 + HIGHLIGHTS_DIM * amount, 0.0),
                };
                (gain, lift) = (gain * g, lift * g + o);
            }
        }
        (gain, lift)
    }

    /// Áp lên một màu Rec.709 tuyến tính, 0..=1.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let lightness = linear_rec709_to_oklab(rgb)[0].clamp(0.0, 1.0);
        let gray = lightness * lightness * lightness;
        let (gain, lift) = self.lighten(gray);
        let tone = linear_to_srgb(gray * gain + lift);

        let mut pull = [1.0; 3];
        for (tint, weight) in self.tints.iter().zip(self.weights(linear_to_srgb(gray))) {
            for (c, color) in pull.iter_mut().zip(tint) {
                *c += weight * (1.0 - tone) * (color - tint[3] * tone);
            }
        }
        let wide = mul_vec(&REC709_TO_WIDE, rgb.map(|v| v * gain + lift));
        let wide = std::array::from_fn(|i| wide[i] * pull[i].max(0.0));
        mul_vec(&WIDE_TO_REC709, wide).map(|v| v.clamp(0.0, 1.0))
    }
}

/// Màu thuần ở góc `hue` (độ) của vòng màu: từng kênh 0..=1, đỏ ở 0, lục ở 120, lam ở 240.
fn pure_hue(hue: f32) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|offset| {
        let k = (offset + hue / 60.0).rem_euclid(6.0);
        1.0 - k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delta_e::srgb_to_linear;
    use crate::recipe::GradeZone;

    /// Màu xám có mức sRGB `tone`, sau khi chỉnh, tính theo sRGB.
    fn gray(grade: &ColorGrade, tone: f32) -> [f32; 3] {
        let g = Grade::new(grade).expect("có chỉnh");
        g.apply([srgb_to_linear(tone); 3]).map(linear_to_srgb)
    }

    fn zone(h: f32, s: f32, l: f32) -> GradeZone {
        GradeZone { h, s, l }
    }

    /// Lam vào vùng tối, cam vào vùng sáng: mỗi đầu ngả đúng màu của nó, đen và trắng giữ nguyên.
    #[test]
    fn each_zone_gets_its_own_color() {
        let grade = ColorGrade {
            shadows: zone(220.0, 40.0, 0.0),
            highlights: zone(40.0, 40.0, 0.0),
            ..ColorGrade::default()
        };
        let [r, _, b] = gray(&grade, 0.25);
        assert!(b > r + 0.04, "vùng tối phải ngả lam: {r} {b}");
        let [r, _, b] = gray(&grade, 0.8);
        assert!(r > b + 0.04, "vùng sáng phải ngả cam: {r} {b}");
        for tone in [0.0, 1.0] {
            assert!(gray(&grade, tone).iter().all(|v| (v - tone).abs() < 2e-3));
        }
    }

    /// Màu đo trên bảng ô xám chụp từ Lightroom (nguồn ở 05-pipeline-spec §2.3): ba vùng lục, lam, hồng với Đậm nhạt
    /// khoảng 89, Pha trộn 0 rồi 100. Công thức của dự án phải ra gần như vậy, kể cả ở mức đậm khác thường này.
    #[test]
    fn close_to_published_lightroom_patches() {
        const PATCHES: [(u8, [u8; 3], [u8; 3]); 9] = [
            (0x11, [1, 37, 20], [1, 37, 20]),
            (0x29, [0, 66, 39], [0, 65, 41]),
            (0x43, [1, 85, 70], [0, 88, 67]),
            (0x61, [63, 89, 115], [42, 98, 100]),
            (0x7F, [92, 102, 155], [97, 103, 133]),
            (0xA1, [147, 127, 177], [159, 110, 162]),
            (0xBD, [210, 146, 188], [215, 127, 182]),
            (0xD9, [253, 178, 208], [254, 166, 207]),
            (0xF0, [252, 221, 234], [255, 214, 232]),
        ];
        let lab = |rgb: [f32; 3]| linear_rec709_to_oklab(rgb.map(srgb_to_linear));
        for (blending, limit) in [(0.0, 0.016), (100.0, 0.026)] {
            let grade = ColorGrade {
                shadows: zone(137.0, 89.0, 0.0),
                midtones: zone(246.6, 89.0, 0.0),
                highlights: zone(338.7, 89.0, 0.0),
                blending,
                ..ColorGrade::default()
            };
            let errors = PATCHES.map(|(tone, low, high)| {
                let want = lab((if blending == 0.0 { low } else { high }).map(|v| f32::from(v) / 255.0));
                let got = lab(gray(&grade, f32::from(tone) / 255.0));
                (0..3).map(|i| (got[i] - want[i]).powi(2)).sum::<f32>().sqrt()
            });
            let mean = errors.iter().sum::<f32>() / errors.len() as f32;
            assert!(
                mean < limit && errors.iter().all(|e| *e < 0.045),
                "pha trộn {blending}: trung bình {mean}, {errors:?}"
            );
        }
    }

    /// Độ sáng của từng vùng: vùng tối nâng được điểm đen mà không đụng điểm trắng, vùng sáng thì ngược lại.
    #[test]
    fn lightness_moves_only_its_own_end() {
        let lifted = ColorGrade {
            shadows: zone(0.0, 0.0, 100.0),
            ..ColorGrade::default()
        };
        assert!((gray(&lifted, 0.0)[1] - 0.07).abs() < 2e-3);
        assert!((gray(&lifted, 1.0)[1] - 1.0).abs() < 1e-3);
        let dimmed = ColorGrade {
            highlights: zone(0.0, 0.0, -100.0),
            ..ColorGrade::default()
        };
        assert!(gray(&dimmed, 0.0)[1].abs() < 1e-3);
        assert!((gray(&dimmed, 1.0)[1] - 0.88).abs() < 2e-3);
        // Nâng vùng tối là cộng xám, nên hạt nhiễu có màu ở chỗ gần đen không bị khuếch đại thành đốm.
        let noise = Grade::new(&lifted).expect("có chỉnh").apply([0.0009, 0.0002, 0.0002]);
        assert!(noise[0] - noise[1] < 0.0015, "{noise:?}");
    }

    /// Kéo mọi thanh hết cỡ theo mọi hướng, chỗ sáng hơn vẫn không bao giờ thành tối hơn.
    #[test]
    fn extreme_lightness_never_inverts_tones() {
        let ends = [-100.0, 0.0, 100.0];
        for i in 0..81 {
            let pick = |place: usize| ends[i / 3usize.pow(place as u32) % 3];
            for blending in [0.0, 50.0, 100.0] {
                for balance in ends {
                    let grade = ColorGrade {
                        shadows: zone(0.0, 0.0, pick(0)),
                        midtones: zone(0.0, 0.0, pick(1)),
                        highlights: zone(0.0, 0.0, pick(2)),
                        global: zone(0.0, 0.0, pick(3)),
                        blending,
                        balance,
                    };
                    if !grade.is_active() {
                        continue;
                    }
                    let tones: Vec<f32> = (0..=200).map(|t| gray(&grade, t as f32 / 200.0)[1]).collect();
                    assert!(
                        tones.is_sorted_by(|a, b| *b >= a - 4e-4),
                        "{grade:?} làm đảo thứ tự sáng tối"
                    );
                }
            }
        }
    }

    /// Cân bằng dời ranh giới, Pha trộn nới khoảng chuyển; ba trọng số luôn cộng lại bằng 1 và không âm.
    #[test]
    fn balance_and_blending_shape_the_zones() {
        let weights = |blending, balance, tone| {
            let grade = ColorGrade {
                shadows: zone(220.0, 20.0, 0.0),
                blending,
                balance,
                ..ColorGrade::default()
            };
            Grade::new(&grade).expect("có chỉnh").weights(tone)
        };
        assert!(weights(50.0, -80.0, 0.5)[0] > 0.5 && weights(50.0, 80.0, 0.5)[0] < 0.01);
        assert_eq!(weights(0.0, 0.0, 0.5)[0], 0.0);
        assert!(weights(100.0, 0.0, 0.5)[0] > 0.04);
        for blending in [0.0, 50.0, 100.0] {
            for balance in [-100.0, 0.0, 100.0] {
                for tone in 0..=100 {
                    let w = weights(blending, balance, tone as f32 / 100.0);
                    assert!(
                        (w.iter().sum::<f32>() - 1.0).abs() < 1e-5 && w.iter().all(|v| *v >= 0.0),
                        "{w:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn nothing_to_do_without_color_or_lightness() {
        let grade = ColorGrade {
            shadows: zone(200.0, 0.0, 0.0),
            blending: 80.0,
            balance: -30.0,
            ..ColorGrade::default()
        };
        assert_eq!(Grade::new(&grade), None);
    }
}
