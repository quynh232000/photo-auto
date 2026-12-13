# crates/pa-render

Render full-size và xuất ảnh hàng loạt cho `photo-auto` (Phase 2, ADR-03, ADR-12).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai |
| `src/demosaic.rs` | Demosaic full-size tự viết bằng Rust (Malvar–He–Cutler 5×5 cho Bayer, nội suy X-Trans), nhân WB as-shot trước demosaic |
| `src/profile.rs` | `ExportProfile`, `ExportFormat` (JPEG / TIFF 16-bit), `ConflictPolicy`, ghép mẫu tên file `{name}` / `{seq}` |
| `src/render.rs` | Chạy `pa-color` CPU full-size, resize Lanczos3 tuỳ chọn, ghi file nguyên tử (`.tmp` → rename) |
| `src/error.rs` | Kiểu lỗi `RenderError` |

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-render
```
