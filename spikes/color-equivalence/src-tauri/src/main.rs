//! Điểm vào của file thực thi; mọi logic nằm trong `lib.rs`.

// Bản release trên Windows: không mở cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Gọi `color_equivalence_lib::run`.
fn main() {
    color_equivalence_lib::run();
}
