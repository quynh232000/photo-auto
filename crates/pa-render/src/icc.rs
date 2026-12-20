//! Profile ICC sRGB (IEC 61966-2.1) nhúng vào file xuất (05 §2 bước 12, ADR-05).
//!
//! Đầu ra của `pa-color` là sRGB chuẩn: primaries Rec.709, điểm trắng D65, OETF sRGB piecewise.
//! Profile được **sinh trong code** thay vì nhúng một file `.icc` có sẵn: không phụ thuộc license
//! của bên thứ ba, và nội dung kiểm được bằng test.
//!
//! Chọn ICC **v2.1** (`mntr`, ma trận + TRC) thay vì v4: mọi trình xem, phần mềm in và dịch vụ
//! web đều đọc được v2, còn đường cong tham số (`para`) của v4 thì một số phần mềm cũ bỏ qua.
//! Cấu trúc (~2,6 KB): `desc`, `cprt`, `wtpt` (D50), `rXYZ/gXYZ/bXYZ` (primaries đã thích nghi
//! Bradford sang D50, cùng giá trị LittleCMS dùng cho sRGB), `rTRC/gTRC/bTRC` dùng chung một bảng
//! `curv` 1024 điểm của hàm EOTF sRGB.

use std::sync::OnceLock;

/// Số điểm của bảng TRC: nội suy tuyến tính giữa các điểm lệch < 1e-4 so với hàm sRGB, đủ cho
/// cả TIFF 16-bit.
const TRC_POINTS: usize = 1024;

/// Primaries sRGB trong PCS (XYZ D50, thích nghi Bradford), theo thứ tự R, G, B.
const COLORANTS: [[f64; 3]; 3] = [
    [0.436_066, 0.222_488, 0.013_916],
    [0.385_147, 0.716_873, 0.097_076],
    [0.143_066, 0.060_608, 0.714_096],
];

/// Điểm trắng PCS D50 (ICC).
const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

/// Profile sRGB v2 đã mã hoá (sinh một lần, dùng chung cho mọi ảnh xuất).
pub(crate) fn srgb_profile() -> &'static [u8] {
    static PROFILE: OnceLock<Vec<u8>> = OnceLock::new();
    PROFILE.get_or_init(build_srgb_v2)
}

/// Số thực sang `s15Fixed16Number` big-endian.
fn s15f16(v: f64) -> [u8; 4] {
    ((v * 65536.0).round() as i32).to_be_bytes()
}

/// Kiểu `XYZType`.
fn xyz_tag(xyz: [f64; 3]) -> Vec<u8> {
    let mut t = b"XYZ \0\0\0\0".to_vec();
    xyz.iter().for_each(|&v| t.extend_from_slice(&s15f16(v)));
    t
}

/// Kiểu `textDescriptionType` của ICC v2 (ASCII, phần Unicode và ScriptCode để trống).
fn desc_tag(text: &str) -> Vec<u8> {
    let mut t = b"desc\0\0\0\0".to_vec();
    t.extend_from_slice(&(text.len() as u32 + 1).to_be_bytes());
    t.extend_from_slice(text.as_bytes());
    t.push(0);
    t.extend_from_slice(&[0; 4 + 4 + 2 + 1 + 67]);
    t
}

/// Kiểu `textType`.
fn text_tag(text: &str) -> Vec<u8> {
    let mut t = b"text\0\0\0\0".to_vec();
    t.extend_from_slice(text.as_bytes());
    t.push(0);
    t
}

/// Kiểu `curveType`: bảng EOTF sRGB (mã → tuyến tính) `TRC_POINTS` điểm.
fn srgb_curve_tag() -> Vec<u8> {
    let mut t = b"curv\0\0\0\0".to_vec();
    t.extend_from_slice(&(TRC_POINTS as u32).to_be_bytes());
    for i in 0..TRC_POINTS {
        let v = i as f64 / (TRC_POINTS - 1) as f64;
        let lin = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        t.extend_from_slice(&((lin * 65535.0).round() as u16).to_be_bytes());
    }
    t
}

/// Dựng toàn bộ profile: header 128 byte, bảng tag, rồi dữ liệu tag căn 4 byte. Tag có cùng nội
/// dung (ba TRC) trỏ chung một vùng dữ liệu, như ICC cho phép.
fn build_srgb_v2() -> Vec<u8> {
    let curve = srgb_curve_tag();
    // (chữ ký tag, chỉ số dữ liệu)
    let data: Vec<Vec<u8>> = vec![
        desc_tag("sRGB IEC61966-2.1"),
        text_tag("Public Domain"),
        xyz_tag(D50),
        xyz_tag(COLORANTS[0]),
        xyz_tag(COLORANTS[1]),
        xyz_tag(COLORANTS[2]),
        curve,
    ];
    let tags: [(&[u8; 4], usize); 9] = [
        (b"desc", 0),
        (b"cprt", 1),
        (b"wtpt", 2),
        (b"rXYZ", 3),
        (b"gXYZ", 4),
        (b"bXYZ", 5),
        (b"rTRC", 6),
        (b"gTRC", 6),
        (b"bTRC", 6),
    ];

    let table_end = 128 + 4 + 12 * tags.len();
    let mut offsets = Vec::with_capacity(data.len());
    let mut at = table_end;
    for d in &data {
        offsets.push(at);
        at += d.len().next_multiple_of(4);
    }
    let size = at;

    let mut p = Vec::with_capacity(size);
    p.extend_from_slice(&(size as u32).to_be_bytes());
    p.extend_from_slice(&[0; 4]); // CMM
    p.extend_from_slice(&0x0210_0000u32.to_be_bytes()); // phiên bản 2.1
    p.extend_from_slice(b"mntr");
    p.extend_from_slice(b"RGB ");
    p.extend_from_slice(b"XYZ ");
    for v in [2026u16, 12, 19, 0, 0, 0] {
        p.extend_from_slice(&v.to_be_bytes()); // ngày tạo cố định: profile tất định
    }
    p.extend_from_slice(b"acsp");
    p.extend_from_slice(&[0; 4 + 4 + 4 + 4 + 8 + 4]); // platform, flags, hãng, model, thuộc tính, intent
    D50.iter().for_each(|&v| p.extend_from_slice(&s15f16(v)));
    p.extend_from_slice(&[0; 4 + 16 + 28]); // creator, profile ID (v2: 0), dự phòng
    debug_assert_eq!(p.len(), 128);

    p.extend_from_slice(&(tags.len() as u32).to_be_bytes());
    for (sig, idx) in tags {
        p.extend_from_slice(sig);
        p.extend_from_slice(&(offsets[idx] as u32).to_be_bytes());
        p.extend_from_slice(&(data[idx].len() as u32).to_be_bytes());
    }
    for d in &data {
        p.extend_from_slice(d);
        p.resize(p.len().next_multiple_of(4), 0);
    }
    debug_assert_eq!(p.len(), size);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use moxcms::{ColorProfile, Layout, TransformOptions};

    #[test]
    fn profile_parses_with_srgb_colorimetry() {
        let bytes = srgb_profile();
        assert_eq!(
            u32::from_be_bytes(bytes[..4].try_into().expect("4 byte")) as usize,
            bytes.len()
        );
        assert_eq!(&bytes[36..40], b"acsp");

        let ours = ColorProfile::new_from_slice(bytes).expect("moxcms đọc được profile");
        let reference = ColorProfile::new_srgb();
        for (a, b) in [
            (ours.red_colorant, reference.red_colorant),
            (ours.green_colorant, reference.green_colorant),
            (ours.blue_colorant, reference.blue_colorant),
        ] {
            assert!(
                (a.x - b.x).abs() < 5e-4 && (a.y - b.y).abs() < 5e-4 && (a.z - b.z).abs() < 5e-4,
                "primaries lệch: {a:?} vs {b:?}"
            );
        }
    }

    /// Chuyển từ profile của ta sang sRGB chuẩn (của `moxcms`) phải là phép đồng nhất.
    #[test]
    fn transform_to_reference_srgb_is_identity() {
        let ours = ColorProfile::new_from_slice(srgb_profile()).expect("parse");
        let reference = ColorProfile::new_srgb();
        let xf = ours
            .create_transform_8bit(Layout::Rgb, &reference, Layout::Rgb, TransformOptions::default())
            .expect("transform");
        let src: Vec<u8> = (0..=255u8)
            .step_by(5)
            .flat_map(|v| [v, v, v, v, 255 - v, v / 2, 255 - v / 3, v / 4, v])
            .collect();
        let mut dst = vec![0u8; src.len()];
        xf.transform(&src, &mut dst).expect("chạy transform");
        let worst = src.iter().zip(&dst).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        assert!(worst <= 1, "lệch tối đa {worst} mức 8-bit");
    }
}
