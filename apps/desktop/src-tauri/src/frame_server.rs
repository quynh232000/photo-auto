//! Kênh truyền khung ảnh lớn (`FrameTransport`, ADR-09) qua HTTP loopback có token phiên.
//!
//! Phục vụ trực tiếp mảng byte `RGBA16F` của `WorkingImage` cho WebGL2 từ `127.0.0.1:<port>`
//! (tránh nút cổ chai ~80 MB/s của `pa://` và `invoke` trên WebView2). Giữ tối đa 4 khung
//! gần nhất trong RAM (LRU) để chuyển qua lại giữa các ảnh gần như tức thì.

use crate::develop::WorkingFrame;
use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Số khung ảnh làm việc giữ tối đa trong RAM cùng lúc (~140 MB ở 45 MP).
const MAX_CACHED_FRAMES: usize = 4;

/// Bộ đệm LRU nhỏ trong RAM.
struct FrameCache {
    entries: VecDeque<(i64, Arc<WorkingFrame>)>,
}

impl FrameCache {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_CACHED_FRAMES),
        }
    }

    fn insert(&mut self, photo_id: i64, frame: Arc<WorkingFrame>) {
        if let Some(pos) = self.entries.iter().position(|(id, _)| *id == photo_id) {
            self.entries.remove(pos);
        }
        if self.entries.len() >= MAX_CACHED_FRAMES {
            self.entries.pop_front();
        }
        self.entries.push_back((photo_id, frame));
    }

    fn get(&self, photo_id: i64) -> Option<Arc<WorkingFrame>> {
        self.entries
            .iter()
            .rev()
            .find(|(id, _)| *id == photo_id)
            .map(|(_, f)| Arc::clone(f))
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Máy chủ HTTP loopback tối giản phục vụ khung ảnh `RGBA16F` cho UI.
#[derive(Clone)]
pub struct FrameServer {
    port: u16,
    token: String,
    cache: Arc<RwLock<FrameCache>>,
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
        let cache = Arc::new(RwLock::new(FrameCache::new()));

        let srv_token = token.clone();
        let srv_cache = Arc::clone(&cache);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tok = srv_token.clone();
                let c = Arc::clone(&srv_cache);
                tokio::spawn(async move {
                    let _ = handle_connection(stream, &tok, &c).await;
                });
            }
        });

        Ok(Self { port, token, cache })
    }

    /// Đưa khung ảnh vào cache RAM và trả URL tải kèm token phiên.
    pub fn put_and_url(&self, photo_id: i64, frame: WorkingFrame) -> String {
        if let Ok(mut guard) = self.cache.write() {
            guard.insert(photo_id, Arc::new(frame));
        }
        self.frame_url(photo_id)
    }

    /// Kiểm tra khung ảnh đã có trong RAM chưa (trả về `(width, height, url)`).
    pub fn get_descriptor(&self, photo_id: i64) -> Option<(u32, u32, String)> {
        let guard = self.cache.read().ok()?;
        let frame = guard.get(photo_id)?;
        Some((frame.width, frame.height, self.frame_url(photo_id)))
    }

    /// Xoá toàn bộ cache khung ảnh trong RAM (khi đóng hoặc đổi dự án).
    pub fn clear(&self) {
        if let Ok(mut guard) = self.cache.write() {
            guard.clear();
        }
    }

    fn frame_url(&self, photo_id: i64) -> String {
        format!("http://127.0.0.1:{}/frame/{}?token={}", self.port, photo_id, self.token)
    }
}

/// Xử lý một kết nối HTTP/1.1 đến `FrameServer`.
async fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    cache: &Arc<RwLock<FrameCache>>,
) -> std::io::Result<()> {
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

    let photo_id: Option<i64> = path.strip_prefix("/frame/").and_then(|s| s.parse().ok());
    let Some(photo_id) = photo_id else {
        return write_error(&mut stream, "400 Bad Request", "invalid photo id").await;
    };

    let frame = cache.read().ok().and_then(|g| g.get(photo_id));
    let Some(frame) = frame else {
        return write_error(&mut stream, "404 Not Found", "frame not ready").await;
    };

    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Expose-Headers: X-Frame-Width, X-Frame-Height\r\n\
         X-Frame-Width: {}\r\n\
         X-Frame-Height: {}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        frame.rgba_f16.len(),
        frame.width,
        frame.height
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(&frame.rgba_f16).await?;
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
