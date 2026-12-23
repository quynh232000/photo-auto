//! Kênh truyền khung ảnh lớn (`FrameTransport`, ADR-09) qua HTTP loopback có token phiên.
//!
//! Phục vụ trực tiếp mảng byte `RGBA16F` của `WorkingImage` cho WebGL2 từ `127.0.0.1:<port>`
//! (tránh nút cổ chai ~80 MB/s của `pa://` và `invoke` trên WebView2). Giữ tối đa 4 khung
//! gần nhất trong RAM (LRU) để chuyển qua lại giữa các ảnh gần như tức thì.
//!
//! | Đường dẫn | Nội dung | Lấy từ |
//! |---|---|---|
//! | `/frame/<photo_id>` | ảnh làm việc `RGBA16F` | RAM |
//! | `/mask/<photo_id>` | mask Highlights / Shadows của ảnh đó, `RG32F` (05-pipeline-spec §2, bước 4) | RAM |
//! | `/proxy/<file_hash>` | ảnh đo 512 px `RGB9E5` ([`crate::proxy`]) | đĩa |
//! | `/proxy-mask/<file_hash>` | mask của ảnh đo, `RG32F` | dựng lúc hỏi |
//!
//! Mọi phản hồi có `X-Frame-Width` và `X-Frame-Height` (số cột, số hàng).

use crate::develop::WorkingFrame;
use crate::proxy::{self, Proxy};
use pa_color::{ToneMask, luminance_row};
use serde::Serialize;
use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Số khung ảnh làm việc giữ tối đa trong RAM cùng lúc (~140 MB ở 45 MP).
const MAX_CACHED_FRAMES: usize = 4;

/// Một ảnh đang được phục vụ: khung ảnh làm việc và mask của nó, ở dạng byte gửi thẳng.
struct Served {
    frame: WorkingFrame,
    mask_width: u32,
    mask_height: u32,
    mask_rg32f: Vec<u8>,
}

/// Kích thước và URL (kèm token phiên) của một mảng dữ liệu trên [`FrameServer`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayLink {
    /// Số cột.
    pub width: u32,
    /// Số hàng.
    pub height: u32,
    /// URL HTTP loopback để `fetch`.
    pub url: String,
}

/// Hai mảng dữ liệu của một ảnh mà UI cần tải để vẽ.
#[derive(Debug, Clone)]
pub struct FrameLinks {
    /// Ảnh làm việc `RGBA16F`.
    pub frame: ArrayLink,
    /// Mask Highlights / Shadows `RG32F`.
    pub mask: ArrayLink,
}

/// URL ảnh đo của một ảnh và mask của nó. Mask chỉ cần tải khi recipe có Highlights hoặc Shadows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyLinks {
    /// Ảnh đo `RGB9E5`.
    pub proxy_url: String,
    /// Mask Highlights / Shadows `RG32F`.
    pub proxy_mask_url: String,
}

/// Dữ liệu phục vụ: khung ảnh trong RAM và thư mục ảnh đo của dự án đang mở.
#[derive(Default)]
struct Store {
    frames: FrameCache,
    proxies: Option<PathBuf>,
}

/// Bộ đệm LRU nhỏ trong RAM.
#[derive(Default)]
struct FrameCache {
    entries: VecDeque<(i64, Arc<Served>)>,
}

impl FrameCache {
    fn insert(&mut self, photo_id: i64, frame: Arc<Served>) {
        if let Some(pos) = self.entries.iter().position(|(id, _)| *id == photo_id) {
            self.entries.remove(pos);
        }
        if self.entries.len() >= MAX_CACHED_FRAMES {
            self.entries.pop_front();
        }
        self.entries.push_back((photo_id, frame));
    }

    fn get(&self, photo_id: i64) -> Option<Arc<Served>> {
        self.entries
            .iter()
            .rev()
            .find(|(id, _)| *id == photo_id)
            .map(|(_, f)| Arc::clone(f))
    }
}

/// Máy chủ HTTP loopback tối giản phục vụ khung ảnh cho UI.
#[derive(Clone)]
pub struct FrameServer {
    port: u16,
    token: String,
    store: Arc<RwLock<Store>>,
}

/// Sinh token ngẫu nhiên 128-bit dạng hex cho phiên chạy hiện tại.
fn generate_session_token() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let s1 = RandomState::new();
    let mut h1 = s1.build_hasher();
    h1.write_u128(now);
    let s2 = RandomState::new();
    let mut h2 = s2.build_hasher();
    h2.write_u64(h1.finish());
    format!("{:016x}{:016x}", h1.finish(), h2.finish())
}

impl FrameServer {
    /// Khởi động máy chủ trên `127.0.0.1:0` (cổng ngẫu nhiên) và trả handle dùng chung.
    pub async fn start() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Không mở được cổng FrameServer: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = generate_session_token();
        let store = Arc::new(RwLock::new(Store::default()));

        let srv_token = token.clone();
        let srv_store = Arc::clone(&store);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tok = srv_token.clone();
                let s = Arc::clone(&srv_store);
                tokio::spawn(async move {
                    let _ = handle_connection(stream, &tok, &s).await;
                });
            }
        });

        Ok(Self { port, token, store })
    }

    /// Đưa khung ảnh và mask của nó vào cache RAM, trả kích thước cùng URL tải.
    pub fn put(&self, photo_id: i64, frame: WorkingFrame, mask: &ToneMask) -> FrameLinks {
        let served = Served {
            frame,
            mask_width: mask.width as u32,
            mask_height: mask.height as u32,
            mask_rg32f: mask.to_le_bytes(),
        };
        let links = self.links_for(photo_id, &served);
        if let Ok(mut guard) = self.store.write() {
            guard.frames.insert(photo_id, Arc::new(served));
        }
        links
    }

    /// Kích thước và URL của ảnh `photo_id` nếu đã có trong RAM.
    pub fn links(&self, photo_id: i64) -> Option<FrameLinks> {
        let served = self.store.read().ok()?.frames.get(photo_id)?;
        Some(self.links_for(photo_id, &served))
    }

    /// URL ảnh đo của file có băm `file_hash`, đọc từ thư mục `dir` của dự án đang mở. Không kiểm tra
    /// file có tồn tại hay không: chưa có thì URL trả 404.
    pub fn proxy_links(&self, dir: &Path, file_hash: &str) -> ProxyLinks {
        let current = self.store.read().is_ok_and(|s| s.proxies.as_deref() == Some(dir));
        if !current && let Ok(mut guard) = self.store.write() {
            guard.proxies = Some(dir.to_path_buf());
        }
        ProxyLinks {
            proxy_url: self.url("proxy", file_hash),
            proxy_mask_url: self.url("proxy-mask", file_hash),
        }
    }

    /// Bỏ mọi dữ liệu của dự án (khi đóng hoặc đổi dự án).
    pub fn clear(&self) {
        if let Ok(mut guard) = self.store.write() {
            *guard = Store::default();
        }
    }

    fn url(&self, kind: &str, id: impl std::fmt::Display) -> String {
        format!("http://127.0.0.1:{}/{kind}/{id}?token={}", self.port, self.token)
    }

    fn links_for(&self, photo_id: i64, served: &Served) -> FrameLinks {
        let link = |kind: &str, width: u32, height: u32| ArrayLink {
            width,
            height,
            url: self.url(kind, photo_id),
        };
        FrameLinks {
            frame: link("frame", served.frame.width, served.frame.height),
            mask: link("mask", served.mask_width, served.mask_height),
        }
    }
}

/// Mảng dữ liệu trả cho một yêu cầu.
enum Payload {
    /// Khung ảnh làm việc trong RAM.
    Frame(Arc<Served>),
    /// Mask của khung ảnh trong RAM.
    Mask(Arc<Served>),
    /// Dữ liệu vừa đọc hoặc vừa dựng.
    Owned { width: u32, height: u32, bytes: Vec<u8> },
}

impl Payload {
    /// `(số cột, số hàng, dữ liệu)`.
    fn parts(&self) -> (u32, u32, &[u8]) {
        match self {
            Self::Frame(s) => (s.frame.width, s.frame.height, &s.frame.rgba_f16),
            Self::Mask(s) => (s.mask_width, s.mask_height, &s.mask_rg32f),
            Self::Owned { width, height, bytes } => (*width, *height, bytes),
        }
    }
}

/// Lý do không phục vụ được một đường dẫn.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// Đường dẫn không đúng dạng.
    BadPath,
    /// Chưa có dữ liệu.
    NotFound,
}

/// Tìm dữ liệu cho đường dẫn `/<loại>/<id>`.
async fn find(path: &str, store: &RwLock<Store>) -> Result<Payload, Refusal> {
    let (kind, id) = path
        .strip_prefix('/')
        .and_then(|p| p.split_once('/'))
        .ok_or(Refusal::BadPath)?;
    match kind {
        "frame" | "mask" => {
            let photo_id: i64 = id.parse().map_err(|_| Refusal::BadPath)?;
            let served = store.read().ok().and_then(|s| s.frames.get(photo_id));
            let served = served.ok_or(Refusal::NotFound)?;
            Ok(if kind == "mask" {
                Payload::Mask(served)
            } else {
                Payload::Frame(served)
            })
        }
        "proxy" | "proxy-mask" => {
            // Chỉ nhận chuỗi hex: `id` thành tên file, không được phép chứa `..` hay dấu phân cách.
            if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Refusal::BadPath);
            }
            let dir = store.read().ok().and_then(|s| s.proxies.clone());
            let file = proxy::path(&dir.ok_or(Refusal::NotFound)?, id);
            let mask = kind == "proxy-mask";
            tokio::task::spawn_blocking(move || load_proxy(&file, mask))
                .await
                .ok()
                .flatten()
                .ok_or(Refusal::NotFound)
        }
        _ => Err(Refusal::BadPath),
    }
}

/// Đọc ảnh đo, hoặc dựng mask Highlights / Shadows từ nó (~10 ms). `None` khi chưa có ảnh đo.
fn load_proxy(file: &Path, mask: bool) -> Option<Payload> {
    let proxy = Proxy::read(file)?;
    if !mask {
        return Some(Payload::Owned {
            width: proxy.width,
            height: proxy.height,
            bytes: proxy.rgb9e5,
        });
    }
    let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    let (pixels, width) = (proxy.unpack(), proxy.width as usize);
    let mask = ToneMask::build(width, proxy.height as usize, |x, y| {
        let [r, g, b] = pixels[y * width + x];
        luma[0] * r + luma[1] * g + luma[2] * b
    });
    Some(Payload::Owned {
        width: mask.width as u32,
        height: mask.height as u32,
        bytes: mask.to_le_bytes(),
    })
}

/// Xử lý một kết nối HTTP/1.1 đến `FrameServer`.
async fn handle_connection(mut stream: TcpStream, expected_token: &str, store: &RwLock<Store>) -> std::io::Result<()> {
    let mut buf = [0u8; 2048];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\n\
                    Access-Control-Allow-Origin: *\r\n\
                    Access-Control-Allow-Methods: GET, OPTIONS\r\n\
                    Connection: close\r\n\r\n";
        stream.write_all(resp.as_bytes()).await?;
        return Ok(());
    }

    if method != "GET" {
        return write_error(&mut stream, "405 Method Not Allowed", "method not allowed").await;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token_ok = query
        .split('&')
        .any(|kv| kv.strip_prefix("token=").is_some_and(|t| t == expected_token));
    if !token_ok {
        return write_error(&mut stream, "403 Forbidden", "invalid token").await;
    }

    let payload = match find(path, store).await {
        Ok(p) => p,
        Err(Refusal::BadPath) => return write_error(&mut stream, "400 Bad Request", "invalid path").await,
        Err(Refusal::NotFound) => return write_error(&mut stream, "404 Not Found", "not ready").await,
    };
    let (width, height, body) = payload.parts();

    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Expose-Headers: X-Frame-Width, X-Frame-Height\r\n\
         X-Frame-Width: {width}\r\n\
         X-Frame-Height: {height}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        body.len(),
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}

async fn write_error(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_render::LinearImage;

    /// Tải một URL, trả `(dòng trạng thái, rộng, cao, dữ liệu)`.
    async fn get(url: &str) -> (String, u32, u32, Vec<u8>) {
        let rest = url.strip_prefix("http://").expect("http");
        let (host, target) = rest.split_at(rest.find('/').expect("đường dẫn"));
        let mut stream = TcpStream::connect(host).await.expect("kết nối");
        let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("gửi");
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).await.expect("nhận");
        let split = reply.windows(4).position(|w| w == b"\r\n\r\n").expect("hết phần đầu");
        let head = String::from_utf8_lossy(&reply[..split]).into_owned();
        let field = |name: &str| {
            let line = head.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(": "));
            line.and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let status = head.lines().next().unwrap_or_default().to_string();
        (
            status,
            field("X-Frame-Width"),
            field("X-Frame-Height"),
            reply[split + 4..].to_vec(),
        )
    }

    fn proxy() -> Proxy {
        Proxy::pack(&LinearImage {
            width: 6,
            height: 4,
            rgb: (0..24).map(|i| [i as f32 * 0.05; 3]).collect(),
        })
    }

    #[tokio::test]
    async fn serves_proxies_and_masks_from_the_project_cache() {
        let dir = tempfile::tempdir().expect("tempdir");
        let server = FrameServer::start().await.expect("máy chủ");
        let links = server.proxy_links(dir.path(), "00ab12");
        assert!(get(&links.proxy_url).await.0.contains("404"), "chưa đo");

        proxy().write(&proxy::path(dir.path(), "00ab12")).expect("ghi");
        let (status, w, h, bytes) = get(&links.proxy_url).await;
        assert!(status.contains("200"));
        assert_eq!((w, h, bytes), (6, 4, proxy().rgb9e5));
        let (_, w, h, bytes) = get(&links.proxy_mask_url).await;
        assert_eq!((w, h, bytes.len()), (6, 4, 6 * 4 * 8));

        // Đóng dự án: URL cũ hết tác dụng.
        server.clear();
        assert!(get(&links.proxy_url).await.0.contains("404"));
    }

    /// Token sai, và tên file không phải hex (`..`, dấu phân cách), bị từ chối trước khi chạm đĩa.
    #[tokio::test]
    async fn refuses_bad_tokens_and_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let server = FrameServer::start().await.expect("máy chủ");
        let good = server.proxy_links(dir.path(), "00ab12").proxy_url;
        assert!(get(&format!("{good}x")).await.0.contains("403"));
        for bad in ["..%2Fcatalog", "../catalog", "a/b", "", "xyz"] {
            let url = good.replace("00ab12", bad);
            assert!(get(&url).await.0.contains("400"), "{bad}");
        }
        assert!(get(&good.replace("/proxy/", "/other/")).await.0.contains("400"));
        assert!(get(&good.replace("/proxy/00ab12", "/frame/7")).await.0.contains("404"));
    }
}
