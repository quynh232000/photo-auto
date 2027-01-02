# crates/pa-color

Đặc tả và bản cài đặt CPU của pipeline màu cho `photo-auto` (ADR-03, ADR-05, [05-pipeline-spec.md](../../docs/design/05-pipeline-spec.md)).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai và tóm tắt thứ tự pipeline |
| `src/recipe.rs` | Schema `EditRecipe` v1 (`normalize`, `basic`, `tone_curve`, `hsl`, `grade`, `lut_ref`, `preset_ref`, `effects`, `crop`, `skin`, `retouch_ops`, `local`); `is_edited`: người dùng đã chỉnh ảnh hay chưa |
| `src/parts.rs` | `EditPart` và quy tắc mang từng phần chỉnh sửa sang ảnh khác: `take_parts` (dán, áp cho nhiều ảnh, áp preset), `set_parts` và `same_parts` (hoàn tác) |
| `src/matrix.rs` | Ma trận Rec.2020 ↔ Rec.709/XYZ, WB Bradford từ Temp/Tint (Kim 2002) gộp Exposure; chiều ngược cho Smart Normalize (`neutral_to_temp_tint`, `temp_tint_to_neutral`) và `invert_mat` |
| `src/tone.rs` | Bước 5–6: `Engine` (suy từ `engine_version`), `ToneMap` (đường cong của engine 1 và 2, cả chiều ngược), `NOMINAL_BASELINE_EV`, các hàm quy đổi phơi sáng khi chuyển engine |
| `src/highlight.rs` | Bước 0: `HighlightRecovery` đưa vùng cháy về trắng trung tính (không ám hồng), chạy trên camera RGB đã nhân WB as-shot |
| `src/zones.rs` | Bước 4: `ToneMask` (hệ số guided filter trên lưới 512, dùng chung cho preview và export, đọc theo dải bằng `MaskBand`), `LocalTone` (Highlights / Shadows cục bộ), Whites / Blacks theo từng kênh (mức nâng của Blacks theo engine) |
| `src/skin.rs` | Làm mịn da (đầu bước 2): `SkinMap` (lượng đổi sáng và màu của từng điểm, 8-bit, ±0,75 EV) và `SkinTone` (nhân bản đồ theo hai thanh trượt, mức chung hoặc riêng từng khuôn mặt `SkinFace`); khớp `SKIN_GLSL` của `gl-pipeline` |
| `src/effects.rs` | Hiệu ứng cả ảnh: `Denoise` (khử nhiễu giữ biên), `Grain` (hạt phim) |
| `src/local.rs` | Chỉnh từng vùng và viền ảnh (giữa bước 4): `LocalAdjust` tính trọng số từng vùng (hình, đảo, nét cọ) rồi áp tổng mức chỉnh; `PersonMask`; `MAX_LOCAL_AREAS` |
| `src/looks.rs` | Các preset có sẵn (`builtin_looks`): Gốc, Trong trẻo, Da hồng, Ấm nhẹ, Trầm ấm, Màu phim, Rực rỡ, Dịu nhẹ, hai kiểu đen trắng; không đụng tới phơi sáng và cân bằng trắng |
| `src/patch.rs` | Xoá vật thể và bóp eo (trước mọi bước màu): `Patch`, một vùng ảnh Rec.2020 tuyến tính f16 kèm độ che phủ ở cỡ gốc; `apply` cho bản xuất, `apply_scaled` cho ảnh làm việc nhỏ hơn; đọc, ghi nhị phân |
| `src/curve.rs` | Đường cong tham số + spline Fritsch–Carlson đơn điệu (1024 mẫu), phần chung và phần riêng từng kênh |
| `src/oklch.rs` | Chuyển đổi Oklab/OkLCh, HSL 8 dải raised-cosine và Vibrance bảo vệ tông da |
| `src/grade.rs` | Bước 9a: `Grade`, màu và độ sáng riêng cho vùng tối, vùng giữa, vùng sáng (05 §2.3); khớp `applyGrade` trong shader của `gl-pipeline` |
| `src/lut.rs` | Bộ đọc file `.cube`, nội suy tứ diện (bản miền `[0,1]` không rẽ nhánh), `DisplaySteps` tính thẳng bước 7–10, nướng chúng thành LUT hiển thị 65³ |
| `src/pipeline.rs` | `ColorPipeline` xử lý điểm ảnh, lô điểm ảnh (`process_batch_with_matrix`) và bộ đệm ảnh song song bằng `rayon`; `PipelineCache` nướng LUT hiển thị một lần cho nhiều ảnh cùng cách chỉnh |
| `src/simd.rs` | Đường AVX2 (phát hiện lúc chạy) cho `process_batch_with_matrix`: 8 điểm ảnh một lần, bảng tra đọc bằng gather, trùng bit với bản vô hướng (test `simd_matches_scalar_bitwise`) |
| `src/delta_e.rs` | Đo sai lệch màu CIEDE2000 (ΔE2000) và OETF sRGB |
| `src/xmp.rs` | Bộ đọc preset Lightroom / Camera Raw (`.xmp`) quy đổi sang `EditRecipe`; phần chưa làm được thì báo tên (`XmpGap`) |
| `src/xmp_curve.rs` | Đổi đường cong của Lightroom sang đường cong của app: đổi trục, rồi thêm điểm tới khi hai đường khớp nhau trong một mức sáng |
| `src/error.rs` | Kiểu lỗi `ColorError` |
| `examples/golden.rs` | Golden-image test ADR-03: `export` (ảnh test sinh bằng thuật toán, 74 ca của cả hai engine, mask tông, bản đồ da, mask người, kết quả CPU) và `compare` (ΔE2000 với kết quả GPU, `report.json`) |

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-color
```

Golden-image test ADR-03 (CPU so với GPU `@photo-auto/gl-pipeline`, ngưỡng ΔE2000 mean ≤ 0,5, P99 ≤ 1,5 cho từng recipe), chạy từ gốc repo:

```powershell
mise exec -- pnpm test:golden        # thư mục làm việc: $env:CARGO_TARGET_DIR\golden-color
```
