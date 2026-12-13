//! Minimal safe wrapper over the LibRaw C API (thread-safe `raw_r` build).
//! One `Raw` per thread; never share a handle between threads.

use crate::ffi::*;
use std::ffi::CStr;
use std::path::Path;

pub struct Raw(*mut libraw_data_t);

// A handle is only ever used by the thread that owns it.
unsafe impl Send for Raw {}

impl Drop for Raw {
    fn drop(&mut self) {
        unsafe { libraw_close(self.0) }
    }
}

pub fn version() -> String {
    unsafe { CStr::from_ptr(libraw_version()).to_string_lossy().into_owned() }
}

pub fn camera_count() -> i32 {
    unsafe { libraw_cameraCount() }
}

fn err(code: i32) -> String {
    unsafe { CStr::from_ptr(libraw_strerror(code)).to_string_lossy().into_owned() }
}

fn c_chars(buf: &[std::os::raw::c_char]) -> String {
    unsafe { CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string() }
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub make: String,
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub flip: i32,
    pub iso: f32,
    pub shutter: f32,
    pub aperture: f32,
    pub timestamp: i64,
}

#[derive(Clone, Debug)]
pub struct ThumbItem {
    pub width: u16,
    pub height: u16,
    pub length: u32,
}

impl Raw {
    /// Opens a RAW file. On Windows uses the UTF-16 API: the ANSI `char*` API
    /// fails on paths with Vietnamese diacritics (confirmed 2026-12-13).
    pub fn open(path: &Path) -> Result<Self, String> {
        let p = unsafe { libraw_init(0) };
        if p.is_null() {
            return Err("libraw_init failed".into());
        }
        let raw = Raw(p);

        #[cfg(windows)]
        let r = {
            use std::os::windows::ffi::OsStrExt;
            let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe { libraw_open_wfile(p, w.as_ptr()) }
        };
        #[cfg(not(windows))]
        let r = {
            use std::os::unix::ffi::OsStrExt;
            let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
            unsafe { libraw_open_file(p, c.as_ptr()) }
        };

        if r != 0 {
            return Err(err(r));
        }
        Ok(raw)
    }

    pub fn info(&self) -> Info {
        unsafe {
            let d = &*self.0;
            Info {
                make: c_chars(&d.idata.make),
                model: c_chars(&d.idata.model),
                width: d.sizes.width as u32,
                height: d.sizes.height as u32,
                flip: d.sizes.flip,
                iso: d.other.iso_speed,
                shutter: d.other.shutter,
                aperture: d.other.aperture,
                timestamp: d.other.timestamp as i64,
            }
        }
    }

    /// All embedded previews/thumbnails the file declares (LibRaw >= 0.21).
    pub fn thumb_list(&self) -> Vec<ThumbItem> {
        unsafe {
            let l = &(*self.0).thumbs_list;
            let n = (l.thumbcount.max(0) as usize).min(l.thumblist.len());
            l.thumblist[..n]
                .iter()
                .map(|t| ThumbItem { width: t.twidth, height: t.theight, length: t.tlength })
                .collect()
        }
    }

    /// Unpacks the smallest embedded preview whose long edge is >= `min_edge`
    /// (falls back to the default one). Returns (index, width, height, bytes).
    pub fn unpack_thumb_at_least(&mut self, min_edge: u16) -> Result<(i32, u16, u16, &[u8]), String> {
        let list = self.thumb_list();
        let best = list
            .iter()
            .enumerate()
            .filter(|(_, t)| t.width.max(t.height) >= min_edge)
            .min_by_key(|(_, t)| t.width as u32 * t.height as u32)
            .map(|(i, _)| i as i32);
        unsafe {
            let r = match best {
                Some(i) => libraw_unpack_thumb_ex(self.0, i),
                None => libraw_unpack_thumb(self.0),
            };
            if r != 0 {
                return Err(err(r));
            }
            let t = &(*self.0).thumbnail;
            if t.thumb.is_null() || t.tlength == 0 {
                return Err("empty thumbnail".into());
            }
            let bytes = std::slice::from_raw_parts(t.thumb as *const u8, t.tlength as usize);
            Ok((best.unwrap_or(-1), t.twidth, t.theight, bytes))
        }
    }

    /// Unpacks the default (largest) embedded thumbnail and returns its bytes.
    pub fn unpack_thumb(&mut self) -> Result<(u16, u16, &[u8]), String> {
        unsafe {
            let r = libraw_unpack_thumb(self.0);
            if r != 0 {
                return Err(err(r));
            }
            let t = &(*self.0).thumbnail;
            if t.thumb.is_null() || t.tlength == 0 {
                return Err("empty thumbnail".into());
            }
            let bytes = std::slice::from_raw_parts(t.thumb as *const u8, t.tlength as usize);
            Ok((t.twidth, t.theight, bytes))
        }
    }

    /// Full demosaic pipeline (`unpack` + `dcraw_process`), 16-bit output.
    /// Returns output dimensions. Pixel data is discarded: this spike only times it.
    /// `quality` = LibRaw `user_qual` (-1 default/AHD, 0 linear, 1 VNG, 2 PPG, 3 AHD, 4 DCB, 11 DHT, 12 AAHD).
    /// Returns (unpack_ms, process_ms, (width, height)).
    /// `minimal_post`: turn off LibRaw post-processing we would do ourselves in `pa-color`
    /// (camera→sRGB matrix, gamma, auto-brightness) to approximate "unpack + demosaic only".
    pub fn decode_timed(
        &mut self,
        half_size: bool,
        quality: i32,
        minimal_post: bool,
    ) -> Result<(f64, f64, (u32, u32)), String> {
        use std::time::Instant;
        unsafe {
            let p = self.0;
            (*p).params.half_size = half_size as _;
            (*p).params.use_camera_wb = 1;
            (*p).params.output_bps = 16;
            (*p).params.user_qual = quality;
            if minimal_post {
                (*p).params.output_color = 0; // raw camera color, skip convert_to_rgb matrix
                (*p).params.no_auto_bright = 1;
                (*p).params.gamm[0] = 1.0; // linear output
                (*p).params.gamm[1] = 1.0;
            }
            let t = Instant::now();
            let r = libraw_unpack(p);
            if r != 0 {
                return Err(format!("unpack: {}", err(r)));
            }
            let unpack_ms = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let r = libraw_dcraw_process(p);
            if r != 0 {
                return Err(format!("dcraw_process: {}", err(r)));
            }
            let process_ms = t.elapsed().as_secs_f64() * 1000.0;
            Ok((unpack_ms, process_ms, ((*p).sizes.iwidth as u32, (*p).sizes.iheight as u32)))
        }
    }

    pub fn decode(&mut self, half_size: bool) -> Result<(u32, u32), String> {
        unsafe {
            let p = self.0;
            (*p).params.half_size = half_size as _;
            (*p).params.use_camera_wb = 1;
            (*p).params.output_bps = 16;
            let r = libraw_unpack(p);
            if r != 0 {
                return Err(format!("unpack: {}", err(r)));
            }
            let r = libraw_dcraw_process(p);
            if r != 0 {
                return Err(format!("dcraw_process: {}", err(r)));
            }
            let mut e = 0;
            let img = libraw_dcraw_make_mem_image(p, &mut e);
            if img.is_null() {
                return Err(format!("make_mem_image: {}", err(e)));
            }
            let dims = ((*img).width as u32, (*img).height as u32);
            libraw_dcraw_clear_mem(img);
            Ok(dims)
        }
    }
}
