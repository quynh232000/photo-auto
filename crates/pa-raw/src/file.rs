//! `RawFile`: lớp bọc an toàn quanh một handle LibRaw (bản thread-safe `raw_r`).
//!
//! Một `RawFile` thuộc về đúng một luồng tại một thời điểm (`Send`, không `Sync`). Muốn giải
//! mã song song thì mở nhiều `RawFile`, mỗi luồng một cái (ADR-12: xuất chạy 2–3 ảnh cùng lúc).
//! Chỉ gọi `libraw_unpack`, không bao giờ gọi `dcraw_process` (ADR-12).

use crate::cfa::{CfaImage, CfaPattern, Channel};
use crate::error::{RawError, Result};
use crate::ffi;
use crate::integrity::missing_bytes;
use crate::metadata::{CameraColor, Orientation, RawMetadata, normalize_mul};
use rayon::prelude::*;
use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::Path;

/// Thông tin một ảnh nhúng mà file khai báo (chưa giải nén).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewInfo {
    /// Vị trí trong danh sách ảnh nhúng của LibRaw.
    pub index: usize,
    /// Chiều rộng khai báo (px); có thể là 0 nếu file không ghi.
    pub width: u32,
    /// Chiều cao khai báo (px); có thể là 0.
    pub height: u32,
    /// Ảnh nhúng là JPEG (chỉ loại này dùng được trực tiếp).
    pub is_jpeg: bool,
    /// Kích thước dữ liệu (byte).
    pub bytes: u32,
}

impl PreviewInfo {
    /// Cạnh dài (px).
    pub fn long_edge(&self) -> u32 {
        self.width.max(self.height)
    }
}

/// Ảnh nhúng JPEG đã lấy ra khỏi file RAW.
#[derive(Debug, Clone)]
pub struct EmbeddedPreview {
    /// Chiều rộng khai báo (px; nên đọc lại từ header JPEG khi giải mã).
    pub width: u32,
    /// Chiều cao khai báo (px).
    pub height: u32,
    /// Dữ liệu file JPEG nguyên vẹn.
    pub jpeg: Vec<u8>,
}

/// Chọn ảnh nhúng cho cạnh dài tối thiểu `min_edge` (05 §1), chỉ xét JPEG:
/// 1. JPEG **nhỏ nhất** có cạnh dài đã biết ≥ `min_edge`;
/// 2. nếu không có: JPEG không ghi kích thước (0×0, vd. ảnh full-size của Canon CR3), lấy cái
///    nặng nhất vì thường là ảnh lớn nhất;
/// 3. nếu vẫn không có: JPEG lớn nhất.
///
/// Trả `None` nếu không có JPEG nào.
pub fn pick_preview(list: &[PreviewInfo], min_edge: u32) -> Option<&PreviewInfo> {
    let jpegs = || list.iter().filter(|p| p.is_jpeg);
    jpegs()
        .filter(|p| p.long_edge() >= min_edge)
        .min_by_key(|p| p.long_edge())
        .or_else(|| jpegs().filter(|p| p.long_edge() == 0).max_by_key(|p| p.bytes))
        .or_else(|| jpegs().max_by_key(|p| p.long_edge()))
}

/// Một file RAW đang mở.
pub struct RawFile {
    /// Handle LibRaw; khác NULL suốt vòng đời, đóng trong `Drop`.
    handle: *mut ffi::libraw_data_t,
    /// Số byte còn thiếu ở cuối file (xem `integrity`).
    missing: u64,
}

// SAFETY: handle `raw_r` không dùng trạng thái toàn cục; chỉ cấm dùng đồng thời từ nhiều
// luồng (không `Sync`), chuyển giữa các luồng thì an toàn.
unsafe impl Send for RawFile {}

impl Drop for RawFile {
    fn drop(&mut self) {
        // SAFETY: handle hợp lệ và chỉ được đóng một lần.
        unsafe { ffi::libraw_close(self.handle) }
    }
}

/// Phiên bản LibRaw đang liên kết (vd. `0.22.0-Release`).
pub fn libraw_version() -> String {
    // SAFETY: trả về chuỗi tĩnh kết thúc bằng NUL.
    unsafe { CStr::from_ptr(ffi::libraw_version()).to_string_lossy().into_owned() }
}

/// Thông điệp lỗi của LibRaw cho mã `code`.
fn strerror(code: i32) -> String {
    // SAFETY: libraw_strerror luôn trả chuỗi tĩnh.
    unsafe {
        CStr::from_ptr(ffi::libraw_strerror(code))
            .to_string_lossy()
            .into_owned()
    }
}

/// Đọc mảng `char` kết thúc NUL của LibRaw thành `String` đã cắt khoảng trắng.
fn c_text(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

impl RawFile {
    /// Mở và nhận dạng một file RAW (đọc header, chưa giải nén dữ liệu ảnh).
    ///
    /// Trên Windows luôn dùng API UTF-16 `libraw_open_wfile`: API `char*` lỗi với đường dẫn
    /// có dấu tiếng Việt. File được mở chỉ đọc; file gốc không bao giờ bị ghi.
    ///
    /// # Errors
    /// [`RawError::Init`] khi hết bộ nhớ; [`RawError::Open`] khi file không đọc được hoặc
    /// LibRaw không nhận dạng được máy ảnh.
    pub fn open(path: &Path) -> Result<Self> {
        // SAFETY: libraw_init không có tiền điều kiện; kiểm tra NULL ngay sau đó.
        let handle = unsafe { ffi::libraw_init(0) };
        if handle.is_null() {
            return Err(RawError::Init);
        }
        let mut file = Self { handle, missing: 0 };

        #[cfg(windows)]
        let code = {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: `wide` kết thúc NUL và sống tới hết lời gọi.
            unsafe { ffi::libraw_open_wfile(handle, wide.as_ptr()) }
        };
        #[cfg(not(windows))]
        let code = {
            use std::os::unix::ffi::OsStrExt;
            let c = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| RawError::Open {
                path: path.to_path_buf(),
                message: "path contains NUL".into(),
            })?;
            // SAFETY: `c` kết thúc NUL và sống tới hết lời gọi.
            unsafe { ffi::libraw_open_file(handle, c.as_ptr()) }
        };

        if code != 0 {
            return Err(RawError::Open {
                path: path.to_path_buf(),
                message: strerror(code),
            });
        }
        // Không đọc được để kiểm tra thì coi như đủ: LibRaw vừa mở được chính file này.
        file.missing = missing_bytes(path).unwrap_or(0);
        Ok(file)
    }

    /// Số byte còn thiếu ở cuối file; 0 khi file đủ hoặc khi định dạng không kiểm được. Khác 0 thì
    /// metadata và ảnh nhúng thường vẫn đọc được, còn [`Self::unpack`] trả [`RawError::Truncated`].
    pub fn missing_bytes(&self) -> u64 {
        self.missing
    }

    /// Dữ liệu LibRaw (chỉ đọc).
    fn data(&self) -> &ffi::libraw_data_t {
        // SAFETY: handle khác NULL suốt vòng đời của `self`.
        unsafe { &*self.handle }
    }

    /// Máy ảnh, ống kính, thông số chụp, kích thước và hướng ảnh. Không tốn I/O thêm.
    pub fn metadata(&self) -> RawMetadata {
        let d = self.data();
        // time_t rộng khác nhau theo nền tảng: ép kiểu tường minh.
        #[allow(clippy::unnecessary_cast)]
        let ts = d.other.timestamp as i64;
        RawMetadata {
            make: c_text(&d.idata.make),
            model: c_text(&d.idata.model),
            body_serial: [&d.shootinginfo.BodySerial, &d.shootinginfo.InternalBodySerial]
                .into_iter()
                .map(|s| c_text(s))
                .find(|s| !s.is_empty())
                .unwrap_or_default(),
            lens: c_text(&d.lens.Lens),
            width: d.sizes.width as u32,
            height: d.sizes.height as u32,
            orientation: Orientation::from_libraw_flip(d.sizes.flip),
            iso: d.other.iso_speed,
            shutter_s: d.other.shutter,
            aperture: d.other.aperture,
            focal_mm: d.other.focal_len,
            captured_at: (ts > 0).then_some(ts),
        }
    }

    /// Hệ số WB và ma trận màu của máy cho file này.
    pub fn camera_color(&self) -> CameraColor {
        let c = &self.data().color;
        let daylight = normalize_mul(c.pre_mul).unwrap_or([1.0; 3]);
        let mut cam_to_srgb = [[0f32; 3]; 3];
        for (i, row) in cam_to_srgb.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = c.rgb_cam[i][j];
            }
        }
        CameraColor {
            as_shot_wb: normalize_mul(c.cam_mul).unwrap_or(daylight),
            daylight_wb: daylight,
            cam_to_srgb,
        }
    }

    /// Danh sách ảnh nhúng mà file khai báo (LibRaw ≥ 0.21, `thumbs_list`).
    pub fn previews(&self) -> Vec<PreviewInfo> {
        let list = &self.data().thumbs_list;
        let n = (list.thumbcount.max(0) as usize).min(list.thumblist.len());
        let jpeg = ffi::LibRaw_internal_thumbnail_formats_LIBRAW_INTERNAL_THUMBNAIL_JPEG;
        list.thumblist[..n]
            .iter()
            .enumerate()
            .map(|(index, t)| PreviewInfo {
                index,
                width: u32::from(t.twidth),
                height: u32::from(t.theight),
                is_jpeg: t.tformat == jpeg,
                bytes: t.tlength,
            })
            .collect()
    }

    /// Lấy ảnh nhúng JPEG phù hợp cho cạnh dài tối thiểu `min_edge` (xem [`pick_preview`]).
    ///
    /// Nhanh (chỉ đọc một đoạn file, ~1 ms theo spike D1). Nếu file không có danh sách ảnh
    /// nhúng thì lấy ảnh nhúng mặc định của LibRaw.
    ///
    /// # Errors
    /// [`RawError::NoPreview`] khi không có JPEG nhúng; [`RawError::Preview`] khi LibRaw lỗi.
    pub fn preview(&mut self, min_edge: u32) -> Result<EmbeddedPreview> {
        let list = self.previews();
        let code = match pick_preview(&list, min_edge) {
            // SAFETY: index nằm trong `thumbcount`.
            Some(p) => unsafe { ffi::libraw_unpack_thumb_ex(self.handle, p.index as i32) },
            None if list.is_empty() => unsafe { ffi::libraw_unpack_thumb(self.handle) },
            None => return Err(RawError::NoPreview),
        };
        if code != 0 {
            return Err(RawError::Preview(strerror(code)));
        }
        let t = &self.data().thumbnail;
        if t.tformat != ffi::LibRaw_thumbnail_formats_LIBRAW_THUMBNAIL_JPEG || t.thumb.is_null() || t.tlength == 0 {
            return Err(RawError::NoPreview);
        }
        // SAFETY: LibRaw cấp `tlength` byte tại `thumb`, sống tới lần unpack_thumb kế tiếp;
        // ta chép ra ngay.
        let jpeg = unsafe { std::slice::from_raw_parts(t.thumb as *const u8, t.tlength as usize) }.to_vec();
        Ok(EmbeddedPreview {
            width: u32::from(t.twidth),
            height: u32::from(t.theight),
            jpeg,
        })
    }

    /// Giải nén dữ liệu cảm biến (`libraw_unpack`) và trả mặt phẳng CFA đã chuẩn hoá.
    ///
    /// Trừ black level theo từng vị trí (gồm cả mẫu `cblack` lặp), chia cho (white − black),
    /// cắt giá trị âm về 0. Chuẩn hoá chạy song song theo hàng (rayon). `unpack` của LibRaw
    /// với NEF/CR2 nén là đơn luồng, ~1–1,2 s (spike D1b): gọi từ job nền.
    ///
    /// # Errors
    /// [`RawError::Truncated`] khi file bị cụt; [`RawError::Unpack`] khi file hỏng;
    /// [`RawError::NotCfa`] khi file không phải CFA một kênh (sRAW, DNG tuyến tính, Foveon).
    pub fn unpack(&mut self) -> Result<CfaImage> {
        if self.missing > 0 {
            return Err(RawError::Truncated { missing: self.missing });
        }
        // SAFETY: handle hợp lệ.
        let code = unsafe { ffi::libraw_unpack(self.handle) };
        if code != 0 {
            return Err(RawError::Unpack(strerror(code)));
        }
        let rd = &self.data().rawdata;
        if rd.raw_image.is_null() {
            return Err(RawError::NotCfa("no raw_image".into()));
        }
        let pattern = match rd.iparams.filters {
            0 => return Err(RawError::NotCfa("filters = 0".into())),
            9 => CfaPattern::XTrans(self.pattern::<6>()),
            f if f >= 1000 => CfaPattern::Bayer(self.pattern::<2>()),
            f => return Err(RawError::NotCfa(format!("unsupported filters = {f}"))),
        };
        let black = self.black_levels();
        let white = rd.color.maximum as f32;

        let s = &rd.sizes;
        let pitch = s.raw_pitch as usize / 2;
        let (width, height) = (s.width as usize, s.height as usize);
        let (top, left) = (s.top_margin as usize, s.left_margin as usize);
        // SAFETY: LibRaw cấp `raw_pitch × raw_height` byte cho `raw_image`; vùng hữu ích
        // (top/left + width/height) nằm trong đó.
        let raw = unsafe { std::slice::from_raw_parts(rd.raw_image, pitch * s.raw_height as usize) };

        let mut data = vec![0f32; width * height];
        data.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
            let src = &raw[(y + top) * pitch + left..][..width];
            let brow = &black[y % 6];
            for (x, (dst, &v)) in row.iter_mut().zip(src).enumerate() {
                let b = brow[x % 6];
                *dst = ((f32::from(v) - b) / (white - b)).max(0.0);
            }
        });
        Ok(CfaImage {
            width,
            height,
            data,
            pattern,
        })
    }

    /// Mẫu kênh màu N×N tại góc vùng hữu ích (`libraw_COLOR`; G2 của Bayer gộp vào G).
    fn pattern<const N: usize>(&self) -> [[Channel; N]; N] {
        let mut p = [[Channel::G; N]; N];
        for (y, row) in p.iter_mut().enumerate() {
            for (x, c) in row.iter_mut().enumerate() {
                // SAFETY: handle hợp lệ; toạ độ nhỏ, nằm trong ảnh.
                *c = match unsafe { ffi::libraw_COLOR(self.handle, y as i32, x as i32) } {
                    0 => Channel::R,
                    2 => Channel::B,
                    _ => Channel::G,
                };
            }
        }
        p
    }

    /// Black level 6×6 theo vị trí: `black` chung + `cblack[kênh]` + mẫu `cblack[6..]` lặp.
    fn black_levels(&self) -> [[f32; 6]; 6] {
        let c = &self.data().color;
        let (rows, cols) = (c.cblack[4] as usize, c.cblack[5] as usize);
        let mut out = [[0f32; 6]; 6];
        for (y, row) in out.iter_mut().enumerate() {
            for (x, b) in row.iter_mut().enumerate() {
                // SAFETY: handle hợp lệ.
                let ch = unsafe { ffi::libraw_COLOR(self.handle, y as i32, x as i32) }.clamp(0, 3) as usize;
                let mut v = c.black as f32 + c.cblack[ch] as f32;
                if rows > 0 && cols > 0 {
                    v += c.cblack[6 + (y % rows) * cols + (x % cols)] as f32;
                }
                *b = v;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(index: usize, w: u32, h: u32, is_jpeg: bool) -> PreviewInfo {
        PreviewInfo {
            index,
            width: w,
            height: h,
            is_jpeg,
            bytes: w * h / 10,
        }
    }

    #[test]
    fn prefers_unknown_size_over_too_small() {
        // Canon EOS R5: ảnh full-size khai báo 0×0.
        let mut full = item(2, 0, 0, true);
        full.bytes = 3_000_000;
        let list = [item(0, 160, 120, true), item(1, 1620, 1080, true), full];
        assert_eq!(pick_preview(&list, 1024).unwrap().index, 1);
        assert_eq!(pick_preview(&list, 2048).unwrap().index, 2);
    }

    #[test]
    fn picks_smallest_large_enough_jpeg() {
        let list = [
            item(0, 160, 120, true),
            item(1, 1616, 1080, true),
            item(2, 6000, 4000, true),
        ];
        assert_eq!(pick_preview(&list, 1024).unwrap().index, 1);
        assert_eq!(pick_preview(&list, 2048).unwrap().index, 2);
    }

    #[test]
    fn falls_back_to_largest_and_skips_non_jpeg() {
        let list = [
            item(0, 160, 120, true),
            item(1, 8000, 6000, false),
            item(2, 1620, 1080, true),
        ];
        assert_eq!(pick_preview(&list, 4000).unwrap().index, 2);
        assert!(pick_preview(&[item(0, 8000, 6000, false)], 100).is_none());
    }
}
