# crates/pa-color

Đặc tả và bản cài đặt CPU của pipeline màu cho `photo-auto` (ADR-03, ADR-05, [05-pipeline-spec.md](../../docs/design/05-pipeline-spec.md)).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai và tóm tắt thứ tự pipeline |
| `src/recipe.rs` | Schema `EditRecipe` v1 (`normalize`, `basic`, `tone_curve`, `hsl`, `lut_ref`, `crop`) và quy tắc `apply_preset` |
| `src/matrix.rs` | Ma trận Rec.2020 ↔ Rec.709/XYZ, WB Bradford từ Temp/Tint (Kim 2002) gộp Exposure |
| `src/curve.rs` | Đường cong tham số + spline Fritsch–Carlson đơn điệu (1024 mẫu) |
| `src/oklch.rs` | Chuyển đổi Oklab/OkLCh, HSL 8 dải raised-cosine và Vibrance bảo vệ tông da |
| `src/lut.rs` | Bộ đọc file `.cube`, nội suy tứ diện, nướng LUT hiển thị 65³ cho bước 7–10 |
| `src/pipeline.rs` | `ColorPipeline` xử lý điểm ảnh và bộ đệm ảnh song song bằng `rayon` |
| `src/delta_e.rs` | Đo sai lệch màu CIEDE2000 (ΔE2000) và OETF sRGB |
| `src/xmp.rs` | Bộ đọc preset Lightroom / Camera Raw (`.xmp`) quy đổi sang `EditRecipe` |
| `src/error.rs` | Kiểu lỗi `ColorError` |
| `examples/golden.rs` | Golden-image test ADR-03: `export` (ảnh test sinh bằng thuật toán, 11 recipe, kết quả CPU) và `compare` (ΔE2000 với kết quả GPU, `report.json`) |

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-color
```

Golden-image test ADR-03 (CPU so với GPU `@photo-auto/gl-pipeline`, ngưỡng ΔE2000 mean ≤ 0,5, P99 ≤ 1,5 cho từng recipe), chạy từ gốc repo:

```powershell
mise exec -- pnpm test:golden        # thư mục làm việc: $env:CARGO_TARGET_DIR\golden-color
```
