# Spike D3b — color-equivalence

Kiểm chứng [ADR-03](../../docs/design/01-architecture.md#adr-03--một-đặc-tả-màu-hai-bản-cài-đặt-kiểm-thử-tương-đương): một đặc tả màu, hai bản cài đặt.
- Preview: GLSL trên WebGL2 trong WebView2.
- Export: Rust CPU.

Tiêu chí ([03-planning](../../docs/design/03-planning.md), D3):
- ΔE2000 trung bình ≤ 0,5 và P99 ≤ 1,5, so ở cùng độ phân giải;
- kéo thanh trượt ≥ 50 fps ở 2560 px, trên cả GPU tích hợp và GPU rời.

Phần chất lượng demosaic (D3a) nằm ở [raw-decode](../raw-decode/README.md#spike-d3a-chất-lượng-demosaic-2026-12-13).

## Cách chạy

```powershell
# 1. ảnh làm việc (Rec.2020 tuyến tính, RGBA f16, cạnh dài 2560), ghi ngoài repo
& D:\dev\target\raw-decode\release\raw-decode.exe <thư mục RAW> --export-working D:\dev\cache\d3-working --edge 2560 --max 40
# 2. build + chạy (tự chạy hết, ghi results/color-equivalence-<label>.md rồi thoát)
pnpm install
$env:CARGO_TARGET_DIR = 'D:\dev\target\color-equivalence'
pnpm tauri build --no-bundle
& D:\dev\target\color-equivalence\release\color-equivalence.exe --auto --label <nhãn> --out results [--max-images N] [--images <thư mục>]
# GPU rời trên laptop Optimus
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--force_high_performance_gpu'
```

`D3_DUMP=<thư mục>`: ghi kèm PNG của bản CPU và bản GPU cho từng lần render (để soi lỗi). LUT lấy từ file `.cube` đầu tiên trong `D:\dev\lut-samples` (đổi bằng `PA_LUT_DIR`). Nếu không có file nào, spike dùng một LUT "film" 33³ phi tuyến tự sinh.

## Pipeline v0

Thứ tự theo [05 §2](../../docs/design/05-pipeline-spec.md#2-pipeline-màu-color-pipeline). Bản Rust nằm ở [`src-tauri/src/color.rs`](src-tauri/src/color.rs), bản GLSL ở [`src/pipeline.ts`](src/pipeline.ts). Hai bản viết song song: cùng thứ tự, cùng điều kiện chặn, cùng hằng số.

| Bước | v0 (giá trị tạm, chưa phải màu chốt) |
|---|---|
| 2 WB | Temp/Tint → quỹ tích Planck (xấp xỉ Kim 2002); tint lệch theo pháp tuyến trong uv 1960, 1 đơn vị = 1/3000. Bradford từ (temp, tint) về 6500 K / 0 |
| 3 Exposure | nhân 2^EV, gộp chung một ma trận 3×3 với WB |
| 5 Contrast | `0,18 · 2^(k · log2(x / 0,18))`, k = 1 + c/200; giá trị âm cắt về 0 trước bước này |
| 6 Tone map | Reinhard mở rộng theo từng kênh, chạm 1,0 tại x = 16 |
| → display | Rec.2020 → Rec.709, cắt [0,1], gamma 1/2,4 |
| 7 Curve | spline Fritsch–Carlson, lấy mẫu 1024 điểm, nội suy tuyến tính |
| 8 HSL | OkLCh, 8 tâm dải (20, 50, 95, 140, 195, 250, 290, 330°), trọng số raised-cosine giữa hai dải kề nhau |
| 9 Vibrance/Sat | nhân chroma; vibrance mạnh hơn ở màu nhạt, giảm một nửa ở tông da (55° ± 25°) |
| 10 LUT | nội suy tứ diện tự viết (`texelFetch`, không dùng trilinear của phần cứng) |
| 12 | gamma 2,4 → sRGB |

Chưa có trong spike: bước 4 (highlights/shadows với guided filter), tone curve dạng tham số, highlight recovery.

**Chế độ "nướng LUT":** các bước 7–10 chỉ phụ thuộc vào giá trị display, nên gộp được vào một LUT 3D 65³. Khi tham số của các bước này đổi:
- GPU nướng lại vào một atlas RGBA32F, tốn ~1,4 ms;
- CPU nướng lại bằng rayon.

Sau đó mỗi điểm ảnh chỉ còn tính các bước 2–6 và tra LUT một lần.

## Kết quả

Bảng đầy đủ: [Intel UHD](results/color-equivalence-2026-12-13-win-intel-uhd.md) · [GTX 1650 Ti](results/color-equivalence-2026-12-13-win-gtx1650ti.md).

### Khớp màu GLSL ↔ Rust (cùng độ phân giải, ΔE2000 trên mọi điểm ảnh)

| Lượt | Chế độ | Số điểm ảnh | ΔE TB | ΔE P99 | ΔE max | Đạt (≤ 0,5 / ≤ 1,5) |
|---|---|---:|---:|---:|---:|:-:|
| Intel UHD, 40 ảnh × 13 recipe | tính trực tiếp | 2,24 tỉ | 0,0011 | 0,003 | 0,20 | ✅ |
| Intel UHD | LUT nướng 65³ (cả hai bên) | 2,24 tỉ | 0,0011 | 0,003 | 0,07 | ✅ |
| GTX 1650 Ti, 8 ảnh × 13 recipe | tính trực tiếp | 0,42 tỉ | 0,0011 | 0,003 | 0,12 | ✅ |
| GTX 1650 Ti | LUT nướng 65³ | 0,42 tỉ | 0,0011 | 0,003 | 0,03 | ✅ |

Hai bản cài đặt khớp tới mức sai số làm tròn f32: lệch lớn nhất 1,5 mã 8-bit, ở vài điểm ảnh của recipe cực đoan.

**Sai số của chính LUT nướng 65³** so với tính trực tiếp (Rust vs Rust, 40 ảnh): ΔE TB 0,019, P99 0,31, P99,99 0,66, max 2,3. Phần lệch nhiều nhất nằm ở recipe HSL (P99 0,50), vì trọng số dải HSL biến thiên gắt trên lưới 65³. Recipe cực đoan có max 2,3 ở rất ít điểm ảnh.

### Kéo thanh trượt, ảnh 2560×1709, toàn pipeline mỗi khung

| Recipe | Intel UHD, tính trực tiếp | Intel UHD, LUT nướng | GTX 1650 Ti, tính trực tiếp | GTX 1650 Ti, LUT nướng |
|---|---|---|---|---|
| Không chỉnh (identity) | 9,2 ms · 60 fps ✅ | 11,3 ms · 60 fps ✅ | 0,7 ms ✅ | 1,1 ms ✅ |
| Preset cưới, kéo exposure | **20,8 ms · 46 fps ❌** | **9,4 ms · 60 fps ✅** | 1,6 ms ✅ | 1,1 ms ✅ |
| Preset cưới, kéo HSL (nướng lại mỗi khung) | **20,6 ms · 44 fps ❌** | **10,7 ms · 60 fps ✅** | 3,5 ms ✅ | 3,8 ms ✅ |
| Cực đoan | 16,3 ms · 60 fps ✅ | 9,5 ms · 60 fps ✅ | 1,2 ms ✅ | 2,9 ms ✅ |

ms là trung vị thời gian GPU một khung (vẽ + đồng bộ 1 px); fps đo bằng `requestAnimationFrame`, màn hình 60 Hz.

**CPU export** (pipeline v0, f32 vô hướng, rayon 8 luồng): ~17–21 MP/s, nghĩa là ~2,6 s riêng phần màu cho ảnh 45 MP trên máy 4 nhân. **Chưa đạt** mục tiêu xuất ≥ 1 ảnh/s. Ghi thành rủi ro của Phase 2 (SIMD, xấp xỉ nhanh cho `pow`/`log2`, LUT 1D cho hàm truyền, hoặc wgpu compute).

## Kết luận

1. **ADR-03 đứng vững:** một đặc tả, hai bản cài đặt (GLSL, Rust) cho kết quả khớp nhau, ΔE TB 0,001, tốt hơn ngưỡng 500 lần.
2. **Bước 7–10 nướng thành LUT 3D 65³, ở cả preview lẫn export.**
   - Đây là cách duy nhất đạt ≥ 50 fps trên GPU tích hợp với preset nặng.
   - Tốn thêm một sai số nhỏ, cố định (ΔE P99 0,31), và sai số này là một phần của đặc tả.
   - Nướng lại khi đổi HSL/curve/LUT chỉ mất ~1,4 ms nên không ảnh hưởng fps.
3. **GPU mặc định:** GPU rời nhanh hơn 6–10 lần khi kéo thanh trượt, nhưng mở ảnh chậm hơn khoảng 30 ms (D2). Còn bước 4 (guided filter nhiều pass) chưa đo, nên đề xuất: **mặc định dùng GPU rời nếu có**, kèm tuỳ chọn đổi trong cài đặt.
4. **Còn mở:**
   - spike nhỏ cho bước 4 (guided filter) đầu Phase 1;
   - tối ưu CPU export ở Phase 2;
   - tinh chỉnh công thức v0 bằng ảnh đã chỉnh thật.

