# crates/pa-render

Render full-size và xuất ảnh hàng loạt cho `photo-auto` (Phase 2, ADR-03, ADR-12).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai |
| `src/demosaic.rs` | Demosaic full-size tự viết bằng Rust (Malvar–He–Cutler 5×5 cho Bayer, nội suy X-Trans), nhân WB as-shot trước demosaic; nhánh nhanh cho vùng trong, nhánh biên phản chiếu (Bayer) / kẹp có dự phòng 5×5 (X-Trans) |
| `src/working.rs` | `WorkingImage` (05 §1): file gốc → điểm ảnh Rec.2020 tuyến tính đúng chiều, không demosaic đầy đủ (gộp điểm CFA, WB as-shot, khôi phục vùng cháy; JPEG đổi từ sRGB, ở engine 2 thì gỡ thêm đường cong tone map để recipe mặc định ra lại đúng ảnh gốc). Dùng chung cho màn Chỉnh màu và Smart Normalize; `full_from_raw` là ảnh cỡ gốc đúng những điểm mà bản xuất dùng (để dựng miếng vá); `downscale(cạnh)` lấy bản thu nhỏ `LinearImage` để đo |
| `src/baseline.rs` | `measure_baseline`: nền phơi sáng của một ảnh RAW (05 §2 bước 3), so ảnh làm việc với JPEG của máy trên lưới 96 ô. Hằng số là một phần của engine màu 2 |
| `src/profile.rs` | `ExportProfile`, `ExportFormat` (JPEG / TIFF 16-bit / file gốc), `ConflictPolicy`; `plan_output_paths` lập tên file cho cả lô một lần (mẫu `{name}` / `{seq}`, trùng tên trong lô luôn thêm `_1`, chính sách trùng chỉ áp với file đã có trên đĩa, mỗi ảnh có thể vào một thư mục con); `folder_name` đổi một tên bất kỳ thành tên thư mục hợp lệ |
| `src/original.rs` | `copy_original`: chép nguyên file gốc (RAW) sang thư mục xuất, ghi `.tmp` rồi đổi tên, giữ ngày sửa; không render |
| `src/render.rs` | Chạy `pa-color` CPU full-size theo dải 16 hàng (ảnh xoay 90° đi theo cột trong dải để đọc nguồn liền bộ nhớ), lô 64 điểm ảnh qua đường AVX2, lượng tử 8/16-bit ngay trong vòng lặp (không có bộ đệm f32 toàn ảnh); khôi phục vùng cháy (bước 0), dán miếng vá của các vật đã xoá, làm mịn da theo bản đồ da của ảnh (nếu recipe bật), chỉnh từng vùng (mask người ở `PhotoLayers.person`) và nhân sáng cục bộ (bước 4, mask nội suy theo dải) trước ma trận màu; resize Lanczos3 tuỳ chọn, làm nét đầu ra tuỳ chọn, ghi file nguyên tử (`.tmp` → rename); `render_raw_to_file_timed` trả thêm thời gian từng khâu (`RenderTimings`) |
| `src/metadata.rs` | `MetadataOptions` (trong `ExportProfile`: ghi thông tin máy hay không, tác giả, bản quyền, phần mềm); dựng EXIF từ `RawMetadata` (máy, ống kính, ISO, tốc độ, khẩu, tiêu cự, giờ chụp theo giờ đồng hồ máy ảnh + múi giờ, ColorSpace sRGB, Orientation = 1), gói XMP (`dc:creator`, `dc:rights`, Unicode); nguồn JPEG giữ nguyên EXIF gốc |
| `src/icc.rs` | Profile ICC sRGB v2.1 (~2,5 KB) sinh trong code: primaries D50 Bradford, TRC `curv` 1024 điểm; test đọc lại bằng `moxcms` và chuyển sang sRGB chuẩn là phép đồng nhất |
| `src/ifd.rs` | Bộ dựng IFD TIFF little-endian (sắp tag, giá trị dài ra vùng dữ liệu, offset chẵn), dùng chung cho EXIF và TIFF |
| `src/tiff.rs` | Ghi TIFF 16-bit không nén, strip 64 hàng, kèm EXIF, ICC (tag 34675), XMP (tag 700); thay `TiffEncoder` của `image` vốn không ghi được EXIF |
| `src/jpeg.rs` | Encode JPEG song song: cắt dải 256 hàng (bội số MCU: 8 px với 4:4:4 từ q90, 16 px với 4:2:0 dưới q90), encode từng dải với restart interval bằng số MCU của dải, ghép header + dữ liệu entropy + `RSTn`; trùng từng byte với encode một luồng cùng interval |
| `examples/README.md` | Danh sách công cụ đo và kiểm tra trong `examples/` |
| `examples/color_bench.rs` | Benchmark riêng khâu màu (bản vô hướng làm chuẩn): hướng gốc / xoay 90° theo cột / theo dải, nội suy LUT 65³/33³/17³, LUT không rẽ nhánh (kiểm trùng bit) |
| `examples/effects_look.rs` | Xuất RAW thật ở vài mức Độ trong, khử nhiễu, viền, hạt phim để soi bằng mắt; in ISO và thời gian khâu màu |
| `examples/export_bench.rs` | Benchmark xuất trên bộ RAW mẫu: thời gian từng khâu (tuần tự, bỏ bằng `--no-seq`) và thông lượng + mức dùng CPU (Windows) khi chạy K ảnh đồng thời; `--sharpen screen\|glossy\|matte` bật làm nét đầu ra, `--zones` bật Highlights / Shadows / Whites / Blacks |
| `examples/base_look.rs` | Nền phơi sáng và mức giống JPEG của máy trên một thư mục RAW; `--dump` ghi số liệu để hiệu chỉnh đường cong |
| `examples/zone_check.rs` | So preview (ảnh làm việc nửa cỡ) với bản xuất full-size trên RAW thật bằng ΔE2000, gồm các recipe kéo mạnh Highlights / Shadows; `--dump <thư mục>` ghi ảnh để xem bằng mắt |
| `src/sharpen.rs` | Làm nét đầu ra (`OutputSharpen`: nơi xem Màn hình / Giấy bóng / Giấy mờ × mức Nhẹ / Chuẩn / Cao) sau resize, trước encode: unsharp mask trên luma Rec.709 (cùng delta cho R, G, B nên không viền màu), ngưỡng mềm 1/255, bán kính theo pixel đầu ra; song song theo dải 64 hàng, vòng đệm 2r+1 hàng mờ ngang vừa L2, nhánh AVX2 chọn lúc chạy (trùng bit bản SSE2) |
| `src/crop.rs` | `CropMap`: ánh xạ điểm ảnh xuất → nguồn theo `recipe.crop` trên ảnh đã xoay EXIF (cắt thẳng: sao chép đúng pixel; có xoay: nội suy song tuyến), khớp `@photo-auto/gl-pipeline` `crop.ts`; kích thước file xuất = kích thước vùng cắt; `source_uv` cho vị trí trên ảnh chưa cắt để tra mask tông |
| `src/error.rs` | Kiểu lỗi `RenderError` |

## Phụ thuộc

- `pa-raw` (unpack LibRaw), `pa-color` (pipeline màu CPU).
- `jpeg-encoder` (MIT/Apache-2.0, feature `simd`: AVX2 tự phát hiện lúc chạy) để encode JPEG, nhanh hơn encoder của `image`.
- `image` (resize Lanczos3, đọc JPEG đầu vào và EXIF của nó), `rayon`.
- `chrono` (MIT/Apache-2.0, chỉ feature `clock`): đổi giờ chụp về giờ địa phương cho EXIF.
- Chỉ cho test: `moxcms` (BSD-3/Apache-2.0, vốn đã là phụ thuộc của `image`) để đọc lại profile ICC; `serde_json` để kiểm dạng JSON của `OutputSharpen`.

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-render
```

Đo tốc độ xuất (kết quả: [docs/reports/phase-2-export-bench.md](../../docs/reports/phase-2-export-bench.md)):

```powershell
cargo run -p pa-render --release --example export_bench -- D:\dev\raw-samples\pixls --max 25 --jobs 1,2,3
```
