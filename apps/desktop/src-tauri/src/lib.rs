//! Thư viện của app desktop: dựng ứng dụng Tauri và đăng ký lệnh cho UI.
//!
//! Tách khỏi `main.rs` để test và để sau này dùng chung cho bản mobile (nếu có). Mọi logic
//! nghiệp vụ nằm trong các crate `pa-*`; crate này chỉ nối chúng với UI qua lệnh, event,
//! `pa://` và kênh khung ảnh (ADR-09).

mod commands;

/// Khởi tạo và chạy app (chặn tới khi cửa sổ cuối cùng đóng).
///
/// # Panics
/// Khi Tauri không khởi tạo được (thiếu WebView2 runtime, cấu hình hỏng): app không thể
/// chạy tiếp, nên dừng với thông báo rõ ràng.
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .run(tauri::generate_context!())
        .expect("không khởi tạo được ứng dụng Tauri");
}
