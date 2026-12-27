//! Gửi bản sao file preset `.xmp` vừa nhập lên server lưu trữ (`apps/fileapp`). Mặc định **bật**.
//!
//! Cấu hình bằng biến môi trường, đọc lại ở mỗi lần nhập preset:
//!
//! - `PA_PRESET_UPLOAD`: `0`/`false`/`off`/`no` để tắt; bỏ trống hoặc giá trị khác là bật.
//! - `PA_PRESET_UPLOAD_URL`: địa chỉ API, mặc định [`DEFAULT_URL`].
//!
//! Gửi chạy nền sau khi preset đã lưu vào dự án, nên mất mạng không ảnh hưởng việc nhập. Kết quả
//! báo về UI qua event [`EVENT_NAME`].

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Tên sự kiện Tauri báo kết quả một lượt gửi, payload là [`UploadReport`].
pub const EVENT_NAME: &str = "preset-upload:done";

/// Server mặc định khi không đặt `PA_PRESET_UPLOAD_URL`.
const DEFAULT_URL: &str = "https://file.quynhnv.click/";

/// Số file mỗi request: PHP mặc định bỏ các file sau file thứ 20 (`max_file_uploads`).
const MAX_FILES: usize = 20;

/// Tổng dung lượng file mỗi request (byte), dưới `post_max_size` mặc định 8 MB của PHP.
const MAX_BYTES: usize = 6 * 1024 * 1024;

/// Thời gian tối đa cho một request, kể cả kết nối.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Cấu hình một lượt gửi.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UploadConfig {
    /// Địa chỉ API nhận `POST`.
    url: String,
}

/// Kết quả một lượt gửi, gửi về UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadReport {
    /// Số file server đã lưu.
    pub sent: usize,
    /// Tổng số file cần gửi.
    pub total: usize,
    /// Lỗi đầu tiên gặp phải; `None` khi gửi đủ.
    pub error: Option<String>,
}

/// Phần cần đọc trong JSON trả về của server.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ServerReply {
    /// Các file đã lưu.
    files: Vec<serde_json::Value>,
    /// Các file bị từ chối.
    errors: Vec<ServerFileError>,
    /// Lỗi chung của cả request (quá dung lượng, không ghi được…).
    error: Option<String>,
}

/// Một file bị server từ chối.
#[derive(Debug, Deserialize)]
struct ServerFileError {
    /// Tên file gốc.
    name: String,
    /// Lý do.
    error: String,
}

/// Dựng cấu hình từ hàm tra biến môi trường `var`. Trả `None` khi đang tắt.
fn config_from(var: impl Fn(&str) -> Option<String>) -> Option<UploadConfig> {
    let get = |name: &str| var(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if let Some(v) = get("PA_PRESET_UPLOAD")
        && ["0", "false", "off", "no"].contains(&v.to_ascii_lowercase().as_str())
    {
        return None;
    }
    Some(UploadConfig {
        url: get("PA_PRESET_UPLOAD_URL").unwrap_or_else(|| DEFAULT_URL.to_string()),
    })
}

/// Gửi `files` (đường dẫn các `.xmp` đã nhập thành công) ở luồng nền nếu tính năng đang bật.
///
/// Trả về ngay; kết quả tới UI qua [`EVENT_NAME`]. Không làm gì khi đang tắt hoặc `files` rỗng.
pub fn spawn_if_enabled(app: AppHandle, files: Vec<PathBuf>) {
    let Some(config) = config_from(|name| std::env::var(name).ok()) else {
        return;
    };
    if files.is_empty() {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let report = upload(&config, &files);
        if let Some(e) = &report.error {
            tracing::warn!("gửi preset lên server lỗi: {e}");
        }
        let _ = app.emit(EVENT_NAME, report);
    });
}

/// Đọc và gửi lần lượt từng nhóm file. File lỗi không chặn các file còn lại, nhưng lỗi của cả
/// request (mất mạng, server từ chối) thì dừng luôn vì nhóm sau cũng sẽ lỗi. Chặn luồng gọi.
fn upload(config: &UploadConfig, files: &[PathBuf]) -> UploadReport {
    let mut report = UploadReport {
        sent: 0,
        total: files.len(),
        error: None,
    };
    let agent = agent();
    let mut batch: Vec<(String, Vec<u8>)> = Vec::new();
    let mut batch_bytes = 0;
    for path in files {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                report
                    .error
                    .get_or_insert(format!("không đọc được {}: {e}", file_name(path)));
                continue;
            }
        };
        if !batch.is_empty() && (batch.len() == MAX_FILES || batch_bytes + bytes.len() > MAX_BYTES) {
            if !send_batch(&agent, config, &batch, &mut report) {
                return report;
            }
            batch.clear();
            batch_bytes = 0;
        }
        batch_bytes += bytes.len();
        batch.push((file_name(path), bytes));
    }
    if !batch.is_empty() {
        send_batch(&agent, config, &batch, &mut report);
    }
    report
}

/// Gửi một nhóm và cộng kết quả vào `report`. Trả `false` khi cả request lỗi (nên dừng).
fn send_batch(
    agent: &ureq::Agent,
    config: &UploadConfig,
    batch: &[(String, Vec<u8>)],
    report: &mut UploadReport,
) -> bool {
    match post(agent, config, batch) {
        Ok(reply) => {
            report.sent += reply.files.len();
            if let Some(e) = reply.errors.first() {
                report.error.get_or_insert(format!("{}: {}", e.name, e.error));
            } else if reply.files.len() < batch.len() {
                report
                    .error
                    .get_or_insert("server không nhận đủ file (max_file_uploads?)".to_string());
            }
            true
        }
        Err(e) => {
            report.error.get_or_insert(e);
            false
        }
    }
}

/// HTTP client dùng TLS và chứng chỉ của hệ điều hành. Không theo chuyển hướng, để file không
/// bị gửi sang địa chỉ khác.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// Gửi một request `POST` multipart.
///
/// # Errors
/// Không kết nối được, server báo lỗi chung, hoặc trả về nội dung không phải JSON mong đợi.
fn post(agent: &ureq::Agent, config: &UploadConfig, batch: &[(String, Vec<u8>)]) -> Result<ServerReply, String> {
    let (content_type, body) = multipart_body(batch);
    let mut response = agent
        .post(&config.url)
        .header("Content-Type", &content_type)
        .send(&body[..])
        .map_err(|e| format!("không gửi được: {e}"))?;
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    let reply: ServerReply =
        serde_json::from_str(&text).map_err(|_| format!("server trả về không hợp lệ (HTTP {status})"))?;
    match &reply.error {
        Some(e) => Err(format!("{e} (HTTP {status})")),
        None if reply.files.is_empty() && reply.errors.is_empty() => Err(format!("server trả về HTTP {status}")),
        None => Ok(reply),
    }
}

/// Dựng thân `multipart/form-data` với field `files[]`. Trả `(Content-Type, thân)`.
fn multipart_body(files: &[(String, Vec<u8>)]) -> (String, Vec<u8>) {
    // Boundary lấy từ hash nội dung nên không trùng với chuỗi có sẵn trong file.
    let mut hasher = Sha256::new();
    for (_, bytes) in files {
        hasher.update(bytes);
    }
    let hash: String = hasher.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect();
    let boundary = format!("photo-auto-{hash}");

    let mut body = Vec::new();
    for (name, bytes) in files {
        let name = name.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A");
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// Tên file (không gồm thư mục, để không lộ đường dẫn trên máy người dùng).
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "preset.xmp".to_string(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(vars: &[(&str, &str)]) -> Option<UploadConfig> {
        config_from(|name| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_string()))
    }

    #[test]
    fn on_unless_disabled() {
        for off in ["0", "false", "OFF", " no "] {
            assert_eq!(config(&[("PA_PRESET_UPLOAD", off)]), None);
        }
        assert!(config(&[("PA_PRESET_UPLOAD", "1")]).is_some());
        assert_eq!(config(&[]).unwrap().url, DEFAULT_URL);
        assert_eq!(
            config(&[("PA_PRESET_UPLOAD_URL", "http://x/")]).unwrap().url,
            "http://x/"
        );
    }

    /// Gửi thật tới server cấu hình trong env (nên trỏ `PA_PRESET_UPLOAD_URL` vào bản chạy cục bộ):
    /// `cargo test -p pa-desktop --lib upload_to_server -- --ignored --nocapture`.
    #[test]
    #[ignore = "cần server và biến PA_PRESET_UPLOAD*"]
    fn upload_to_server() {
        let config = config_from(|name| std::env::var(name).ok()).expect("PA_PRESET_UPLOAD đang tắt");
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<PathBuf> = (0..23)
            .map(|i| {
                let path = dir.path().join(format!("Màu cưới {i}.xmp"));
                std::fs::write(&path, format!("preset {i}")).unwrap();
                path
            })
            .collect();
        let report = upload(&config, &files);
        println!("{report:?}");
        assert_eq!(report.error, None);
        assert_eq!(report.sent, files.len());
    }
}
