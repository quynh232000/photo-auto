//! Ghi log của app ra file xoay vòng theo ngày, để người dùng thử gửi lại khi gặp lỗi.
//!
//! - File `app.<ngày>.log` trong thư mục log của app (Windows:
//!   `%LOCALAPPDATA%\app.photoauto.desktop\logs`), giữ [`MAX_LOG_FILES`] file gần nhất.
//! - Mức mặc định [`DEFAULT_FILTER`]; đặt biến môi trường `PA_LOG` để đổi (cú pháp `EnvFilter`).
//! - [`init`] cũng gắn panic hook: panic ở mọi luồng được ghi kèm vị trí và backtrace.
//! - Không gửi gì lên mạng. Log có thể chứa đường dẫn ảnh, không chứa nội dung ảnh.
//!
//! Giới hạn: lỗi cứng của thư viện native (vd. access violation trong driver) giết tiến trình ngay
//! nên không vào log.

use std::backtrace::Backtrace;
use std::path::Path;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

/// Số file log (mỗi ngày một file) giữ lại; file cũ hơn bị xoá khi mở app.
const MAX_LOG_FILES: usize = 7;

/// Bộ lọc mặc định: thư viện ngoài chỉ ghi cảnh báo, code của app ghi từ mức info.
const DEFAULT_FILTER: &str = "warn,pa_desktop_lib=info,pa_ai=info,pa_catalog=info,pa_color=info,pa_culling=info,\
pa_jobs=info,pa_normalize=info,pa_raw=info,pa_render=info,pa_retouch=info";

/// Tạo bộ ghi file trong `dir` (tạo thư mục nếu chưa có).
///
/// # Errors
/// Không tạo được thư mục hoặc file log.
fn file_appender(dir: &Path) -> Result<RollingFileAppender, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("app")
        .filename_suffix("log")
        .max_log_files(MAX_LOG_FILES)
        .build(dir)
        .map_err(|e| e.to_string())
}

/// Bật ghi log vào `dir` và gắn panic hook. Gọi một lần lúc khởi động.
///
/// Ghi đồng bộ (không qua luồng đệm) để dòng cuối trước khi app chết vẫn nằm trong file; app chỉ
/// ghi vài dòng mỗi thao tác nên không ảnh hưởng đường nóng.
///
/// # Errors
/// Không mở được file log, hoặc đã có bộ ghi khác. App vẫn chạy được khi không có log.
pub fn init(dir: &Path) -> Result<(), String> {
    let filter = EnvFilter::try_from_env("PA_LOG").unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(file_appender(dir)?)
        .try_init()
        .map_err(|e| e.to_string())?;

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}\n{}", Backtrace::force_capture());
        previous(info);
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Ghi được vào thư mục có dấu tiếng Việt chưa tồn tại, đúng tên `app.<ngày>.log`.
    #[test]
    fn writes_into_unicode_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Nhật ký").join("logs");
        let mut out = file_appender(&dir).unwrap();
        writeln!(out, "xin chào").unwrap();
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(files.len(), 1);
        let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("app.") && name.ends_with(".log"), "{name}");
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), "xin chào\n");
    }

    /// Bộ lọc mặc định đúng cú pháp.
    #[test]
    fn default_filter_parses() {
        assert!(EnvFilter::try_new(DEFAULT_FILTER).is_ok());
    }
}
