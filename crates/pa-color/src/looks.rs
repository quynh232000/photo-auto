//! Các preset có sẵn trong app, hợp với ảnh cưới và chân dung.
//!
//! Mọi bộ màu đều **không** đụng tới Phơi sáng và cân bằng trắng, nên ảnh đã cân sáng, cân màu vẫn giữ nguyên phần đó;
//! sắc ấm hay lạnh tạo bằng từng dải màu. Soi lại trên RAW thật: `cargo run -p pa-render --release --example looks_sheet`.

use crate::recipe::{BasicAdjust, EditRecipe, Effects, HslAdjust, HslBand, ToneCurve};

/// Một bộ màu có sẵn.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Định danh cố định; không đổi kể cả khi đổi tên hiển thị.
    pub id: &'static str,
    /// Tên hiển thị.
    pub name: &'static str,
    /// Công thức: chỉ có những phần mà preset được mang theo (05-pipeline-spec §3).
    pub recipe: EditRecipe,
}

/// Một dải màu: sắc độ, bão hoà, độ sáng (-100..=100).
const fn band(h: f32, s: f32, l: f32) -> HslBand {
    HslBand { h, s, l }
}

/// Đường cong đi qua các điểm `(x, y)`, tăng dần theo `x`.
fn curve(points: &[[f32; 2]]) -> ToneCurve {
    ToneCurve {
        points_rgb: points.to_vec(),
        ..ToneCurve::default()
    }
}

/// Mọi bộ màu có sẵn, theo thứ tự hiển thị. Bộ đầu tiên là "Gốc": không chỉnh gì, để bỏ preset đang áp.
pub fn builtin_looks() -> Vec<Look> {
    let look = |id, name, basic, hsl, tone_curve, effects| Look {
        id,
        name,
        recipe: EditRecipe {
            basic,
            hsl,
            tone_curve,
            effects,
            ..EditRecipe::default()
        },
    };
    let none = BasicAdjust::default;
    let plain = ToneCurve::default;
    vec![
        look("goc", "Gốc", none(), HslAdjust::default(), plain(), Effects::default()),
        look(
            "trong-treo",
            "Trong trẻo",
            BasicAdjust {
                contrast: -6.0,
                highlights: -25.0,
                shadows: 30.0,
                whites: 8.0,
                vibrance: 10.0,
                ..none()
            },
            HslAdjust {
                orange: band(0.0, -8.0, 14.0),
                yellow: band(0.0, -18.0, 8.0),
                green: band(0.0, -20.0, 10.0),
                ..HslAdjust::default()
            },
            curve(&[[0.0, 0.0], [0.25, 0.28], [0.5, 0.55], [0.75, 0.79], [1.0, 1.0]]),
            Effects::default(),
        ),
        look(
            "da-hong",
            "Da hồng",
            BasicAdjust {
                highlights: -18.0,
                shadows: 18.0,
                vibrance: 6.0,
                ..none()
            },
            HslAdjust {
                red: band(-4.0, 4.0, 6.0),
                orange: band(-22.0, -6.0, 16.0),
                yellow: band(-20.0, -25.0, 6.0),
                ..HslAdjust::default()
            },
            plain(),
            Effects::default(),
        ),
        look(
            "am-nhe",
            "Ấm nhẹ",
            BasicAdjust {
                contrast: 6.0,
                highlights: -18.0,
                shadows: 10.0,
                vibrance: 8.0,
                ..none()
            },
            HslAdjust {
                red: band(8.0, 4.0, 0.0),
                orange: band(4.0, 5.0, 4.0),
                yellow: band(-18.0, 5.0, 2.0),
                green: band(-30.0, -18.0, 0.0),
                aqua: band(0.0, -35.0, 0.0),
                blue: band(0.0, -30.0, -4.0),
                ..HslAdjust::default()
            },
            plain(),
            Effects::default(),
        ),
        look(
            "tram-am",
            "Trầm ấm",
            BasicAdjust {
                contrast: 14.0,
                highlights: -30.0,
                shadows: -8.0,
                saturation: -8.0,
                ..none()
            },
            HslAdjust {
                orange: band(0.0, 8.0, 4.0),
                yellow: band(-25.0, -10.0, -8.0),
                green: band(-40.0, -45.0, -15.0),
                aqua: band(0.0, -45.0, -10.0),
                blue: band(0.0, -40.0, -12.0),
                ..HslAdjust::default()
            },
            curve(&[[0.0, 0.03], [0.25, 0.22], [0.5, 0.47], [0.75, 0.74], [1.0, 0.97]]),
            Effects {
                vignette: -22.0,
                ..Effects::default()
            },
        ),
        look(
            "mau-phim",
            "Màu phim",
            BasicAdjust {
                highlights: -20.0,
                saturation: -10.0,
                ..none()
            },
            HslAdjust {
                red: band(6.0, -6.0, 0.0),
                orange: band(-4.0, -6.0, 5.0),
                yellow: band(-15.0, -20.0, 0.0),
                green: band(25.0, -35.0, -5.0),
                blue: band(-25.0, -20.0, 0.0),
                ..HslAdjust::default()
            },
            curve(&[[0.0, 0.06], [0.25, 0.25], [0.5, 0.52], [0.75, 0.77], [1.0, 0.96]]),
            Effects {
                grain: 24.0,
                ..Effects::default()
            },
        ),
        look(
            "ruc-ro",
            "Rực rỡ",
            BasicAdjust {
                contrast: 12.0,
                highlights: -20.0,
                shadows: 14.0,
                vibrance: 28.0,
                saturation: 2.0,
                ..none()
            },
            HslAdjust::default(),
            plain(),
            Effects {
                clarity: 14.0,
                ..Effects::default()
            },
        ),
        look(
            "diu-nhe",
            "Dịu nhẹ",
            BasicAdjust {
                contrast: -18.0,
                highlights: -20.0,
                shadows: 22.0,
                saturation: -18.0,
                vibrance: 8.0,
                ..none()
            },
            HslAdjust {
                orange: band(-5.0, 0.0, 8.0),
                ..HslAdjust::default()
            },
            curve(&[[0.0, 0.05], [0.5, 0.54], [1.0, 0.98]]),
            Effects {
                clarity: -22.0,
                ..Effects::default()
            },
        ),
        look(
            "den-trang",
            "Đen trắng",
            BasicAdjust {
                contrast: 14.0,
                highlights: -15.0,
                shadows: 8.0,
                saturation: -100.0,
                ..none()
            },
            HslAdjust {
                orange: band(0.0, 0.0, 14.0),
                blue: band(0.0, 0.0, -12.0),
                ..HslAdjust::default()
            },
            plain(),
            Effects {
                clarity: 12.0,
                ..Effects::default()
            },
        ),
        look(
            "den-trang-phim",
            "Đen trắng phim",
            BasicAdjust {
                contrast: 22.0,
                highlights: -20.0,
                saturation: -100.0,
                ..none()
            },
            HslAdjust {
                orange: band(0.0, 0.0, 10.0),
                ..HslAdjust::default()
            },
            curve(&[[0.0, 0.07], [0.25, 0.22], [0.5, 0.49], [0.75, 0.77], [1.0, 0.95]]),
            Effects {
                vignette: -20.0,
                grain: 38.0,
                ..Effects::default()
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Áp vào ảnh nào cũng giữ được phơi sáng, cân bằng trắng; định danh không trùng và an toàn để làm tên file.
    #[test]
    fn looks_are_valid_presets() {
        let looks = builtin_looks();
        assert_eq!(looks[0].recipe, EditRecipe::default());
        for (i, look) in looks.iter().enumerate() {
            let BasicAdjust {
                exposure,
                temp_offset,
                tint_offset,
                ..
            } = look.recipe.basic;
            assert_eq!([exposure, temp_offset, tint_offset], [0.0; 3], "{}", look.id);
            assert_eq!(look.recipe.effects.denoise, 0.0, "{}", look.id);
            assert!(
                look.recipe
                    .tone_curve
                    .points_rgb
                    .is_sorted_by(|a, b| a[0] < b[0] && a[1] < b[1])
            );
            assert!(look.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert!(
                looks[..i]
                    .iter()
                    .all(|other| other.id != look.id && other.recipe != look.recipe)
            );
        }
    }
}
