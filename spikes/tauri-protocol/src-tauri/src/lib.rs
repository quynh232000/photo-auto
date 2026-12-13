//! Spike D2: move RGBA f16 images from the Rust core to a WebGL2 texture.
//!
//! Three transports are compared, all serving the same bytes:
//! - `pa://…/mem/<key>`  — async custom-protocol handler, image held in memory
//!   (the "warm cache" case in 03-planning, zero-copy on the Rust side);
//! - `pa://…/disk/<key>` — same handler, but every request re-reads a cache file
//!   (realistic: the f16 working image lives in the project cache on disk);
//! - `invoke("get_image")` returning `tauri::ipc::Response` (raw binary IPC);
//! - `http://127.0.0.1:<port>/<token>/<key>` — loopback HTTP server (Chromium network stack);
//! - WebView2 SharedBuffer (Windows only): `sb-cached` posts a buffer filled once
//!   (a cache slot the decoder would write into), `sb-copy` allocates + copies per request.
//!
//! The page runs the benchmark, then calls `save_results`, which writes the report.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use half::f16;
use rayon::prelude::*;
use serde::Serialize;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, State};

#[derive(Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Format {
    F16,
    U8,
}

#[derive(Clone, Serialize)]
struct ImageMeta {
    key: String,
    width: u32,
    height: u32,
    format: Format,
    bytes: usize,
    checksum: u32,
}

struct Image {
    meta: ImageMeta,
    /// Leaked on purpose: lives for the whole process, lets the protocol
    /// handler answer with `Cow::Borrowed` (no copy of 35 MB per request).
    data: &'static [u8],
    disk_path: PathBuf,
}

struct Images(HashMap<String, Image>);

#[derive(Clone, Serialize)]
struct Config {
    auto: bool,
    iterations: u32,
    label: String,
    /// WebGL powerPreference: default | high-performance | low-power
    gpu: String,
    images: Vec<ImageMeta>,
    transports: Option<Transports>,
}

#[derive(Clone, Serialize)]
struct Transports {
    http_port: u16,
    http_token: String,
    shared_buffer: bool,
}

struct Settings {
    config: Config,
    out_dir: PathBuf,
}

/// FNV-1a over little-endian u32 words; mirrored in `src/bench.ts`.
fn checksum(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for w in bytes.chunks_exact(4) {
        h ^= u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Synthetic scene-linear content: HDR horizontal ramp (0..4), hue bands
/// vertically and a fine checker so a broken stride or byte order is visible.
fn pixel(x: u32, y: u32, w: u32, h: u32) -> [f32; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let lum = 4.0 * u * u;
    let hue = v * 6.0;
    let band = |o: f32| {
        let d = ((hue - o).rem_euclid(6.0) - 3.0).abs();
        (d - 1.0).clamp(0.0, 1.0)
    };
    let check = if ((x / 32) + (y / 32)) % 2 == 0 { 1.0 } else { 0.85 };
    [
        lum * band(0.0) * check,
        lum * band(2.0) * check,
        lum * band(4.0) * check,
        1.0,
    ]
}

fn make_image(w: u32, h: u32, format: Format) -> Vec<u8> {
    let bpp = match format {
        Format::F16 => 8,
        Format::U8 => 4,
    };
    let row = w as usize * bpp;
    let mut out = vec![0u8; row * h as usize];
    out.par_chunks_mut(row).enumerate().for_each(|(y, line)| {
        for x in 0..w {
            let p = pixel(x, y as u32, w, h);
            let o = x as usize * bpp;
            match format {
                Format::F16 => {
                    for c in 0..4 {
                        let b = f16::from_f32(p[c]).to_le_bytes();
                        line[o + 2 * c] = b[0];
                        line[o + 2 * c + 1] = b[1];
                    }
                }
                Format::U8 => {
                    for c in 0..4 {
                        let s = if c == 3 { p[c] } else { (p[c] / 4.0).powf(1.0 / 2.2) };
                        line[o + c] = (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    }
                }
            }
        }
    });
    out
}

fn build_images(cache_dir: &std::path::Path) -> Images {
    std::fs::create_dir_all(cache_dir).expect("create cache dir");
    let specs = [
        ("w2560_f16", 2560, 1707, Format::F16),
        ("w2560_u8", 2560, 1707, Format::U8),
        ("w1280_f16", 1280, 853, Format::F16),
        ("tile512_f16", 512, 512, Format::F16),
    ];
    let mut map = HashMap::new();
    for (key, w, h, format) in specs {
        let data = make_image(w, h, format);
        let disk_path = cache_dir.join(format!("{key}.bin"));
        let fresh = std::fs::metadata(&disk_path).map(|m| m.len() as usize).ok() != Some(data.len());
        if fresh {
            std::fs::write(&disk_path, &data).expect("write cache file");
        }
        let meta = ImageMeta {
            key: key.to_string(),
            width: w,
            height: h,
            format,
            bytes: data.len(),
            checksum: checksum(&data),
        };
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        map.insert(key.to_string(), Image { meta, data, disk_path });
    }
    Images(map)
}

fn not_found(msg: &str) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Cow::Owned(msg.as_bytes().to_vec()))
        .unwrap()
}

/// `/<mem|disk>/<key>` → image bytes. Runs on a blocking thread, never the UI thread.
fn serve(images: &Images, req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().trim_start_matches('/');
    let Some((source, key)) = path.split_once('/') else {
        return not_found("bad path");
    };
    let Some(img) = images.0.get(key) else {
        return not_found("unknown key");
    };
    let body: Cow<'static, [u8]> = match source {
        "mem" => Cow::Borrowed(img.data),
        "disk" => match std::fs::read(&img.disk_path) {
            Ok(v) => Cow::Owned(v),
            Err(e) => return not_found(&e.to_string()),
        },
        _ => return not_found("unknown source"),
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .unwrap()
}

#[tauri::command]
fn get_config(settings: State<'_, Settings>) -> Config {
    settings.config.clone()
}

/// Raw-binary IPC path, for comparison with the custom protocol.
#[tauri::command]
fn get_image(images: State<'_, Arc<Images>>, key: String) -> Result<tauri::ipc::Response, String> {
    let img = images.0.get(&key).ok_or("unknown key")?;
    Ok(tauri::ipc::Response::new(img.data.to_vec()))
}

#[tauri::command]
fn save_results(
    app: AppHandle,
    settings: State<'_, Settings>,
    markdown: String,
    json: String,
) -> Result<String, String> {
    let s = &settings;
    std::fs::create_dir_all(&s.out_dir).map_err(|e| e.to_string())?;
    let base = s.out_dir.join(format!("tauri-protocol-{}", s.config.label));
    let md = base.with_extension("md");
    std::fs::write(&md, markdown).map_err(|e| e.to_string())?;
    std::fs::write(base.with_extension("json"), json).map_err(|e| e.to_string())?;
    if s.config.auto {
        app.exit(0);
    }
    Ok(md.display().to_string())
}

/// Loopback HTTP server: path `/<token>/<key>`, token guards against other local processes.
fn start_http(images: Arc<Images>) -> (u16, String) {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let token = format!("{:016x}", h.finish());
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").expect("bind loopback"));
    let port = server.server_addr().to_ip().expect("ip addr").port();
    for _ in 0..4 {
        let (server, images, token) = (server.clone(), images.clone(), token.clone());
        std::thread::spawn(move || {
            for req in server.incoming_requests() {
                let path = req.url().trim_start_matches('/').to_string();
                let hit = path
                    .split_once('/')
                    .filter(|(t, _)| *t == token)
                    .and_then(|(_, key)| images.0.get(key));
                let cors = tiny_http::Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap();
                let _ = match hit {
                    Some(img) => req.respond(tiny_http::Response::new(
                        tiny_http::StatusCode(200),
                        vec![
                            cors,
                            tiny_http::Header::from_bytes("Content-Type", "application/octet-stream").unwrap(),
                            tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap(),
                        ],
                        std::io::Cursor::new(img.data),
                        Some(img.data.len()),
                        None,
                    )),
                    None => req.respond(tiny_http::Response::from_string("no").with_status_code(404).with_header(cors)),
                };
            }
        });
    }
    (port, token)
}

#[cfg(windows)]
mod shared {
    //! WebView2 SharedBuffer: Rust and the renderer map the same memory, no IPC copy.
    use std::collections::HashMap;
    use std::sync::Mutex;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows_core::{HSTRING, Interface, PCWSTR};

    /// Buffers kept alive per key (only touched on the UI thread inside `with_webview`).
    pub struct Pool(pub Mutex<HashMap<String, SendBuf>>);
    pub struct SendBuf(pub ICoreWebView2SharedBuffer);
    // SAFETY: only created and used on the WebView2 UI thread (with_webview runs there).
    unsafe impl Send for SendBuf {}

    pub fn post(
        pw: &tauri::webview::PlatformWebview,
        pool: &Pool,
        key: &str,
        data: &'static [u8],
        reuse: bool,
    ) -> windows_core::Result<()> {
        unsafe {
            let core17: ICoreWebView2_17 = pw.controller().CoreWebView2()?.cast()?;
            let make = || -> windows_core::Result<ICoreWebView2SharedBuffer> {
                let env12: ICoreWebView2Environment12 = pw.environment().cast()?;
                let buf = env12.CreateSharedBuffer(data.len() as u64)?;
                let mut p = std::ptr::null_mut();
                buf.Buffer(&mut p)?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                Ok(buf)
            };
            let buf = if reuse {
                let mut map = pool.0.lock().unwrap();
                if let Some(b) = map.get(key) {
                    b.0.clone()
                } else {
                    let b = make()?;
                    map.insert(key.to_string(), SendBuf(b.clone()));
                    b
                }
            } else {
                make()?
            };
            let json = HSTRING::from(format!("{{\"key\":\"{key}\"}}"));
            core17.PostSharedBufferToScript(
                &buf,
                COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
                PCWSTR(json.as_ptr()),
            )
        }
    }
}

/// Ask Rust to post the image as a SharedBuffer; JS receives it via `sharedbufferreceived`.
#[tauri::command]
fn post_shared(
    webview: tauri::Webview,
    images: State<'_, Arc<Images>>,
    key: String,
    reuse: bool,
) -> Result<(), String> {
    let img = images.0.get(&key).ok_or("unknown key")?;
    let data = img.data;
    #[cfg(windows)]
    {
        let app = webview.app_handle().clone();
        webview
            .with_webview(move |pw| {
                let pool = app.state::<shared::Pool>();
                if let Err(e) = shared::post(&pw, &pool, &key, data, reuse) {
                    eprintln!("post_shared {key}: {e}");
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (webview, data, reuse);
        Err("SharedBuffer is WebView2-only".into())
    }
}

fn parse_args() -> Settings {
    let mut auto = false;
    let mut iterations = 20;
    let mut label = "local".to_string();
    let mut gpu = "default".to_string();
    let mut out_dir = PathBuf::from("results");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--auto" => auto = true,
            "--iterations" => iterations = args.next().and_then(|v| v.parse().ok()).unwrap_or(20),
            "--label" => label = args.next().unwrap_or(label),
            "--gpu" => gpu = args.next().unwrap_or(gpu),
            "--out" => out_dir = args.next().map(PathBuf::from).unwrap_or(out_dir),
            _ => {}
        }
    }
    Settings {
        config: Config { auto, iterations, label, gpu, images: vec![], transports: None },
        out_dir,
    }
}

pub fn run() {
    let mut settings = parse_args();
    let cache_dir = std::env::var_os("PA_D2_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("pa-spike-d2"));
    let images = Arc::new(build_images(&cache_dir));
    let mut metas: Vec<ImageMeta> = images.0.values().map(|i| i.meta.clone()).collect();
    metas.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.key.cmp(&b.key)));
    settings.config.images = metas;
    let (http_port, http_token) = start_http(images.clone());
    settings.config.transports = Some(Transports {
        http_port,
        http_token,
        shared_buffer: cfg!(windows),
    });

    let for_protocol = images.clone();
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.manage(shared::Pool(Default::default()));
    builder
        .register_asynchronous_uri_scheme_protocol("pa", move |_ctx, request, responder| {
            let images = for_protocol.clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(serve(&images, &request));
            });
        })
        .manage(images)
        .manage(settings)
        .setup(|app| {
            // Keep the window in front so the WebView is not throttled while measuring.
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_config, get_image, post_shared, save_results])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
