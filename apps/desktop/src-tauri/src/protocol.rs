//! Giao thức `pa://` phục vụ ảnh nhỏ (thumbnail 320 px, preview 2048 px) trực tiếp từ
//! thư mục cache của dự án đang mở (ADR-09).
//!
//! Đường dẫn hợp lệ:
//! - `pa://localhost/thumbs/<hash>.jpg` (Windows WebView2 ánh xạ sang `http://pa.localhost/thumbs/<hash>.jpg`)
//! - `pa://localhost/previews/<hash>.jpg`
//! - `pa://localhost/faces/<hash + số thứ tự mặt>.jpg`: ảnh nhỏ một khuôn mặt, webview không giữ lại bản sao
//!
//! Chỉ phục vụ tên file `<hex>.jpg` nằm trong ba thư mục cache đó để chặn
//! hoàn toàn truy cập ngoài thư mục cache. Ảnh lớn (f16 working image) **không** đi qua đây.
//!
//! Phản hồi cho phép mọi origin đọc điểm ảnh (CORS): màn Chỉnh màu đưa preview lên WebGL để hiện ảnh trong
//! lúc chờ RAW, và WebGL từ chối ảnh khác origin không có header này. Chỉ trang trong cửa sổ app gọi được
//! `pa://` nên không mở thêm quyền cho ai.

use crate::state::AppState;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, UriSchemeContext};

/// Kiểm tra tên file có dạng `<16+ ký tự hex>.jpg` (không chứa dấu đường dẫn).
fn is_valid_cache_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".jpg") else {
        return false;
    };
    !stem.is_empty() && stem.len() <= 64 && stem.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Tạo phản hồi HTTP lỗi ngắn gọn.
fn error_response(status: StatusCode, msg: &'static str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// Handler cho `.register_uri_scheme_protocol("pa", …)`.
pub fn handle_pa_protocol<R: tauri::Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let state = ctx.app_handle().state::<AppState>();
    let Some(paths) = state.cache_paths() else {
        return error_response(StatusCode::NOT_FOUND, "Chưa mở dự án");
    };

    let raw_path = request.uri().path().trim_start_matches('/');
    let mut parts = raw_path.split('/');
    let Some(bucket) = parts.next() else {
        return error_response(StatusCode::BAD_REQUEST, "Đường dẫn không hợp lệ");
    };
    let Some(filename) = parts.next() else {
        return error_response(StatusCode::BAD_REQUEST, "Thiếu tên file");
    };
    if parts.next().is_some() || !is_valid_cache_filename(filename) {
        return error_response(StatusCode::BAD_REQUEST, "Tên file không hợp lệ");
    }

    let dir = match bucket {
        "thumbs" => &paths.thumbs,
        "previews" => &paths.previews,
        "faces" => &paths.faces,
        _ => return error_response(StatusCode::NOT_FOUND, "Nhóm cache không tồn tại"),
    };

    // Khuôn mặt là dữ liệu riêng tư: người dùng xoá là phải hết, kể cả trong cache của webview.
    let caching = match bucket {
        "faces" => "no-store",
        _ => "public, max-age=31536000, immutable",
    };
    let file_path = dir.join(filename);
    match std::fs::read(&file_path) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/jpeg")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::CACHE_CONTROL, caching)
            .body(bytes)
            .unwrap_or_else(|_| Response::new(Vec::new())),
        Err(_) => error_response(StatusCode::NOT_FOUND, "Không tìm thấy ảnh cache"),
    }
}
