//! Bộ đọc preset màu Adobe Lightroom / Camera Raw (`.xmp`, định dạng XML/RDF).
//!
//! Quy đổi các tham số tương đương sang [`EditRecipe`]:
//! - Cơ bản: `Exposure2012`, `Temperature`/`IncrementalTemperature`, `Tint`/`IncrementalTint`,
//!   `Contrast2012`, `Highlights2012`, `Shadows2012`, `Whites2012`, `Blacks2012`,
//!   `Vibrance`, `Saturation`.
//! - Ảnh đen trắng (`ConvertToGrayscale="True"`): `saturation = -100`, và độ sáng từng màu (`GrayMixer*`) thành Độ sáng
//!   của tám dải HSL.
//! - Hiệu ứng: `Clarity2012`, `PostCropVignetteAmount`, `GrainAmount`. Khử nhiễu và làm nét bị bỏ qua vì tuỳ từng ảnh
//!   chụp.
//! - Tone Curve: 4 thanh trượt tham số (`Parametric*`), đường cong chung `ToneCurvePV2012` và của từng kênh
//!   (`…Red`, `…Green`, `…Blue`), đổi sang trục của app bằng [`to_app_curve`].
//! - HSL 8 kênh: `HueAdjustment*`, `SaturationAdjustment*`, `LuminanceAdjustment*` (Red..Magenta).
//! - Màu theo vùng sáng tối: `SplitToning*` và `ColorGrade*`. Vùng tối và vùng sáng của Color Grading vẫn dùng tên cũ
//!   của Split Toning.
//!
//! Phần nào của preset mà app chưa làm được thì báo lại trong [`ParsedXmpPreset::gaps`].

use crate::error::{ColorError, Result};
use crate::recipe::{ColorGrade, EditRecipe, GradeZone, HslBand, ParametricCurve, ToneCurve};
use crate::xmp_curve::to_app_curve;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::Path;

/// Phần của preset Lightroom mà app chưa làm được, nên ảnh ra khác Lightroom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XmpGap {
    /// Profile màu khác mặc định, thường là một bảng màu riêng.
    Profile,
    /// Hiệu chuẩn máy ảnh (Calibration).
    Calibration,
    /// Khử mù (Dehaze).
    Dehaze,
    /// Kết cấu (Texture).
    Texture,
    /// Chỉnh một màu chọn trên ảnh (Point Color).
    PointColor,
    /// Vùng chỉnh riêng (Masking).
    Masking,
    /// Bản xử lý trước 2012: các thanh sáng tối có tên và nghĩa khác.
    OldProcess,
    /// Phần mà chỉ bản app mới hơn biết tên.
    #[serde(other)]
    Other,
}

/// Kết quả phân tích một file preset `.xmp`.
#[derive(Debug, Clone)]
pub struct ParsedXmpPreset {
    /// Tên preset (đọc từ `crs:Name` nếu có, hoặc tên file không kèm đuôi).
    pub name: String,
    /// `true` nếu file `.xmp` có đặt Exposure hoặc WB (Temp/Tint).
    pub includes_wb_exposure: bool,
    /// Công thức chỉnh màu đã quy đổi sang [`EditRecipe`].
    pub recipe: EditRecipe,
    /// Những phần đã phải bỏ qua, không trùng nhau.
    pub gaps: Vec<XmpGap>,
    /// Các điểm của đường cong chung đúng như trong file (mã sRGB, 0..=1); rỗng khi không có hoặc là đường chéo. Bản
    /// app cũ lưu thẳng các điểm này vào preset, nên nhờ chúng mà nhận ra preset đã nhập từ trước.
    pub file_curve: Vec<[f32; 2]>,
}

/// Các khối con có thông số của riêng nó: profile, vùng chỉnh riêng, chỗ đã xoá. Tên trùng trong đó không phải là thông
/// số của cả ảnh.
const NESTED: [&str; 7] = [
    "Look",
    "MaskGroupBasedCorrections",
    "GradientBasedCorrections",
    "CircularGradientBasedCorrections",
    "PaintBasedCorrections",
    "PointColors",
    "RetouchAreas",
];

/// Đọc và phân tích một file `.xmp` trên đĩa.
pub fn parse_xmp_file(path: &Path) -> Result<ParsedXmpPreset> {
    let text = std::fs::read_to_string(path)?;
    let fallback_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Preset XMP");
    parse_xmp_str(&text, fallback_name)
}

/// Phân tích nội dung chuỗi XML của một file `.xmp` Lightroom/ACR.
/// - `fallback_name`: tên dùng khi trong file không có tên preset.
///
/// Lỗi khi file không có thông số chỉnh màu nào của Lightroom, như `.xmp` do máy ảnh ghi.
pub fn parse_xmp_str(xml: &str, fallback_name: &str) -> Result<ParsedXmpPreset> {
    if !xml.contains("crs:") {
        return Err(ColorError::InvalidXmpPreset);
    }
    let mut main = xml.to_owned();
    for tag in NESTED {
        while let Some(range) = find_block(&main, tag) {
            main.replace_range(range, "");
        }
    }
    let slider = |key: &str, limit: f32| read_f32(&main, key).unwrap_or(0.0).clamp(-limit, limit);
    let flag = |key: &str| read_attr_or_elem(&main, key).is_some_and(|v| v.eq_ignore_ascii_case("true"));

    let mut recipe = EditRecipe::default();
    let basic = &mut recipe.basic;
    basic.exposure = slider("Exposure2012", 5.0);
    let (relative, kelvin) = (
        read_f32(&main, "IncrementalTemperature"),
        read_f32(&main, "Temperature"),
    );
    basic.temp_offset = match (relative, kelvin) {
        (Some(v), _) => (v * 25.0).clamp(-4000.0, 6000.0),
        (None, Some(v)) => (v - 6500.0).clamp(-4500.0, 18500.0),
        (None, None) => 0.0,
    };
    let tint = read_f32(&main, "IncrementalTint").or_else(|| read_f32(&main, "Tint"));
    basic.tint_offset = tint.unwrap_or(0.0).clamp(-150.0, 150.0);
    let includes_wb_exposure =
        [basic.exposure, basic.temp_offset, basic.tint_offset] != [0.0; 3] || (relative.is_none() && kelvin.is_some());
    basic.contrast = slider("Contrast2012", 100.0);
    basic.highlights = slider("Highlights2012", 100.0);
    basic.shadows = slider("Shadows2012", 100.0);
    basic.whites = slider("Whites2012", 100.0);
    basic.blacks = slider("Blacks2012", 100.0);
    basic.vibrance = slider("Vibrance", 100.0);
    basic.saturation = slider("Saturation", 100.0);

    recipe.effects.clarity = slider("Clarity2012", 100.0);
    recipe.effects.vignette = slider("PostCropVignetteAmount", 100.0);
    recipe.effects.grain = slider("GrainAmount", 100.0).max(0.0);

    recipe.tone_curve = ToneCurve {
        parametric: ParametricCurve {
            h: slider("ParametricHighlights", 100.0),
            l: slider("ParametricLights", 100.0),
            d: slider("ParametricDarks", 100.0),
            s: slider("ParametricShadows", 100.0),
        },
        points_red: to_app_curve(&read_points(&main, "ToneCurvePV2012Red")),
        points_green: to_app_curve(&read_points(&main, "ToneCurvePV2012Green")),
        points_blue: to_app_curve(&read_points(&main, "ToneCurvePV2012Blue")),
        ..ToneCurve::default()
    };
    let file_curve = read_points(&main, "ToneCurvePV2012");
    if !file_curve.is_empty() {
        recipe.tone_curve.points_rgb = to_app_curve(&file_curve);
    }

    let gray = flag("ConvertToGrayscale");
    if gray {
        recipe.basic.saturation = -100.0;
    }
    let band = |color: &str| {
        let value = |kind: &str| slider(&format!("{kind}{color}"), 100.0);
        if gray {
            HslBand {
                l: value("GrayMixer"),
                ..HslBand::default()
            }
        } else {
            HslBand {
                h: value("HueAdjustment"),
                s: value("SaturationAdjustment"),
                l: value("LuminanceAdjustment"),
            }
        }
    };
    recipe.hsl.red = band("Red");
    recipe.hsl.orange = band("Orange");
    recipe.hsl.yellow = band("Yellow");
    recipe.hsl.green = band("Green");
    recipe.hsl.aqua = band("Aqua");
    recipe.hsl.blue = band("Blue");
    recipe.hsl.purple = band("Purple");
    recipe.hsl.magenta = band("Magenta");

    recipe.grade = read_grade(&main);

    let name = read_preset_name(&main)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback_name.to_string());

    Ok(ParsedXmpPreset {
        name,
        includes_wb_exposure,
        recipe,
        gaps: find_gaps(xml, &main),
        file_curve,
    })
}

/// Màu theo vùng sáng tối. Mọi vùng không đổi gì thì trả mặc định, để recipe không mang theo các số vô nghĩa.
fn read_grade(main: &str) -> ColorGrade {
    let zone = |hue: &str, saturation: &str, lightness: &str| {
        let value = |key: &str| read_f32(main, key).unwrap_or(0.0);
        GradeZone {
            h: value(hue).clamp(0.0, 360.0),
            s: value(saturation).clamp(0.0, 100.0),
            l: value(lightness).clamp(-100.0, 100.0),
        }
    };
    // Preset lưu trước khi có Color Grading không ghi Pha trộn; Lightroom coi chúng là 100.
    let blending = if main.contains("crs:ColorGrade") { 50.0 } else { 100.0 };
    let grade = ColorGrade {
        shadows: zone(
            "SplitToningShadowHue",
            "SplitToningShadowSaturation",
            "ColorGradeShadowLum",
        ),
        midtones: zone("ColorGradeMidtoneHue", "ColorGradeMidtoneSat", "ColorGradeMidtoneLum"),
        highlights: zone(
            "SplitToningHighlightHue",
            "SplitToningHighlightSaturation",
            "ColorGradeHighlightLum",
        ),
        global: zone("ColorGradeGlobalHue", "ColorGradeGlobalSat", "ColorGradeGlobalLum"),
        blending: read_f32(main, "ColorGradeBlending")
            .unwrap_or(blending)
            .clamp(0.0, 100.0),
        balance: read_f32(main, "SplitToningBalance").unwrap_or(0.0).clamp(-100.0, 100.0),
    };
    if grade.is_active() {
        grade
    } else {
        ColorGrade::default()
    }
}

/// Những phần của file mà app chưa làm được.
/// - `xml`: cả file;
/// - `main`: file đã bỏ các khối [`NESTED`].
fn find_gaps(xml: &str, main: &str) -> Vec<XmpGap> {
    let used = |keys: &[&str]| keys.iter().any(|key| read_f32(main, key).is_some_and(|v| v != 0.0));
    let nested = |tag: &str| find_block(xml, tag).map(|range| &xml[range]);
    let plain = |name: &str| {
        name.is_empty()
            || name.starts_with("Adobe Standard")
            || ["Adobe Color", "Adobe Monochrome", "Embedded"].contains(&name)
    };
    let look = nested("Look").and_then(|block| read_attr_or_elem(block, "Name"));
    let camera = read_attr_or_elem(main, "CameraProfile");
    let masks = ["MaskGroup", "Gradient", "CircularGradient", "Paint"];
    let calibration = [
        "ShadowTint",
        "RedHue",
        "RedSaturation",
        "GreenHue",
        "GreenSaturation",
        "BlueHue",
        "BlueSaturation",
    ];
    // Không chọn màu nào thì Lightroom vẫn ghi một dòng toàn số âm.
    let point_color = nested("PointColors").is_some_and(|block| {
        let first = |item: &str| item.split(',').next().and_then(|v| v.trim().parse::<f32>().ok());
        list_items(block).any(|item| first(item).is_some_and(|v| v >= 0.0))
    });
    [
        (XmpGap::Profile, ![look, camera].into_iter().flatten().all(plain)),
        (XmpGap::Calibration, used(&calibration)),
        (XmpGap::Dehaze, used(&["Dehaze"])),
        (XmpGap::Texture, used(&["Texture"])),
        (XmpGap::PointColor, point_color),
        (
            XmpGap::Masking,
            masks
                .iter()
                .any(|kind| nested(&format!("{kind}BasedCorrections")).is_some_and(|b| b.contains("<rdf:li"))),
        ),
        (
            XmpGap::OldProcess,
            read_f32(main, "ProcessVersion").is_some_and(|version| version < 6.7),
        ),
    ]
    .into_iter()
    .filter_map(|(gap, found)| found.then_some(gap))
    .collect()
}

/// Vị trí khối `<crs:tag …>…</crs:tag>` đầu tiên; `None` khi không có hoặc khối rỗng viết gọn (`<crs:tag/>`).
fn find_block(xml: &str, tag: &str) -> Option<Range<usize>> {
    let (open, close) = (format!("<crs:{tag}"), format!("</crs:{tag}>"));
    let (start, _) = xml
        .match_indices(&open)
        .find(|(at, _)| xml[at + open.len()..].starts_with(|c: char| c == '>' || c.is_whitespace()))?;
    let end = xml[start..].find(&close)?;
    Some(start..start + end + close.len())
}

/// Đọc giá trị thuộc tính `crs:<key>="..."` hoặc thẻ con `<crs:<key>>...</crs:<key>>`.
fn read_attr_or_elem<'a>(xml: &'a str, key: &str) -> Option<&'a str> {
    let attr_dq = format!("crs:{key}=\"");
    if let Some(pos) = xml.find(&attr_dq) {
        let rest = &xml[pos + attr_dq.len()..];
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].trim());
        }
    }
    let attr_sq = format!("crs:{key}='");
    if let Some(pos) = xml.find(&attr_sq) {
        let rest = &xml[pos + attr_sq.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(rest[..end].trim());
        }
    }
    let open = format!("<crs:{key}>");
    let close = format!("</crs:{key}>");
    if let Some(start) = xml.find(&open) {
        let rest = &xml[start + open.len()..];
        if let Some(end) = rest.find(&close) {
            return Some(rest[..end].trim());
        }
    }
    None
}

/// Số của một thông số; `-0` đọc thành `0`.
fn read_f32(xml: &str, key: &str) -> Option<f32> {
    let value = read_attr_or_elem(xml, key)?.parse::<f32>().ok()?;
    value.is_finite().then_some(value + 0.0)
}

/// Đọc tên preset trong khối `<crs:Name><rdf:Alt><rdf:li ...>...</rdf:li></rdf:Alt></crs:Name>`.
fn read_preset_name(xml: &str) -> Option<String> {
    let start = xml.find("<crs:Name>")?;
    let rest = &xml[start + "<crs:Name>".len()..];
    let end = rest.find("</crs:Name>")?;
    let block = &rest[..end];
    let li_start = block.find("<rdf:li")?;
    let after_li = &block[li_start..];
    let gt = after_li.find('>')?;
    let text = &after_li[gt + 1..];
    let li_end = text.find("</rdf:li>")?;
    Some(unescape_xml(text[..li_end].trim()))
}

/// Nội dung các thẻ `<rdf:li>…</rdf:li>` của một khối, theo thứ tự.
fn list_items(block: &str) -> impl Iterator<Item = &str> {
    block
        .split("<rdf:li>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</rdf:li>"))
        .map(|(item, _)| item.trim())
}

/// Đọc đường cong dạng điểm `<rdf:li>x, y</rdf:li>` trong thẻ `<crs:<tag>>`, theo mã sRGB 0..=1. Rỗng khi không có hoặc
/// là đường chéo, tức không đổi gì.
fn read_points(xml: &str, tag: &str) -> Vec<[f32; 2]> {
    let block = find_block(xml, tag).map_or("", |range| &xml[range]);
    let level = |v: &str| {
        let value = v.trim().parse::<f32>().ok()?;
        value.is_finite().then(|| (value / 255.0).clamp(0.0, 1.0))
    };
    let mut points: Vec<[f32; 2]> = list_items(block)
        .filter_map(|item| item.split_once(',').and_then(|(x, y)| Some([level(x)?, level(y)?])))
        .collect();
    if points.len() < 2 || points == [[0.0, 0.0], [1.0, 1.0]] {
        points.clear();
    }
    points
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delta_e::{linear_to_srgb, srgb_to_linear};
    use crate::lut::DisplaySteps;

    #[test]
    fn parses_lightroom_color_and_curve_xmp() {
        let sample = r#"
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      crs:Exposure2012="+0.45"
      crs:Contrast2012="+18"
      crs:Vibrance="+12"
      crs:Saturation="-6"
      crs:HueAdjustmentOrange="-5"
      crs:SaturationAdjustmentOrange="-10"
      crs:LuminanceAdjustmentOrange="+8"
      crs:ParametricShadows="+10">
      <crs:Name>
        <rdf:Alt><rdf:li xml:lang="x-default">Alexia C1 &amp; Warm</rdf:li></rdf:Alt>
      </crs:Name>
      <crs:ToneCurvePV2012>
        <rdf:Seq>
          <rdf:li>0, 12</rdf:li>
          <rdf:li>128, 134</rdf:li>
          <rdf:li>255, 245</rdf:li>
        </rdf:Seq>
      </crs:ToneCurvePV2012>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

        let parsed = parse_xmp_str(sample, "fallback").expect("parse ok");
        assert_eq!(parsed.name, "Alexia C1 & Warm");
        assert!(parsed.includes_wb_exposure);
        assert!((parsed.recipe.basic.exposure - 0.45).abs() < 1e-4);
        assert_eq!(parsed.recipe.basic.contrast, 18.0);
        assert_eq!(parsed.recipe.basic.vibrance, 12.0);
        assert_eq!(parsed.recipe.basic.saturation, -6.0);
        assert_eq!(parsed.recipe.hsl.orange.h, -5.0);
        assert_eq!(parsed.recipe.hsl.orange.s, -10.0);
        assert_eq!(parsed.recipe.hsl.orange.l, 8.0);
        assert_eq!(parsed.recipe.tone_curve.parametric.s, 10.0);
        assert!(parsed.recipe.tone_curve.points_rgb.len() >= 3);
        assert_eq!(parsed.recipe.grade, ColorGrade::default());
        assert!(parsed.gaps.is_empty(), "{:?}", parsed.gaps);
    }

    /// Một điểm xám đi qua đường cong ra đúng mã sRGB như trong Lightroom: tại các điểm ghi trong file, và ở giữa hai
    /// điểm.
    #[test]
    fn curve_keeps_the_gray_levels_of_lightroom() {
        let sample = r#"<rdf:Description><crs:ToneCurvePV2012><rdf:Seq>
            <rdf:li>0, 30</rdf:li><rdf:li>255, 240</rdf:li>
        </rdf:Seq></crs:ToneCurvePV2012></rdf:Description>"#;
        let recipe = parse_xmp_str(sample, "Mờ").expect("parse ok").recipe;
        let steps = DisplaySteps::new(&recipe, None);
        for (input, output) in [
            (0.0f32, 30.0f32),
            (17.0, 44.0),
            (34.0, 58.0),
            (85.0, 100.0),
            (255.0, 240.0),
        ] {
            let display = srgb_to_linear(input / 255.0).powf(1.0 / 2.4);
            let shown = linear_to_srgb(steps.eval([display; 3])[1].powf(2.4)) * 255.0;
            assert!((shown - output).abs() < 1.2, "{input}: {shown} thay vì {output}");
        }
    }

    /// Preset như Lightroom Classic hiện nay ghi ra: màu theo vùng, đường cong từng kênh, và một profile có đường cong,
    /// thanh trượt của riêng nó.
    #[test]
    fn parses_color_grading_and_channel_curves() {
        let sample = r#"
  <rdf:Description rdf:about="" crs:PresetType="Normal" crs:ProcessVersion="15.4"
    crs:Contrast2012="+8" crs:Dehaze="0" crs:Texture="0" crs:CameraProfile="Adobe Standard"
    crs:SplitToningShadowHue="222" crs:SplitToningShadowSaturation="14" crs:SplitToningHighlightHue="42"
    crs:SplitToningHighlightSaturation="9" crs:SplitToningBalance="-20" crs:ColorGradeMidtoneHue="30"
    crs:ColorGradeMidtoneSat="5" crs:ColorGradeShadowLum="+12" crs:ColorGradeMidtoneLum="0"
    crs:ColorGradeHighlightLum="-4" crs:ColorGradeBlending="65" crs:ColorGradeGlobalHue="0"
    crs:ColorGradeGlobalSat="0" crs:ColorGradeGlobalLum="0">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Phim ấm</rdf:li></rdf:Alt></crs:Name>
   <crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red>
   <crs:ToneCurvePV2012Blue><rdf:Seq><rdf:li>0, 18</rdf:li><rdf:li>255, 238</rdf:li></rdf:Seq></crs:ToneCurvePV2012Blue>
   <crs:PointColors><rdf:Seq><rdf:li>-1.000000, -1.000000, -1.000000</rdf:li></rdf:Seq></crs:PointColors>
   <crs:Look>
    <rdf:Description crs:Name="Adobe Color" crs:Amount="1">
     <crs:Parameters><rdf:Description crs:Clarity2012="+50" crs:ConvertToGrayscale="True">
      <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>22, 16</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
     </rdf:Description></crs:Parameters>
    </rdf:Description>
   </crs:Look>
  </rdf:Description>"#;
        let parsed = parse_xmp_str(sample, "tên file").expect("parse ok");
        assert_eq!(parsed.name, "Phim ấm");
        assert!(parsed.gaps.is_empty(), "{:?}", parsed.gaps);
        let zone = |h, s, l| GradeZone { h, s, l };
        assert_eq!(
            parsed.recipe.grade,
            ColorGrade {
                shadows: zone(222.0, 14.0, 12.0),
                midtones: zone(30.0, 5.0, 0.0),
                highlights: zone(42.0, 9.0, -4.0),
                global: zone(0.0, 0.0, 0.0),
                blending: 65.0,
                balance: -20.0,
            }
        );
        let curve = &parsed.recipe.tone_curve;
        assert_eq!(
            curve.points_rgb,
            ToneCurve::default().points_rgb,
            "không đọc nhầm của profile"
        );
        assert!(curve.points_red.is_empty() && curve.points_green.is_empty());
        assert!(curve.points_blue.len() >= 2);
        assert_eq!(
            (parsed.recipe.effects.clarity, parsed.recipe.basic.saturation),
            (0.0, 0.0)
        );
    }

    /// Split Toning của các bản Lightroom cũ không ghi Pha trộn: như Lightroom, coi là 100. Không nhuộm gì thì bỏ hết.
    #[test]
    fn old_split_toning_blends_fully() {
        let old = r#"<rdf:Description crs:SplitToningShadowHue="215" crs:SplitToningShadowSaturation="20" crs:SplitToningBalance="+15"/>"#;
        let grade = parse_xmp_str(old, "Cũ").expect("parse ok").recipe.grade;
        assert_eq!((grade.shadows.s, grade.blending, grade.balance), (20.0, 100.0, 15.0));
        let unused = r#"<rdf:Description crs:SplitToningShadowHue="215" crs:SplitToningShadowSaturation="0" crs:ColorGradeBlending="80"/>"#;
        let recipe = parse_xmp_str(unused, "Trống").expect("parse ok").recipe;
        assert_eq!(recipe, EditRecipe::default());
    }

    /// Phần chưa làm được thì báo đúng tên, mỗi thứ một lần; `.xmp` do máy ảnh ghi thì không phải preset.
    #[test]
    fn reports_what_it_cannot_do() {
        let sample = r#"
  <rdf:Description crs:ProcessVersion="5.7" crs:Dehaze="+12" crs:Texture="-8" crs:RedHue="+10" crs:BlueSaturation="+30"
    crs:CameraProfile="Camera Portrait">
   <crs:PointColors><rdf:Seq><rdf:li>19.69, 0.31, 0.49</rdf:li></rdf:Seq></crs:PointColors>
   <crs:MaskGroupBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:LocalExposure2012="0.2"/></rdf:li></rdf:Seq></crs:MaskGroupBasedCorrections>
   <crs:Look><rdf:Description crs:Name="Adobe Color"/></crs:Look>
  </rdf:Description>"#;
        use XmpGap::*;
        assert_eq!(
            parse_xmp_str(sample, "Đủ thứ").expect("parse ok").gaps,
            [Profile, Calibration, Dehaze, Texture, PointColor, Masking, OldProcess]
        );
        let look = r#"<rdf:Description><crs:Look><rdf:Description crs:Name="Modern 04"/></crs:Look></rdf:Description>"#;
        assert_eq!(parse_xmp_str(look, "Profile").expect("parse ok").gaps, [Profile]);
        let empty = r#"<rdf:Description crs:Dehaze="0"><crs:Look/><crs:PointColors/></rdf:Description>"#;
        assert!(parse_xmp_str(empty, "Trống").expect("parse ok").gaps.is_empty());
        let camera = r#"<x:xmpmeta><rdf:RDF><rdf:Description xmp:Rating="3"/></rdf:RDF></x:xmpmeta>"#;
        assert!(parse_xmp_str(camera, "DSC0001").is_err());
        // Điểm hỏng trên đường cong thì bỏ riêng điểm đó.
        let broken = r#"<rdf:Description><crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 20</rdf:li><rdf:li>NaN, 9</rdf:li>
            <rdf:li>x</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012></rdf:Description>"#;
        let curve = parse_xmp_str(broken, "Hỏng").expect("parse ok").file_curve;
        assert_eq!(curve, [[0.0, 20.0 / 255.0], [1.0, 1.0]]);
        // Bản app sau này ghi một tên lạ: preset vẫn đọc được.
        assert_eq!(serde_json::from_str::<XmpGap>(r#""sau_nay""#).unwrap(), Other);
        assert_eq!(serde_json::to_string(&PointColor).unwrap(), r#""point_color""#);
    }

    #[test]
    fn parses_bw_xmp() {
        let sample = r#"<rdf:Description crs:ConvertToGrayscale="True" crs:Contrast2012="25" crs:GrainAmount="30" crs:PostCropVignetteAmount="-12" />"#;
        let parsed = parse_xmp_str(sample, "ALEXIA BW").expect("parse ok");
        assert_eq!(parsed.name, "ALEXIA BW");
        assert_eq!(parsed.recipe.basic.saturation, -100.0);
        assert_eq!(parsed.recipe.basic.contrast, 25.0);
        assert_eq!(
            (parsed.recipe.effects.grain, parsed.recipe.effects.vignette),
            (30.0, -12.0)
        );
        assert!(parsed.recipe.hsl.is_identity());
        // Tỉ lệ đen trắng theo màu là độ sáng của dải màu đó; các thanh HSL của ảnh màu thì Lightroom không dùng.
        let mixed = r#"<rdf:Description crs:ConvertToGrayscale="True" crs:GrayMixerOrange="+22" crs:HueAdjustmentOrange="+9" />"#;
        let orange = parse_xmp_str(mixed, "BW").expect("parse ok").recipe.hsl.orange;
        assert_eq!((orange.h, orange.s, orange.l), (0.0, 0.0, 22.0));
    }
}
