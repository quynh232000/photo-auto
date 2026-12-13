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

#[derive(Clone, Copy, Debug)]
pub struct ColorInfo {
    pub cam_mul: [f32; 4],
    pub pre_mul: [f32; 4],
    /// camera RGB (white-balanced) → linear sRGB
    pub rgb_cam: [[f32; 3]; 3],
}

impl ColorInfo {
    /// As-shot multipliers normalized to G = 1 (falls back to pre_mul).
    pub fn wb(&self) -> [f32; 3] {
        let m = if self.cam_mul[0] > 0.0 && self.cam_mul[1] > 0.0 { self.cam_mul } else { self.pre_mul };
        if m[1] <= 0.0 {
            return [1.0; 3];
        }
        [m[0] / m[1], 1.0, m[2] / m[1]]
    }
}

/// Run a LibRaw demosaic on a synthetic RGGB mosaic (16-bit, black 0, white 65535).
/// No WB, no color matrix, linear gamma: output stays in the input's space.
/// Returns interleaved 16-bit RGB, `w`×`h`.
pub fn libraw_demosaic_buffer(mosaic: &mut [u16], w: u16, h: u16, quality: i32) -> Result<Vec<u16>, String> {
    unsafe {
        let p = libraw_init(0);
        if p.is_null() {
            return Err("libraw_init".into());
        }
        let guard = Raw(p); // closes on drop
        let r = libraw_open_bayer(
            p,
            mosaic.as_mut_ptr() as *mut u8,
            (mosaic.len() * 2) as u32,
            w,
            h,
            0,
            0,
            0,
            0,
            0,
            0x94, // LIBRAW_OPENBAYER_RGGB (C++-only enum, not in the C bindings)
            0,
            0,
            0,
        );
        if r != 0 {
            return Err(format!("open_bayer: {}", err(r)));
        }
        let pr = &mut (*p).params;
        pr.user_qual = quality;
        pr.output_color = 0;
        pr.output_bps = 16;
        pr.no_auto_bright = 1;
        pr.gamm[0] = 1.0;
        pr.gamm[1] = 1.0;
        pr.use_camera_wb = 0;
        pr.use_auto_wb = 0;
        pr.user_mul = [1.0, 1.0, 1.0, 1.0];
        pr.highlight = 0;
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
        let im = &*img;
        let out = if im.bits == 16 && im.colors == 3 && im.width == w && im.height == h {
            let n = w as usize * h as usize * 3;
            Ok(std::slice::from_raw_parts(im.data.as_ptr() as *const u16, n).to_vec())
        } else {
            Err(format!("unexpected output {}x{} bits {} colors {}", im.width, im.height, im.bits, im.colors))
        };
        libraw_dcraw_clear_mem(img);
        drop(guard);
        out
    }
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

    /// `libraw_unpack` only, then expose the visible CFA as a normalized f32 plane.
    /// Returns (plane, unpack_ms, plane_ms). Errors for non-CFA data (sRAW, linear DNG…).
    pub fn unpack_plane(&mut self) -> Result<(crate::demosaic::Plane, f64, f64), String> {
        use crate::demosaic::{Cfa, make_plane};
        use std::time::Instant;
        unsafe {
            let p = self.0;
            let t = Instant::now();
            let r = libraw_unpack(p);
            if r != 0 {
                return Err(format!("unpack: {}", err(r)));
            }
            let unpack_ms = t.elapsed().as_secs_f64() * 1000.0;

            let rd = &(*p).rawdata;
            if rd.raw_image.is_null() {
                return Err("no single-channel CFA data (raw_image is null)".into());
            }
            let s = &rd.sizes;
            let filters = rd.iparams.filters;
            let cfa = match filters {
                0 => return Err("not a CFA sensor (filters = 0)".into()),
                9 => Cfa::XTrans,
                f if f >= 1000 => Cfa::Bayer,
                f => return Err(format!("unsupported CFA (filters = {f})")),
            };
            let mut pattern = [[0u8; 6]; 6];
            let mut black = [[0f32; 6]; 6];
            let c = &rd.color;
            let (cb4, cb5) = (c.cblack[4] as usize, c.cblack[5] as usize);
            for y in 0..6 {
                for x in 0..6 {
                    let col4 = libraw_COLOR(p, y as i32, x as i32);
                    pattern[y][x] = if col4 == 3 { 1 } else { col4.clamp(0, 2) as u8 };
                    let mut b = c.black as f32 + c.cblack[col4.clamp(0, 3) as usize] as f32;
                    if cb4 > 0 && cb5 > 0 {
                        b += c.cblack[6 + (y % cb4) * cb5 + (x % cb5)] as f32;
                    }
                    black[y][x] = b;
                }
            }
            let white = c.maximum as f32;
            let pitch = s.raw_pitch as usize / 2;
            let (w, h) = (s.width as usize, s.height as usize);
            let (top, left) = (s.top_margin as usize, s.left_margin as usize);
            let raw = std::slice::from_raw_parts(rd.raw_image, pitch * s.raw_height as usize);

            let t = Instant::now();
            let plane = make_plane(raw, pitch, top, left, w, h, &|y, x| black[y % 6][x % 6], white, pattern, cfa);
            Ok((plane, unpack_ms, t.elapsed().as_secs_f64() * 1000.0))
        }
    }

    /// As-shot white balance and camera→linear-sRGB matrix (valid after `open`).
    pub fn color(&self) -> ColorInfo {
        unsafe {
            let c = &(*self.0).color;
            let mut rgb_cam = [[0f32; 3]; 3];
            for (i, row) in rgb_cam.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    *v = c.rgb_cam[i][j];
                }
            }
            ColorInfo { cam_mul: c.cam_mul, pre_mul: c.pre_mul, rgb_cam }
        }
    }

    /// Bytes of the largest embedded preview (the default one).
    pub fn largest_thumb(&mut self) -> Result<Vec<u8>, String> {
        self.unpack_thumb().map(|(_, _, b)| b.to_vec())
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
