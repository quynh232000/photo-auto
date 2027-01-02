# crates/pa-render/examples

Công cụ đo và kiểm tra khâu xuất trên RAW thật. Chạy bằng bản release; chỉ đọc file RAW, không ghi gì vào repo.

| File | Vai trò |
| --- | --- |
| `base_look.rs` | Nền phơi sáng đo được và độ chênh còn lại so với JPEG của máy, từng file; chạy khi thêm dòng máy hoặc đổi tone map |
| `color_bench.rs` | Tốc độ riêng khâu màu: hướng gốc, ảnh xoay 90°, cỡ LUT 65³ / 33³ / 17³ |
| `export_bench.rs` | Tốc độ xuất cả ảnh: thời gian từng khâu (tuần tự) và thông lượng khi chạy K ảnh cùng lúc |
| `effects_look.rs` | Soi Độ trong, khử nhiễu, viền ảnh, hạt phim trên RAW thật |
| `looks_sheet.rs` | Xuất mỗi RAW theo từng preset có sẵn, để chỉnh màu preset bằng mắt |
| `zone_check.rs` | Preview nửa cỡ và file xuất full-size có ra cùng tông khi dùng Highlights / Shadows / Whites / Blacks hay không (ΔE2000) |

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo run -p pa-render --release --example <tên> -- <thư-mục-RAW> [tuỳ chọn]
```

Tuỳ chọn của từng công cụ nằm ở đầu file nguồn. Phụ thuộc thêm (dev-dependency): xem `Cargo.toml` của crate.
