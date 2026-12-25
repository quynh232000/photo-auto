//! Kênh truyền khung ảnh lớn (`FrameTransport`, ADR-09) qua HTTP loopback có token phiên.
//!
//! Phục vụ trực tiếp mảng byte `RGBA16F` của `WorkingImage` cho WebGL2 từ `127.0.0.1:<port>`
//! (tránh nút cổ chai ~80 MB/s của `pa://` và `invoke` trên WebView2). Giữ các khung gần nhất
//! trong RAM (LRU, [`MAX_CACHED_BYTES`]) để chuyển qua lại giữa các ảnh gần như tức thì.
//!
//! | Đường dẫn | Nội dung | Lấy từ |
//! |---|---|---|
//! | `/frame/<tên>` | ảnh làm việc `RGBA16F` | RAM |
//! | `/mask/<tên>` | mask Highlights / Shadows của ảnh đó, `RG32F` (05-pipeline-spec §2, bước 4) | RAM |
//! | `/skin/<tên>` | bản đồ làm mịn da `RGBA8` ([`crate::skin`]) | đĩa |
//! | `/blob/<số>` | mảng byte dựng cho một lần gọi ([`FrameServer::put_blob`]) | RAM, tải một lần là bỏ |
//! | `/proxy/<tên>` | ảnh đo 512 px `RGB9E5` ([`crate::proxy`]) | đĩa |
//! | `/proxy-mask/<tên>` | mask của ảnh đo, `RG32F` | dựng lúc hỏi |
//!
//! `<tên>` là [`crate::develop::cache_name`]; bản đồ da có thể kèm băm của miếng vá
//! ([`crate::retouch::layered_name`]). Mọi phản hồi có `X-Frame-Width` và `X-Frame-Height` (số cột, số
//! hàng).

use crate::develop::{FILM_SUFFIX, WorkingFrame};
use crate::proxy::{self, Proxy};
use crate::retouch::RETOUCH_MARK;
use crate::skin;
use pa_color::{SkinMap, ToneMask, luminance_row};
use serde::Serialize;
use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Tổng dung lượng khung ảnh giữ trong RAM: 8 ảnh 24 MP (~48 MB mỗi ảnh) hoặc 4 ảnh 45 MP (~90 MB).
const MAX_CACHED_BYTES: usize = 400 << 20;
/// Dù ảnh lớn tới đâu cũng giữ từng này khung: ảnh đang xem và hai ảnh kề nó, được nạp sẵn.
const MIN_CACHED_FRAMES: usize = 3;

/// Giữ tối đa chừng này mảng chưa ai tải.
const MAX_BLOBS: usize = 8;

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

/// Dữ liệu phục vụ: khung ảnh trong RAM, thư mục ảnh đo và thư mục bản đồ da của dự án đang mở.
#[derive(Default)]
struct Store {
    frames: FrameCache,
    proxies: Option<PathBuf>,
    skins: Option<PathBuf>,
    /// Mảng dựng cho một lần gọi, cũ nhất đứng đầu.
    blobs: VecDeque<(u64, ArrayBlob)>,
    next_blob: u64,
}

/// Một mảng byte cùng số cột, số hàng của nó.
struct ArrayBlob {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

/// Bộ đệm LRU trong RAM, khung dùng gần nhất nằm cuối.
#[derive(Default)]
struct FrameCache {
    entries: VecDeque<(String, Arc<Served>)>,
}

impl FrameCache {
    /// Thêm hoặc thay khung `name`, rồi bỏ các khung lâu không dùng cho tới khi vừa `max_bytes`.
    fn insert(&mut self, name: String, frame: Arc<Served>, max_bytes: usize) {
        self.entries.retain(|(n, _)| *n != name);
        self.entries.push_back((name, frame));
        let size = |(_, f): &(String, Arc<Served>)| f.frame.rgba_f16.len() + f.mask_rg32f.len();
        let mut total: usize = self.entries.iter().map(size).sum();
        while total > max_bytes && self.entries.len() > MIN_CACHED_FRAMES {
            total -= self.entries.pop_front().map_or(0, |e| size(&e));
        }
    }

    /// Lấy khung `name` và đánh dấu là vừa dùng.
    fn get(&mut self, name: &str) -> Option<Arc<Served>> {
        let at = self.entries.iter().position(|(n, _)| n == name)?;
        let entry = self.entries.remove(at)?;
        let frame = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(frame)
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

    /// Đưa khung ảnh tên `name` và mask của nó vào cache RAM, trả kích thước cùng URL tải.
    pub fn put(&self, name: &str, frame: WorkingFrame, mask: &ToneMask) -> FrameLinks {
        let served = Served {
            frame,
            mask_width: mask.width as u32,
            mask_height: mask.height as u32,
            mask_rg32f: mask.to_le_bytes(),
        };
        let links = self.links_for(name, &served);
        if let Ok(mut guard) = self.store.write() {
            guard
                .frames
                .insert(name.to_string(), Arc::new(served), MAX_CACHED_BYTES);
        }
        links
    }

    /// Kích thước và URL của khung ảnh `name` nếu còn trong RAM. Khung được tính là vừa dùng, nên không bị bỏ
    /// ngay trước khi UI kịp tải.
    pub fn links(&self, name: &str) -> Option<FrameLinks> {
        let served = self.store.write().ok()?.frames.get(name)?;
        Some(self.links_for(name, &served))
    }

    /// Ảnh làm việc `name` nếu còn trong RAM: gọi `read` trên nó. Không giữ khoá trong lúc `read` chạy.
    pub fn with_frame<T>(&self, name: &str, read: impl FnOnce(&WorkingFrame) -> T) -> Option<T> {
        let served = self.store.write().ok()?.frames.get(name)?;
        Some(read(&served.frame))
    }

    /// Đưa một mảng byte lên để giao diện tải đúng một lần; `width`, `height` chỉ để ghi vào phản hồi.
    pub fn put_blob(&self, width: u32, height: u32, bytes: Vec<u8>) -> ArrayLink {
        let mut id = 0;
        if let Ok(mut guard) = self.store.write() {
            id = guard.next_blob;
            guard.next_blob += 1;
            guard.blobs.push_back((id, ArrayBlob { width, height, bytes }));
            if guard.blobs.len() > MAX_BLOBS {
                guard.blobs.pop_front();
            }
        }
        ArrayLink {
            width,
            height,
            url: self.url("blob", &format!("{id:x}")),
        }
    }

    /// URL ảnh đo tên `name`, đọc từ thư mục `dir` của dự án đang mở. Không kiểm tra
    /// file có tồn tại hay không: chưa có thì URL trả 404.
    pub fn proxy_links(&self, dir: &Path, name: &str) -> ProxyLinks {
        let current = self.store.read().is_ok_and(|s| s.proxies.as_deref() == Some(dir));
        if !current && let Ok(mut guard) = self.store.write() {
            guard.proxies = Some(dir.to_path_buf());
        }
        ProxyLinks {
            proxy_url: self.url("proxy", name),
            proxy_mask_url: self.url("proxy-mask", name),
        }
    }

    /// Kích thước và URL của bản đồ da tên `name`, đọc từ thư mục `dir` của dự án đang mở. `map` phải là nội dung
    /// của chính file đó.
    pub fn skin_link(&self, dir: &Path, name: &str, map: &SkinMap) -> ArrayLink {
        if let Ok(mut guard) = self.store.write() {
            guard.skins = Some(dir.to_path_buf());
        }
        ArrayLink {
            width: map.width() as u32,
            height: map.height() as u32,
            url: self.url("skin", name),
        }
    }

    /// Bỏ mọi dữ liệu của dự án (khi đóng hoặc đổi dự án).
    pub fn clear(&self) {
        if let Ok(mut guard) = self.store.write() {
            *guard = Store::default();
        }
    }

    fn url(&self, kind: &str, name: &str) -> String {
        format!("http://127.0.0.1:{}/{kind}/{name}?token={}", self.port, self.token)
    }

    fn links_for(&self, name: &str, served: &Served) -> FrameLinks {
        let link = |kind: &str, width: u32, height: u32| ArrayLink {
            width,
            height,
            url: self.url(kind, name),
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

/// `name` có đúng dạng của [`crate::develop::cache_name`] không: chuỗi hex, có thể kèm đuôi [`FILM_SUFFIX`] rồi tới
/// [`RETOUCH_MARK`] và một chuỗi hex nữa.
/// `name` thành tên file nên không được phép chứa `..` hay dấu phân cách.
fn is_cache_name(name: &str) -> bool {
    let is_hex = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let (name, retouched) = match name.split_once(RETOUCH_MARK) {
        Some((name, tag)) => (name, is_hex(tag)),
        None => (name, true),
    };
    retouched && is_hex(name.strip_suffix(FILM_SUFFIX).unwrap_or(name))
}

/// Tìm dữ liệu cho đường dẫn `/<loại>/<tên>`.
async fn find(path: &str, store: &RwLock<Store>) -> Result<Payload, Refusal> {
    let (kind, name) = path
        .strip_prefix('/')
        .and_then(|p| p.split_once('/'))
        .filter(|(_, name)| is_cache_name(name))
        .ok_or(Refusal::BadPath)?;
    match kind {
        "frame" | "mask" => {
            let served = store.write().ok().and_then(|mut s| s.frames.get(name));
            let served = served.ok_or(Refusal::NotFound)?;
            Ok(if kind == "mask" {
                Payload::Mask(served)
            } else {
                Payload::Frame(served)
            })
        }
        "blob" => {
            let id = u64::from_str_radix(name, 16).map_err(|_| Refusal::BadPath)?;
            let taken = store.write().ok().and_then(|mut s| {
                let at = s.blobs.iter().position(|(i, _)| *i == id)?;
                s.blobs.remove(at)
            });
            let (_, ArrayBlob { width, height, bytes }) = taken.ok_or(Refusal::NotFound)?;
            Ok(Payload::Owned { width, height, bytes })
        }
        "skin" => {
            let dir = store.read().ok().and_then(|s| s.skins.clone());
            let file = skin::path(&dir.ok_or(Refusal::NotFound)?, name);
            let map = tokio::task::spawn_blocking(move || pa_retouch::read_map(&file)).await;
            let map = map.ok().flatten().ok_or(Refusal::NotFound)?;
            Ok(Payload::Owned {
                width: map.width() as u32,
                height: map.height() as u32,
                bytes: map.to_rgba8(),
            })
        }
        "proxy" | "proxy-mask" => {
            let dir = store.read().ok().and_then(|s| s.proxies.clone());
            let file = proxy::path(&dir.ok_or(Refusal::NotFound)?, name);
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

    #[tokio::test]
    async fn serves_skin_maps_from_the_project_cache() {
        let dir = tempfile::tempdir().expect("tempdir");
        let server = FrameServer::start().await.expect("máy chủ");
        let map = SkinMap::new(2, 1, vec![[1, 2, 3], [4, 5, 6]]).expect("bản đồ");
        let link = server.skin_link(dir.path(), "00ab12-film", &map);
        assert!(get(&link.url).await.0.contains("404"), "chưa có file");
        pa_retouch::write_map(&skin::path(dir.path(), "00ab12-film"), &map).expect("ghi");
        let (_, w, h, bytes) = get(&link.url).await;
        assert_eq!((w, h, bytes), (2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]));
        server.clear();
        assert!(get(&link.url).await.0.contains("404"), "đã đóng dự án");
    }

    /// Mảng dựng cho một lần gọi chỉ tải được một lần, và không dồn lại khi chẳng ai tải.
    #[tokio::test]
    async fn blobs_are_served_once() {
        let server = FrameServer::start().await.expect("máy chủ");
        let link = server.put_blob(2, 1, vec![7; 16]);
        let (_, w, h, bytes) = get(&link.url).await;
        assert_eq!((w, h, bytes), (2, 1, vec![7; 16]));
        assert!(get(&link.url).await.0.contains("404"));
        let first = server.put_blob(1, 1, vec![1]);
        let rest: Vec<_> = (0..MAX_BLOBS).map(|_| server.put_blob(1, 1, vec![1])).collect();
        assert!(get(&first.url).await.0.contains("404"));
        assert!(get(&rest[0].url).await.0.contains("200"));
    }

    /// Khung ảnh lớn: giữ theo dung lượng, bỏ khung lâu không dùng nhất nhưng luôn còn ba khung.
    #[test]
    fn frames_are_evicted_by_size_and_use() {
        let frame = |bytes: usize| {
            Arc::new(Served {
                frame: WorkingFrame {
                    width: 1,
                    height: 1,
                    rgba_f16: vec![0; bytes],
                },
                mask_width: 0,
                mask_height: 0,
                mask_rg32f: Vec::new(),
            })
        };
        let names = |c: &FrameCache| c.entries.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        let mut cache = FrameCache::default();
        for name in ["a", "b", "c", "d"] {
            cache.insert(name.into(), frame(10), 40);
        }
        assert!(cache.get("a").is_some());
        cache.insert("e".into(), frame(10), 40);
        assert_eq!(names(&cache), ["c", "d", "a", "e"], "b lâu không dùng nhất");
        cache.insert("e".into(), frame(25), 40);
        assert_eq!(names(&cache), ["d", "a", "e"]);
        cache.insert("f".into(), frame(500), 40);
        assert_eq!(names(&cache), ["a", "e", "f"], "không bỏ quá mức tối thiểu");
        assert!(cache.get("b").is_none());
    }

    /// Token sai, và tên file không phải hex (`..`, dấu phân cách), bị từ chối trước khi chạm đĩa.
    #[tokio::test]
    async fn refuses_bad_tokens_and_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let server = FrameServer::start().await.expect("máy chủ");
        let good = server.proxy_links(dir.path(), "00ab12").proxy_url;
        assert!(get(&format!("{good}x")).await.0.contains("403"));
        for bad in [
            "..%2Fcatalog",
            "../catalog",
            "a/b",
            "",
            "xyz",
            "-film",
            "../a-film",
            "ab.r",
            "ab.r..",
            ".r12",
        ] {
            let url = good.replace("00ab12", bad);
            assert!(get(&url).await.0.contains("400"), "{bad}");
        }
        assert!(get(&good.replace("/proxy/", "/other/")).await.0.contains("400"));
        assert!(get(&good.replace("/proxy/", "/frame/")).await.0.contains("404"));
        assert!(get(&good.replace("00ab12", "00ab12-film")).await.0.contains("404"));
    }
}
