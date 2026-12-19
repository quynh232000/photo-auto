# crates/pa-render

Render full-size và xuất ảnh hàng loạt cho `photo-auto` (Phase 2, ADR-03, ADR-12).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/lib.rs` | Export công khai |
| `src/demosaic.rs` | Demosaic full-size tự viết bằng Rust (Malvar–He–Cutler 5×5 cho Bayer, nội suy X-Trans), nhân WB as-shot trước demosaic; nhánh nhanh cho vùng trong, nhánh biên phản chiếu (Bayer) / kẹp có dự phòng 5×5 (X-Trans) |
| `src/profile.rs` | `ExportProfile`, `ExportFormat` (JPEG / TIFF 16-bit), `ConflictPolicy`; `plan_output_paths` lập tên file cho cả lô một lần (mẫu `{name}` / `{seq}`, trùng tên trong lô luôn thêm `_1`, chính sách trùng chỉ áp với file đã có trên đĩa) |
| `src/render.rs` | Chạy `pa-color` CPU full-size theo dải 16 hàng (ảnh xoay 90° đi theo cột trong dải để đọc nguồn liền bộ nhớ), lô 64 điểm ảnh qua đường AVX2, lượng tử 8/16-bit ngay trong vòng lặp (không có bộ đệm f32 toàn ảnh); resize Lanczos3 tuỳ chọn, ghi file nguyên tử (`.tmp` → rename); `render_raw_to_file_timed` trả thêm thời gian từng khâu (`RenderTimings`) |
| `src/jpeg.rs` | Encode JPEG song song: cắt dải 256 hàng (bội số MCU: 8 px với 4:4:4 từ q90, 16 px với 4:2:0 dưới q90), encode từng dải với restart interval bằng số MCU của dải, ghép header + dữ liệu entropy + `RSTn`; trùng từng byte với encode một luồng cùng interval |
| `examples/color_bench.rs` | Benchmark riêng khâu màu (bản vô hướng làm chuẩn): hướng gốc / xoay 90° theo cột / theo dải, nội suy LUT 65³/33³/17³, LUT không rẽ nhánh (kiểm trùng bit) |
| `examples/export_bench.rs` | Benchmark xuất trên bộ RAW mẫu: thời gian từng khâu (tuần tự, bỏ bằng `--no-seq`) và thông lượng + mức dùng CPU (Windows) khi chạy K ảnh đồng thời |
| `src/error.rs` | Kiểu lỗi `RenderError` |

## Phụ thuộc

- `pa-raw` (unpack LibRaw), `pa-color` (pipeline màu CPU).
- `jpeg-encoder` (MIT/Apache-2.0, feature `simd`: AVX2 tự phát hiện lúc chạy) để encode JPEG, nhanh hơn encoder của `image`.
- `image` (resize Lanczos3, encode TIFF 16-bit, đọc JPEG đầu vào), `rayon`.

## Kiểm tra

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
cargo test -p pa-render
```

Đo tốc độ xuất (kết quả: [docs/reports/phase-2-export-bench.md](../../docs/reports/phase-2-export-bench.md)):

```powershell
cargo run -p pa-render --release --example export_bench -- D:\dev\raw-samples\pixls --max 25 --jobs 1,2,3
```
