//! Bộ dựng IFD của cấu trúc TIFF (little-endian), dùng chung cho khối EXIF trong JPEG
//! ([`crate::metadata`]) và file TIFF 16-bit ([`crate::tiff`]).
//!
//! Một IFD gồm: số mục (2 byte), bảng mục 12 byte mỗi mục (sắp tăng dần theo tag), offset IFD kế
//! (4 byte), rồi vùng dữ liệu cho các giá trị dài hơn 4 byte. Mọi offset tính từ đầu header TIFF
//! (`II*\0`), và luôn chẵn theo yêu cầu của TIFF 6.0.

/// Một giá trị của mục IFD.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    /// Byte tuỳ ý (kiểu BYTE = 1), vd. gói XMP trong TIFF (tag 700).
    Byte(Vec<u8>),
    /// Chuỗi (kiểu ASCII = 2), tự thêm NUL. Ghi nguyên byte UTF-8: chuẩn EXIF chỉ cho ASCII 7-bit,
    /// nhưng exiftool, Lightroom, Photoshop đều đọc UTF-8; bản Unicode chuẩn nằm ở XMP.
    Ascii(String),
    /// Mảng `u16` (kiểu SHORT = 3).
    Short(Vec<u16>),
    /// Mảng `u32` (kiểu LONG = 4).
    Long(Vec<u32>),
    /// Mảng phân số tử/mẫu `u32` (kiểu RATIONAL = 5).
    Rational(Vec<(u32, u32)>),
    /// Byte tuỳ ý (kiểu UNDEFINED = 7), vd. `ExifVersion`, profile ICC.
    Undefined(Vec<u8>),
}

impl Value {
    /// Mã kiểu TIFF và số phần tử.
    fn type_and_count(&self) -> (u16, u32) {
        match self {
            Self::Byte(v) => (1, v.len() as u32),
            Self::Ascii(s) => (2, s.len() as u32 + 1),
            Self::Short(v) => (3, v.len() as u32),
            Self::Long(v) => (4, v.len() as u32),
            Self::Rational(v) => (5, v.len() as u32),
            Self::Undefined(v) => (7, v.len() as u32),
        }
    }

    /// Số byte của giá trị (chưa đệm).
    fn byte_len(&self) -> usize {
        match self {
            Self::Byte(v) | Self::Undefined(v) => v.len(),
            Self::Ascii(s) => s.len() + 1,
            Self::Short(v) => v.len() * 2,
            Self::Long(v) => v.len() * 4,
            Self::Rational(v) => v.len() * 8,
        }
    }

    /// Ghi giá trị (little-endian) vào `out`.
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Ascii(s) => {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
            Self::Short(v) => v.iter().for_each(|x| out.extend_from_slice(&x.to_le_bytes())),
            Self::Long(v) => v.iter().for_each(|x| out.extend_from_slice(&x.to_le_bytes())),
            Self::Rational(v) => v.iter().for_each(|(n, d)| {
                out.extend_from_slice(&n.to_le_bytes());
                out.extend_from_slice(&d.to_le_bytes());
            }),
            Self::Byte(v) | Self::Undefined(v) => out.extend_from_slice(v),
        }
    }
}

/// Một IFD đang dựng. Thứ tự thêm không quan trọng: khi ghi, các mục được sắp theo tag.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ifd {
    entries: Vec<(u16, Value)>,
}

impl Ifd {
    /// IFD rỗng.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Đặt giá trị cho `tag` (thay giá trị cũ nếu đã có).
    pub(crate) fn set(&mut self, tag: u16, value: Value) {
        match self.entries.iter_mut().find(|(t, _)| *t == tag) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((tag, value)),
        }
    }

    /// Đặt chuỗi nếu không rỗng (sau khi bỏ khoảng trắng hai đầu).
    pub(crate) fn set_text(&mut self, tag: u16, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.set(tag, Value::Ascii(text.to_string()));
        }
    }

    /// Tổng số byte IFD chiếm khi ghi (bảng mục + vùng dữ liệu đã đệm chẵn). Không đổi khi chỉ
    /// thay giá trị của một mục bằng giá trị cùng độ dài, nên dùng được để tính offset trước.
    pub(crate) fn byte_len(&self) -> usize {
        let data: usize = self
            .entries
            .iter()
            .map(|(_, v)| v.byte_len())
            .filter(|&n| n > 4)
            .map(|n| n + (n & 1))
            .sum();
        2 + 12 * self.entries.len() + 4 + data
    }

    /// Ghi IFD vào cuối `out`. `out.len()` phải đúng bằng offset `at` của IFD (tính từ đầu
    /// header TIFF); `next` là offset IFD kế (0 = hết).
    pub(crate) fn write(&self, next: u32, out: &mut Vec<u8>) {
        let at = out.len();
        debug_assert!(at.is_multiple_of(2), "offset IFD phải chẵn");
        let mut entries: Vec<&(u16, Value)> = self.entries.iter().collect();
        entries.sort_by_key(|(tag, _)| *tag);

        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut data_at = at + 2 + 12 * entries.len() + 4;
        let mut data = Vec::new();
        for (tag, value) in &entries {
            let (kind, count) = value.type_and_count();
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            let len = value.byte_len();
            if len <= 4 {
                let start = out.len();
                value.write(out);
                out.resize(start + 4, 0);
            } else {
                out.extend_from_slice(&(data_at as u32).to_le_bytes());
                value.write(&mut data);
                if len & 1 == 1 {
                    data.push(0);
                }
                data_at += len + (len & 1);
            }
        }
        out.extend_from_slice(&next.to_le_bytes());
        out.extend_from_slice(&data);
        debug_assert_eq!(out.len() - at, self.byte_len());
    }
}

/// Header TIFF little-endian với IFD đầu tiên ngay sau header (offset 8).
pub(crate) fn tiff_header(out: &mut Vec<u8>) {
    out.extend_from_slice(b"II*\0");
    out.extend_from_slice(&8u32.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_sorted_entries_inline_and_out_of_line() {
        let mut ifd = Ifd::new();
        ifd.set(0x0110, Value::Ascii("Model X".into())); // 8 byte → vùng dữ liệu
        ifd.set(0x0112, Value::Short(vec![1])); // nằm trong mục
        ifd.set(0x010F, Value::Ascii("Abc".into())); // đúng 4 byte → nằm trong mục
        ifd.set(0x0112, Value::Short(vec![6])); // thay giá trị cũ
        let mut out = Vec::new();
        tiff_header(&mut out);
        ifd.write(0, &mut out);

        assert_eq!(out.len(), 8 + ifd.byte_len());
        assert_eq!(u16::from_le_bytes([out[8], out[9]]), 3);
        let entry = |i: usize| &out[10 + 12 * i..22 + 12 * i];
        assert_eq!(entry(0)[..2], 0x010Fu16.to_le_bytes());
        assert_eq!(&entry(0)[8..12], b"Abc\0");
        assert_eq!(entry(1)[..2], 0x0110u16.to_le_bytes());
        let off = u32::from_le_bytes(entry(1)[8..12].try_into().expect("4 byte")) as usize;
        assert_eq!(&out[off..off + 8], b"Model X\0");
        assert_eq!(entry(2)[8..10], 6u16.to_le_bytes());
    }

    #[test]
    fn pads_odd_data_to_even_offsets() {
        let mut ifd = Ifd::new();
        ifd.set(1, Value::Undefined(vec![1; 5]));
        ifd.set(2, Value::Undefined(vec![2; 6]));
        let mut out = Vec::new();
        tiff_header(&mut out);
        ifd.write(0, &mut out);
        let off2 = u32::from_le_bytes(out[10 + 12 + 8..10 + 12 + 12].try_into().expect("4 byte"));
        assert_eq!(off2 % 2, 0);
        assert_eq!(out[off2 as usize], 2);
    }
}
