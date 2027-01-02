//! Bộ đọc preset màu Adobe Lightroom / Camera Raw (`.xmp`, định dạng XML/RDF).
//!
//! Quy đổi các tham số tương đương sang [`EditRecipe`]:
//! - Cơ bản: `Exposure2012`, `Temperature`/`IncrementalTemperature`, `Tint`/`IncrementalTint`,
//!   `Contrast2012`, `Highlights2012`, `Shadows2012`, `Whites2012`, `Blacks2012`,
//!   `Vibrance`, `Saturation`, và `ConvertToGrayscale="True"` (ảnh đen trắng → `saturation = -100`).
//! - Hiệu ứng: `Clarity2012`, `PostCropVignetteAmount`, `GrainAmount`. Khử nhiễu bị bỏ qua vì tuỳ từng ảnh chụp.
//! - Tone Curve: 4 thanh trượt tham số (`Parametric*`) và danh sách điểm `ToneCurvePV2012` (0..255 → 0..1).
//! - HSL 8 kênh: `HueAdjustment*`, `SaturationAdjustment*`, `LuminanceAdjustment*` (Red..Magenta).

use crate::error::{ColorError, Result};
use crate::recipe::{EditRecipe, HslBand};
use std::path::Path;

/// Kết quả phân tích một file preset `.xmp`.
#[derive(Debug, Clone)]
pub struct ParsedXmpPreset {
    /// Tên preset (đọc từ `crs:Name` nếu có, hoặc tên file không kèm đuôi).
    pub name: String,
    /// `true` nếu file `.xmp` có đặt Exposure hoặc WB (Temp/Tint).
    pub includes_wb_exposure: bool,
    /// Công thức chỉnh màu đã quy đổi sang [`EditRecipe`].
    pub recipe: EditRecipe,
}

/// Đọc và phân tích một file `.xmp` trên đĩa.
pub fn parse_xmp_file(path: &Path) -> Result<ParsedXmpPreset> {
    let text = std::fs::read_to_string(path)?;
    let fallback_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Preset XMP");
    parse_xmp_str(&text, fallback_name)
}

/// Phân tích nội dung chuỗi XML của một file `.xmp` Lightroom/ACR.
pub fn parse_xmp_str(xml: &str, fallback_name: &str) -> Result<ParsedXmpPreset> {
    if !xml.contains("crs:") && !xml.contains("x:xmpmeta") && !xml.contains("rdf:Description") {
        return Err(ColorError::InvalidCubeLut(
            "không phải file preset Lightroom/ACR .xmp hợp lệ".to_string(),
        ));
    }

    let mut recipe = EditRecipe::default();
    let mut includes_wb_exposure = false;

    if let Some(v) = read_f32(xml, "Exposure2012") {
        recipe.basic.exposure = v.clamp(-5.0, 5.0);
        if v.abs() > 1e-4 {
            includes_wb_exposure = true;
        }
    }
    if let Some(v) = read_f32(xml, "IncrementalTemperature") {
        recipe.basic.temp_offset = (v * 25.0).clamp(-4000.0, 6000.0);
        if v.abs() > 1e-4 {
            includes_wb_exposure = true;
        }
    } else if let Some(v) = read_f32(xml, "Temperature") {
        recipe.basic.temp_offset = (v - 6500.0).clamp(-4500.0, 18500.0);
        includes_wb_exposure = true;
    }
    if let Some(v) = read_f32(xml, "IncrementalTint").or_else(|| read_f32(xml, "Tint")) {
        recipe.basic.tint_offset = v.clamp(-150.0, 150.0);
        if v.abs() > 1e-4 {
            includes_wb_exposure = true;
        }
    }

    if let Some(v) = read_f32(xml, "Contrast2012") {
        recipe.basic.contrast = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Highlights2012") {
        recipe.basic.highlights = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Shadows2012") {
        recipe.basic.shadows = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Whites2012") {
        recipe.basic.whites = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Blacks2012") {
        recipe.basic.blacks = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Vibrance") {
        recipe.basic.vibrance = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "Saturation") {
        recipe.basic.saturation = v.clamp(-100.0, 100.0);
    }

    if let Some(v) = read_f32(xml, "Clarity2012") {
        recipe.effects.clarity = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "PostCropVignetteAmount") {
        recipe.effects.vignette = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "GrainAmount") {
        recipe.effects.grain = v.clamp(0.0, 100.0);
    }

    // Preset đen trắng của Lightroom (`ConvertToGrayscale="True"`).
    if read_attr_or_elem(xml, "ConvertToGrayscale").is_some_and(|s| s.eq_ignore_ascii_case("true")) {
        recipe.basic.saturation = -100.0;
    }

    // Tone Curve tham số.
    if let Some(v) = read_f32(xml, "ParametricHighlights") {
        recipe.tone_curve.parametric.h = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "ParametricLights") {
        recipe.tone_curve.parametric.l = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "ParametricDarks") {
        recipe.tone_curve.parametric.d = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = read_f32(xml, "ParametricShadows") {
        recipe.tone_curve.parametric.s = v.clamp(-100.0, 100.0);
    }

    // Tone Curve dạng điểm (`ToneCurvePV2012`).
    let curve_pts = read_tone_curve_points(xml, "ToneCurvePV2012");
    if curve_pts.len() >= 2 {
        recipe.tone_curve.points_rgb = curve_pts;
    }

    // HSL 8 kênh.
    recipe.hsl.red = read_hsl_band(xml, "Red");
    recipe.hsl.orange = read_hsl_band(xml, "Orange");
    recipe.hsl.yellow = read_hsl_band(xml, "Yellow");
    recipe.hsl.green = read_hsl_band(xml, "Green");
    recipe.hsl.aqua = read_hsl_band(xml, "Aqua");
    recipe.hsl.blue = read_hsl_band(xml, "Blue");
    recipe.hsl.purple = read_hsl_band(xml, "Purple");
    recipe.hsl.magenta = read_hsl_band(xml, "Magenta");

    let name = read_preset_name(xml)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback_name.to_string());

    Ok(ParsedXmpPreset {
        name,
        includes_wb_exposure,
        recipe,
    })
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

fn read_f32(xml: &str, key: &str) -> Option<f32> {
    read_attr_or_elem(xml, key)?.parse::<f32>().ok()
}

fn read_hsl_band(xml: &str, suffix: &str) -> HslBand {
    HslBand {
        h: read_f32(xml, &format!("HueAdjustment{suffix}"))
            .unwrap_or(0.0)
            .clamp(-100.0, 100.0),
        s: read_f32(xml, &format!("SaturationAdjustment{suffix}"))
            .unwrap_or(0.0)
            .clamp(-100.0, 100.0),
        l: read_f32(xml, &format!("LuminanceAdjustment{suffix}"))
            .unwrap_or(0.0)
            .clamp(-100.0, 100.0),
    }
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

/// Đọc danh sách điểm đường cong dạng `<rdf:li>x, y</rdf:li>` trong thẻ `<crs:<tag>>`.
fn read_tone_curve_points(xml: &str, tag: &str) -> Vec<[f32; 2]> {
    let open = format!("<crs:{tag}>");
    let close = format!("</crs:{tag}>");
    let Some(start) = xml.find(&open) else {
        return Vec::new();
    };
    let rest = &xml[start + open.len()..];
    let Some(end) = rest.find(&close) else {
        return Vec::new();
    };
    let mut block = &rest[..end];
    let mut pts = Vec::new();
    while let Some(li_start) = block.find("<rdf:li>") {
        let after = &block[li_start + "<rdf:li>".len()..];
        let Some(li_end) = after.find("</rdf:li>") else {
            break;
        };
        let content = after[..li_end].trim();
        if let Some((xs, ys)) = content.split_once(',')
            && let (Ok(x), Ok(y)) = (xs.trim().parse::<f32>(), ys.trim().parse::<f32>())
        {
            pts.push([(x / 255.0).clamp(0.0, 1.0), (y / 255.0).clamp(0.0, 1.0)]);
        }
        block = &after[li_end + "</rdf:li>".len()..];
    }
    pts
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
        assert_eq!(parsed.recipe.tone_curve.points_rgb.len(), 3);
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
    }
}
