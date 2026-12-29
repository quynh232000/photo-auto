//! Metadata ghi vào file xuất: EXIF (máy, ống kính, thông số và giờ chụp, tác giả, bản quyền) và
//! XMP (tác giả, bản quyền dạng Unicode).
//!
//! - Nguồn RAW: dựng EXIF từ [`RawMetadata`] của LibRaw.
//! - Nguồn JPEG (chế độ `PreviewOnly`): giữ nguyên khối EXIF gốc của file nguồn (pixel không bị
//!   xoay nên thẻ Orientation gốc vẫn đúng); tác giả, bản quyền chỉ ghi vào XMP.
//! - Pixel xuất từ RAW đã xoay đúng hướng, nên `Orientation` luôn là 1.
//!
//! Giờ chụp: LibRaw đổi chuỗi giờ trong file RAW sang Unix bằng `mktime` (hiểu theo múi giờ của
//! máy tính), nên ở đây đổi ngược theo giờ địa phương để ra đúng giờ đồng hồ máy ảnh.

use crate::ifd::{Ifd, Value, tiff_header};
use chrono::{DateTime, Local, TimeZone};
use pa_raw::RawMetadata;
use serde::{Deserialize, Serialize};

/// Độ phân giải ghi vào file (dpi). Chỉ là gợi ý khi in; 300 là mức các phòng in ảnh hay dùng.
const EXPORT_DPI: u32 = 300;

// Tag IFD0.
const TAG_MAKE: u16 = 0x010F;
const TAG_MODEL: u16 = 0x0110;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_X_RESOLUTION: u16 = 0x011A;
const TAG_Y_RESOLUTION: u16 = 0x011B;
const TAG_RESOLUTION_UNIT: u16 = 0x0128;
const TAG_SOFTWARE: u16 = 0x0131;
const TAG_DATE_TIME: u16 = 0x0132;
const TAG_ARTIST: u16 = 0x013B;
const TAG_COPYRIGHT: u16 = 0x8298;
/// Con trỏ tới IFD EXIF.
pub(crate) const TAG_EXIF_IFD: u16 = 0x8769;

// Tag IFD EXIF.
const TAG_EXPOSURE_TIME: u16 = 0x829A;
const TAG_F_NUMBER: u16 = 0x829D;
const TAG_ISO: u16 = 0x8827;
const TAG_EXIF_VERSION: u16 = 0x9000;
const TAG_DATE_TIME_ORIGINAL: u16 = 0x9003;
const TAG_DATE_TIME_DIGITIZED: u16 = 0x9004;
const TAG_OFFSET_TIME_ORIGINAL: u16 = 0x9011;
const TAG_FOCAL_LENGTH: u16 = 0x920A;
const TAG_COLOR_SPACE: u16 = 0xA001;
const TAG_PIXEL_X: u16 = 0xA002;
const TAG_PIXEL_Y: u16 = 0xA003;
const TAG_LENS_MODEL: u16 = 0xA434;

/// Tiền tố đoạn APP1 chứa XMP trong JPEG.
pub(crate) const XMP_JPEG_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// Tuỳ chọn metadata của một lượt xuất (một phần của `ExportProfile`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MetadataOptions {
    /// Ghi máy ảnh, ống kính, thông số và giờ chụp (mặc định bật). Tắt khi khách không muốn lộ
    /// thông tin chụp; ColorSpace, kích thước và tác giả/bản quyền vẫn ghi.
    pub camera: bool,
    /// Tác giả (EXIF `Artist`, XMP `dc:creator`); rỗng = không ghi.
    pub artist: String,
    /// Bản quyền (EXIF `Copyright`, XMP `dc:rights`); rỗng = không ghi.
    pub copyright: String,
    /// Tên + phiên bản phần mềm (EXIF `Software`, XMP `xmp:CreatorTool`). App điền khi xếp lô
    /// xuất (lấy từ cấu hình thương hiệu, ADR-11); rỗng = không ghi.
    pub software: String,
    /// Số giây cộng vào giờ chụp đọc từ RAW, để giờ trong ảnh xuất khớp giữa các máy. Riêng từng ảnh nên app điền
    /// lúc xuất ảnh đó, không lưu trong profile. EXIF chép nguyên từ nguồn JPEG không bị đổi.
    #[serde(skip)]
    pub clock_offset_s: i64,
}

impl Default for MetadataOptions {
    fn default() -> Self {
        Self {
            camera: true,
            artist: String::new(),
            copyright: String::new(),
            software: String::new(),
            clock_offset_s: 0,
        }
    }
}

/// Metadata lấy từ ảnh nguồn.
#[derive(Debug, Clone)]
pub(crate) enum SourceMetadata {
    /// Thông tin LibRaw của file RAW.
    Raw(RawMetadata),
    /// Khối EXIF (cấu trúc TIFF, không có tiền tố `Exif\0\0`) của file JPEG nguồn.
    Exif(Vec<u8>),
    /// Không có.
    None,
}

/// Giờ địa phương dạng EXIF (`YYYY:MM:DD HH:MM:SS`) và độ lệch múi giờ (`+07:00`).
fn exif_local_time(t: DateTime<Local>) -> (String, String) {
    (t.format("%Y:%m:%d %H:%M:%S").to_string(), t.format("%:z").to_string())
}

/// Giờ chụp (Unix giây do LibRaw tính theo giờ địa phương) → giờ đồng hồ máy ảnh dạng EXIF.
fn capture_time(unix: i64) -> Option<(String, String)> {
    Local.timestamp_opt(unix, 0).earliest().map(exif_local_time)
}

/// Thời gian phơi sáng (giây) sang phân số EXIF: `1/250` khi mẫu gần nguyên, ngược lại thập phân.
fn exposure_rational(s: f32) -> (u32, u32) {
    let s = f64::from(s);
    if s < 1.0 {
        let denom = (1.0 / s).round();
        if denom >= 1.0 && ((1.0 / denom) - s).abs() / s < 0.01 {
            return (1, denom as u32);
        }
        ((s * 1e6).round() as u32, 1_000_000)
    } else {
        ((s * 10.0).round() as u32, 10)
    }
}

/// Số thực dương sang phân số một chữ số thập phân (khẩu độ, tiêu cự).
fn tenths(v: f32) -> (u32, u32) {
    ((f64::from(v) * 10.0).round() as u32, 10)
}

/// Dựng IFD0 và IFD EXIF (chưa có con trỏ `TAG_EXIF_IFD`) cho ảnh xuất `width × height`.
/// `camera` = `None` khi không có thông tin máy hoặc người dùng tắt ghi thông tin chụp.
pub(crate) fn build_ifds(camera: Option<&RawMetadata>, opts: &MetadataOptions, width: u32, height: u32) -> (Ifd, Ifd) {
    let mut ifd0 = Ifd::new();
    let mut exif = Ifd::new();

    ifd0.set(TAG_ORIENTATION, Value::Short(vec![1]));
    ifd0.set(TAG_X_RESOLUTION, Value::Rational(vec![(EXPORT_DPI, 1)]));
    ifd0.set(TAG_Y_RESOLUTION, Value::Rational(vec![(EXPORT_DPI, 1)]));
    ifd0.set(TAG_RESOLUTION_UNIT, Value::Short(vec![2]));
    ifd0.set_text(TAG_SOFTWARE, &opts.software);
    ifd0.set(TAG_DATE_TIME, Value::Ascii(exif_local_time(Local::now()).0));
    ifd0.set_text(TAG_ARTIST, &opts.artist);
    ifd0.set_text(TAG_COPYRIGHT, &opts.copyright);

    exif.set(TAG_EXIF_VERSION, Value::Undefined(b"0232".to_vec()));
    exif.set(TAG_COLOR_SPACE, Value::Short(vec![1])); // sRGB
    exif.set(TAG_PIXEL_X, Value::Long(vec![width]));
    exif.set(TAG_PIXEL_Y, Value::Long(vec![height]));

    if let Some(m) = camera {
        ifd0.set_text(TAG_MAKE, &m.make);
        ifd0.set_text(TAG_MODEL, &m.model);
        exif.set_text(TAG_LENS_MODEL, &m.lens);
        if m.shutter_s > 0.0 {
            exif.set(TAG_EXPOSURE_TIME, Value::Rational(vec![exposure_rational(m.shutter_s)]));
        }
        if m.aperture > 0.0 {
            exif.set(TAG_F_NUMBER, Value::Rational(vec![tenths(m.aperture)]));
        }
        if m.iso > 0.0 {
            exif.set(TAG_ISO, Value::Short(vec![m.iso.round().min(65535.0) as u16]));
        }
        if m.focal_mm > 0.0 {
            exif.set(TAG_FOCAL_LENGTH, Value::Rational(vec![tenths(m.focal_mm)]));
        }
        if let Some((when, offset)) = m.captured_at.and_then(|t| capture_time(t + opts.clock_offset_s)) {
            exif.set(TAG_DATE_TIME_ORIGINAL, Value::Ascii(when.clone()));
            exif.set(TAG_DATE_TIME_DIGITIZED, Value::Ascii(when));
            exif.set(TAG_OFFSET_TIME_ORIGINAL, Value::Ascii(offset));
        }
    }
    (ifd0, exif)
}

/// Khối EXIF cho đoạn APP1 của JPEG (cấu trúc TIFF, `jpeg-encoder` tự thêm `Exif\0\0`).
///
/// Nguồn JPEG giữ nguyên EXIF gốc khi `opts.camera` bật; tắt thì dựng khối mới không có thông tin
/// chụp. Trả `None` nếu khối gốc vượt giới hạn một đoạn APP1 (65 528 byte, thường do MakerNote
/// lớn): ảnh vẫn xuất, chỉ thiếu EXIF.
pub(crate) fn jpeg_exif(source: &SourceMetadata, opts: &MetadataOptions, width: u32, height: u32) -> Option<Vec<u8>> {
    const MAX_EXIF: usize = 65_528;
    let block = match source {
        SourceMetadata::Exif(blob) if opts.camera => blob.clone(),
        SourceMetadata::Raw(m) if opts.camera => exif_block(Some(m), opts, width, height),
        _ => exif_block(None, opts, width, height),
    };
    (block.len() <= MAX_EXIF).then_some(block)
}

/// Khối EXIF dựng mới: header TIFF + IFD0 + IFD EXIF.
fn exif_block(camera: Option<&RawMetadata>, opts: &MetadataOptions, width: u32, height: u32) -> Vec<u8> {
    let (mut ifd0, exif) = build_ifds(camera, opts, width, height);
    ifd0.set(TAG_EXIF_IFD, Value::Long(vec![0]));
    let exif_at = 8 + ifd0.byte_len() as u32;
    ifd0.set(TAG_EXIF_IFD, Value::Long(vec![exif_at]));

    let mut out = Vec::with_capacity(exif_at as usize + exif.byte_len());
    tiff_header(&mut out);
    ifd0.write(0, &mut out);
    exif.write(0, &mut out);
    out
}

/// Bỏ tiền tố `Exif\0\0` (nếu có) khỏi đoạn EXIF đọc từ JPEG nguồn; `None` nếu không phải TIFF.
pub(crate) fn normalize_source_exif(mut blob: Vec<u8>) -> Option<Vec<u8>> {
    if blob.starts_with(b"Exif\0\0") {
        blob.drain(..6);
    }
    (blob.starts_with(b"II*\0") || blob.starts_with(b"MM\0*")).then_some(blob)
}

/// Thoát ký tự đặc biệt XML.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Gói XMP (UTF-8) với tác giả, bản quyền và phần mềm; `None` nếu cả ba đều rỗng.
pub(crate) fn xmp_packet(opts: &MetadataOptions) -> Option<Vec<u8>> {
    let (artist, rights, tool) = (opts.artist.trim(), opts.copyright.trim(), opts.software.trim());
    if artist.is_empty() && rights.is_empty() && tool.is_empty() {
        return None;
    }
    let mut body = String::new();
    if !tool.is_empty() {
        body += &format!("   <xmp:CreatorTool>{}</xmp:CreatorTool>\n", xml_escape(tool));
    }
    if !artist.is_empty() {
        body += &format!(
            "   <dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n",
            xml_escape(artist)
        );
    }
    if !rights.is_empty() {
        body += &format!(
            "   <dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:rights>\n",
            xml_escape(rights)
        );
    }
    let packet = format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n \
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
         <rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\n{body}  </rdf:Description>\n \
         </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
    );
    Some(packet.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_raw::Orientation;

    fn sample_raw() -> RawMetadata {
        RawMetadata {
            make: "Sony".into(),
            model: "ILCE-7M4".into(),
            lens: "FE 35mm F1.4 GM".into(),
            width: 7008,
            height: 4672,
            orientation: Orientation::Rotate90Cw,
            iso: 400.0,
            shutter_s: 1.0 / 250.0,
            aperture: 1.8,
            focal_mm: 35.0,
            captured_at: Some(1_766_000_000),
            body_serial: String::new(),
        }
    }

    #[test]
    fn exposure_fractions() {
        assert_eq!(exposure_rational(1.0 / 250.0), (1, 250));
        assert_eq!(exposure_rational(1.0 / 8000.0), (1, 8000));
        assert_eq!(exposure_rational(2.5), (25, 10));
        assert_eq!(exposure_rational(0.3), (300_000, 1_000_000));
        assert_eq!(tenths(1.8), (18, 10));
    }

    #[test]
    fn capture_time_round_trips_local_clock() {
        let t = Local
            .with_ymd_and_hms(2026, 6, 15, 14, 30, 5)
            .earliest()
            .expect("giờ hợp lệ");
        let (when, offset) = capture_time(t.timestamp()).expect("đổi được");
        assert_eq!(when, "2026:06:15 14:30:05");
        assert!(offset.starts_with('+') || offset.starts_with('-'));
    }

    /// Giờ chụp trong ảnh xuất là giờ đã chỉnh; độ lệch không lọt vào profile đã lưu.
    #[test]
    fn clock_offset_shifts_exported_time() {
        let opts = MetadataOptions {
            clock_offset_s: 330,
            ..MetadataOptions::default()
        };
        let block = jpeg_exif(&SourceMetadata::Raw(sample_raw()), &opts, 100, 50).expect("exif");
        let count = |unix: i64| {
            let when = capture_time(unix).expect("đổi được").0;
            block.windows(when.len()).filter(|w| *w == when.as_bytes()).count()
        };
        assert_eq!((count(1_766_000_330), count(1_766_000_000)), (2, 0));
        assert!(!serde_json::to_string(&opts).expect("json").contains("330"));
    }

    #[test]
    fn camera_off_drops_shooting_info_but_keeps_author() {
        let opts = MetadataOptions {
            camera: false,
            artist: "Nguyễn Văn A".into(),
            ..MetadataOptions::default()
        };
        let block = jpeg_exif(&SourceMetadata::Raw(sample_raw()), &opts, 100, 50).expect("exif");
        let has = |needle: &[u8]| block.windows(needle.len()).any(|w| w == needle);
        assert!(!has(b"ILCE-7M4") && !has(b"FE 35mm"));
        assert!(has("Nguyễn Văn A".as_bytes()));
    }

    #[test]
    fn source_exif_passthrough_and_normalize() {
        let blob = normalize_source_exif(b"Exif\0\0II*\0\x08\0\0\0".to_vec()).expect("TIFF");
        assert!(blob.starts_with(b"II*\0"));
        assert!(normalize_source_exif(b"garbage".to_vec()).is_none());
        let opts = MetadataOptions::default();
        assert_eq!(jpeg_exif(&SourceMetadata::Exif(blob.clone()), &opts, 1, 1), Some(blob));
        assert!(jpeg_exif(&SourceMetadata::Exif(vec![0; 70_000]), &opts, 1, 1).is_none());
    }

    #[test]
    fn xmp_escapes_and_skips_when_empty() {
        assert!(xmp_packet(&MetadataOptions::default()).is_none());
        let opts = MetadataOptions {
            copyright: "© 2026 A & B <studio>".into(),
            ..MetadataOptions::default()
        };
        let xmp = String::from_utf8(xmp_packet(&opts).expect("xmp")).expect("utf-8");
        assert!(xmp.contains("© 2026 A &amp; B &lt;studio&gt;"));
        assert!(!xmp.contains("dc:creator"));
    }
}
