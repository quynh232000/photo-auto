# Phase 2: đo tốc độ xuất full-size

Ngày đo: 2026-12-14. Máy: dev box (laptop i5-10300H 4 nhân / 8 luồng, 16 GB, Windows). Máy tham chiếu (8 nhân) chưa đo.

Công cụ: `crates/pa-render/examples/export_bench.rs` (`render_raw_to_file_timed`). Recipe kiểu preset cưới (WB, EV, contrast, curve, HSL, vibrance), JPEG q92 full-size, không resize. Bộ ảnh `D:\dev\raw-samples\pixls`: 24 file, 16 dòng máy, 20–61 MP (trung bình 36,9 MP). Số liệu từng file: [data/export-bench-2026-12-14-dev-pixls.csv](data/export-bench-2026-12-14-dev-pixls.csv).

## Kết quả trước tối ưu (baseline)

Mục tiêu (01-architecture): ≥ 1 ảnh/s @45 MP trên máy 8 nhân, tương đương khoảng 0,5 ảnh/s trên máy dev.

| Lượt | Kết quả | So với mục tiêu máy dev |
| --- | --- | --- |
| Tuần tự | 0,15 ảnh/s (6,5 s/ảnh, trung bình 36,9 MP) | |
| 1 ảnh đồng thời | 0,09 ảnh/s @45 MP (4,2 MP/s) | |
| 2 ảnh đồng thời | 0,11 ảnh/s @45 MP (4,9 MP/s) | |
| 3 ảnh đồng thời | **0,13 ảnh/s @45 MP** (6,0 MP/s) | **thiếu ~4×** |

Lượt "1 ảnh đồng thời" chậm hơn lượt tuần tự (cùng cách chạy) vì laptop hạ xung khi nóng sau vài phút chạy liên tục. Số đo trên máy này nên coi là cận dưới.

## Thời gian từng khâu (lượt tuần tự, trung bình mỗi ảnh)

| Khâu | Thời gian | Tỉ trọng | Tốc độ | Ghi chú |
| --- | --- | --- | --- | --- |
| Unpack (LibRaw) | 548 ms | 8% | | đơn luồng; RAF/NEF/CR2/ORF nén chậm nhất (0,6–1,0 s) |
| Demosaic | 812 ms | 13% | 45 MP/s | MHC 5×5; mỗi mẫu đều kẹp biên + `match` mẫu CFA |
| **Màu (`pa-color` CPU)** | **3 433 ms** | **53%** | **11 MP/s** | 9 `powf` + 3 `log2`/`exp2` mỗi điểm ảnh, f32 vô hướng; gồm cả nướng LUT 65³ |
| Resize | 40 ms | 1% | | không resize trong lượt này (chỉ lượng tử hoá 8-bit) |
| **Encode JPEG + ghi** | **1 657 ms** | **26%** | ~22 MP/s | encoder của crate `image`, đơn luồng |

## Kết luận baseline và hướng tối ưu

Nút cổ chai là khâu màu (53%) và encode JPEG (26%), đúng như rủi ro đã ghi ở Phase 2 (D3: ~17 MP/s phần màu). Thứ tự tối ưu đề xuất:

1. **Màu:** thay hàm truyền (`powf`, `log2`/`exp2`) bằng bảng tra 1D có nội suy, gộp contrast + Reinhard thành một hàm theo kênh, tách xoay ảnh khỏi vòng lặp điểm ảnh. Kiểm chứng bằng golden test (sai lệch với GPU vẫn phải trong ngưỡng ADR-03). Mục tiêu ≥ 60 MP/s trên máy dev.
2. **Encode:** encoder JPEG nhanh hơn (SIMD) hoặc libjpeg-turbo. Mục tiêu nhanh gấp 2–3×.
3. **Demosaic:** nhánh nhanh cho vùng trong (không kẹp biên, không `match` mỗi mẫu). Mục tiêu ≥ 150 MP/s.
4. **Chạy chồng ảnh:** cho unpack (đơn luồng) của ảnh sau chạy song song với màu/encode của ảnh trước.

Ước tính sau bước 1–3: khoảng 2 s/ảnh 37 MP trên máy dev, tức khoảng 0,4 ảnh/s @45 MP tuần tự, và có thể đạt 0,5 ảnh/s khi chạy chồng ảnh. Cần đo lại sau mỗi bước.

## Sau tối ưu bước 1–3 (2026-12-14, cùng máy, cùng bộ ảnh)

| Bước | Thay đổi | CSV |
| --- | --- | --- |
| 1a | Màu: hàm truyền (contrast + Reinhard, gamma, sRGB OETF) thành bảng tra 1D có nội suy (`TransferLut`, 1024 mẫu mỗi quãng tám); gộp ma trận camera→Rec.2020 với WB/EV thành một ma trận | [color-lut](data/export-bench-2026-12-14-dev-pixls-color-lut.csv) |
| 1b | Màu: nội suy tứ diện LUT 65³ miền `[0,1]` (`Lut3D::sample_tetrahedral_unit`) không chia, không `floor`, chỉ số phẳng: 15,4 → 27,9 MP/s mỗi luồng | [color-tetra](data/export-bench-2026-12-14-dev-pixls-color-tetra.csv) |
| 2 | Encode: crate `jpeg-encoder` (SIMD AVX2) thay encoder của `image` | [jpeg-encoder](data/export-bench-2026-12-14-dev-pixls-jpeg-encoder.csv) |
| 3 | Demosaic: nhánh nhanh cho vùng trong (đọc hàng dạng slice, WB tra theo vị trí trong mẫu, X-Trans dùng bảng hệ số 36 vị trí); sửa lỗi biên (xem dưới) | [demosaic](data/export-bench-2026-12-14-dev-pixls-demosaic.csv) |

Thời gian trung bình mỗi ảnh (lượt tuần tự, 36,9 MP):

| Khâu | Baseline | Sau 1a | Sau 1b | Sau 2 | Sau 3 |
| --- | --- | --- | --- | --- | --- |
| Unpack | 548 ms | | 522 ms | 531 ms | 533 ms |
| Demosaic | 812 ms (45 MP/s) | | 792 ms | 416 ms* | **107 ms** (343 MP/s) |
| Màu | 3 433 ms (11 MP/s) | 999 ms (37 MP/s) | 855 ms (43 MP/s) | 840 ms (44 MP/s) | 836 ms |
| Resize | 40 ms | | 40 ms | 40 ms | 41 ms |
| Encode JPEG | 1 657 ms | | 1 647 ms | **628 ms** | 626 ms |
| **Tổng** | 6,5 s | 3,98 s | 3,86 s | 2,46 s | **2,14 s** |

\* Demosaic không đổi code giữa lượt 1b và 2; chênh lệch do máy hạ xung khi nóng (lượt 2 chạy khi máy nguội hơn). Số demosaic trước bước 3 dao động ±50%.

Thông lượng (ước tính @45 MP):

| Số ảnh đồng thời | Baseline | Sau 1b | Sau 2 | Sau 3 |
| --- | --- | --- | --- | --- |
| 1 | 0,09 | 0,16 | 0,33 | 0,38 |
| 2 | 0,11 | 0,30 | 0,43 | 0,52 |
| 3 | 0,13 | 0,34 | 0,46 | **0,57** |

**Đạt mục tiêu máy dev (~0,5 ảnh/s @45 MP) khi chạy 2–3 ảnh đồng thời.** Nhanh hơn baseline 4,4×. Tỉ trọng hiện tại: màu 39%, encode 29%, unpack 25% (đơn luồng), demosaic 5%. Mục tiêu gốc ≥ 1 ảnh/s trên máy tham chiếu 8 nhân cần đo trên máy đó.

Kiểm chứng:

- Demosaic (`pa-render`): test ảnh một màu cho cả 4 kiểu mẫu Bayer và X-Trans, gồm cả viền ảnh; test nhánh nhanh trùng nhánh biên trên ảnh ngẫu nhiên (sai số ≤ 1e-5).
- Golden test ADR-03 (`pnpm test:golden`, Intel UHD): 11/11 ca ĐẠT, số ΔE không đổi so với trước tối ưu (mean ≤ 0,003, max ≤ 1,14).
- `pa-color`: test `fast_path_matches_exact_within_16bit` (200k mẫu: sai số ≤ 4e-6 trong dải thường, ≤ 1e-4 với HDR rất gắt) và `unit_fast_path_matches_general_sampler` (50k mẫu, ≤ 1e-5).
- Chất lượng JPEG (một ảnh ILCE-7M4 33 MP, PSNR so với ảnh 8-bit gốc):

| Quality | `image` (cũ) | `jpeg-encoder` (mới) |
| --- | --- | --- |
| 85 | 6,68 MB · 39,0 dB · 1,46 s | 5,26 MB · 37,0 dB · 0,33 s |
| 92 | 9,92 MB · 40,7 dB · 1,58 s | 10,16 MB · 40,8 dB · 0,57 s |
| 95 | 13,47 MB · 42,2 dB · 1,66 s | 13,88 MB · 42,2 dB · 0,61 s |

Ở q92/q95 (preset giao khách) chất lượng tương đương, file lớn hơn 2–3%. Ở q85 file nhỏ hơn 21%, PSNR thấp hơn 2 dB: `jpeg-encoder` dùng 4:2:0 dưới q90 và 4:4:4 từ q90 (phát hiện ở bước 6; nay đặt tường minh trong `pa-render/src/jpeg.rs`). Nếu cần, chỉnh lại thang quality cho preset mạng xã hội.

## Lỗi biên demosaic (đã sửa ở bước 3)

- Bayer: điểm ngoài ảnh trước đây được kẹp về điểm biên, mang sai kênh màu, nên 2 px sát mép bị lệch màu (test `bayer_mhc_preserves_uniform_color` trượt). Nay phản chiếu kiểu reflect-101 (`-1 → 1`), giữ đúng kênh.
- X-Trans: ở góc ảnh cửa sổ 3×3 có thể chỉ toàn G, nên R/B bằng 0 (điểm tối ở góc). Nay mở rộng ra 5×5 cho kênh bị thiếu.

## Bước 4: chạy chồng ảnh (2026-12-19, cùng máy, cùng bộ ảnh)

Ý tưởng ban đầu: cho unpack (đơn luồng) của ảnh sau chạy song song với màu/encode của ảnh trước. Từ khi hàng đợi xuất chạy mỗi ảnh một job, tối đa 3 job cùng lúc (`EXPORT_CONCURRENCY`), các khâu đơn luồng (unpack, encode) của ảnh này đã tự chồng lên khâu song song (demosaic, màu) của ảnh khác. Đo lại để xem còn dư địa không. `export_bench --no-seq` in thêm mức dùng CPU = thời gian CPU của tiến trình / (thời gian thực × 8 luồng):

| Ảnh đồng thời | ảnh/s (37 MP TB) | ≈ ảnh/s @45 MP | CPU |
| --- | --- | --- | --- |
| 2 | 0,65 | 0,54 | 68% |
| 3 | 0,78 | 0,64 | 84% |
| 4 | 0,78 | 0,64 | 88% |

(Số lượt này cao hơn bảng "Sau 3" ở trên, 0,57 → 0,64 @45 MP, dù code render không đổi: máy nguội hơn. Dao động do hạ xung cỡ ±10%.)

**Kết luận:** từ 3 lên 4 ảnh thông lượng không tăng, CPU 84–88% (4 nhân vật lý / 8 luồng HT gần như bão hoà). Chồng khâu chỉ có ích khi CPU còn rảnh, nên trên máy dev **không làm pipeline chồng khâu riêng**: 3 job đồng thời đã đạt mục đích đó. Muốn nhanh hơn phải giảm khối lượng tính.

**CPU đi đâu** (lượt tuần tự 6 ảnh, 28,6 MP TB): dựng pipeline (nướng LUT 65³) chỉ 34 ms/ảnh; phần tính theo điểm ảnh 50 MP/s trên 8 luồng, tức khoảng 160 ns cho mỗi điểm ảnh mỗi luồng, quá chậm so với số phép tính (2 phép nhân ma trận, 9 lần tra bảng 1D, 1 lần nội suy tứ diện). Ước tính từ lượt K=3, khâu màu chiếm khoảng 3/4 thời gian CPU mỗi ảnh. Giả thuyết cần kiểm chứng: thiếu cache, vì LUT 65³ f32 nặng 3,3 MB mỗi ảnh, 3 ảnh đồng thời gần 10 MB, vượt L3 8 MB của máy dev. Hướng thử: lưu LUT nướng dạng u16 (1,6 MB), đo bằng profiler trước khi sửa.

Mục tiêu máy 8 nhân (≥ 1 ảnh/s @45 MP) vẫn cần đo trên máy tham chiếu; ở đó khâu đơn luồng chiếm tỉ trọng lớn hơn nên số ảnh đồng thời tối ưu có thể khác 3.

## Bước 5: tối ưu khâu màu (2026-12-19, cùng máy, cùng bộ ảnh)

Đo riêng khâu màu bằng `examples/color_bench.rs` (8 ảnh, 8 luồng, MP/s):

| Đo | MP/s |
| --- | --- |
| Vòng lặp màu đầy đủ (vô hướng), ảnh ngang | 53 |
| Như trên, ảnh xoay 90° đọc nguồn theo cột | 38 |
| Như trên, xoay 90° theo dải 16 hàng | 53 |
| Chỉ nội suy LUT 65³ / 33³ / 17³ | 145 / 153 / 148 |
| Chỉ LUT 65³: rẽ nhánh / không rẽ nhánh (cùng lượt đo) | 141 / 167 |

- **Giả thuyết thiếu cache do LUT 65³: sai.** Đổi cỡ LUT gần như không đổi tốc độ; LUT 3D chỉ chiếm ~1/3 khâu màu.
- **Ảnh dọc chậm hơn 35%** vì mỗi hàng đích đọc một cột nguồn. Sửa: chia dải 16 hàng, đi theo cột trong dải.
- **Nội suy tứ diện rẽ nhánh** (chọn 1 trong 6 tứ diện) bị đoán nhánh sai trên ảnh có nhiễu. Bản không rẽ nhánh (sắp bằng min/max) nhanh hơn 18%, trùng bit.
- Phần còn lại (2 ma trận + 9 lần tra bảng 1D, vô hướng) là phần lớn nhất.

Thay đổi (kết quả số **trùng bit** với trước, test `simd_matches_scalar_bitwise` trên 200k đầu vào gồm âm, 0, < 2^-24, > 2^12, ±∞):

1. Vòng lặp màu theo dải 16 hàng; ảnh xoay đi theo cột trong dải.
2. Lượng tử 8/16-bit ngay trong vòng lặp: bỏ bộ đệm f32 toàn ảnh (444 MB với ảnh 37 MP, ~1,3 GB khi 3 ảnh đồng thời) và một lượt đọc/ghi.
3. Bảng gamma và bước 12 lập tới 2 thay vì 1: điểm ảnh bị cắt đúng về 1,0 (cháy sáng, váy trắng) tra bảng thay vì `powf`.
4. Nội suy tứ diện không rẽ nhánh.
5. Đường AVX2 (`pa-color/src/simd.rs`, phát hiện lúc chạy): 8 điểm ảnh một lần, bảng 1D và LUT 3D đọc bằng `vgatherdps`, cùng thứ tự phép tính, không FMA. Chỉ số luôn kẹp trong bảng trước khi gather.

Kết quả toàn quy trình (`export_bench`, 24 ảnh, CSV: [simd](data/export-bench-2026-12-19-dev-pixls-simd.csv)):

| Khâu (tuần tự, TB 36,9 MP) | Trước | Sau |
| --- | --- | --- |
| Unpack | 544 ms | 502 ms |
| Demosaic | 101 ms | 97 ms |
| **Màu** | 864 ms (43 MP/s) | **341 ms (108 MP/s)** |
| Encode JPEG | 619 ms | 599 ms |
| **Tổng** | 2,13 s | **1,54 s** |

| Ảnh đồng thời | Trước (≈ @45 MP) | Sau (≈ @45 MP) | CPU sau |
| --- | --- | --- | --- |
| 3 | 0,57–0,64 | **0,91** | 69% |
| 4 | 0,61–0,64 | 0,88 | 71% |

Golden test ADR-03 vẫn ĐẠT 11/11, số ΔE không đổi (mean ≤ 0,003, max ≤ 1,14).

**Nút cổ chai mới:** hai khâu đơn luồng, unpack LibRaw (33%) và encode JPEG (39%). CPU chỉ còn 69–71% nên không còn bão hoà; tăng K không giúp, nhiều khả năng do băng thông bộ nhớ hoặc hạ xung. Hướng tiếp: encode JPEG song song theo dải (restart marker), đo trên máy tham chiếu 8 nhân.

## Bước 6: encode JPEG song song (2026-12-19, cùng máy, cùng bộ ảnh)

`pa-render/src/jpeg.rs`: cắt ảnh thành dải 256 hàng, encode từng dải song song (rayon) bằng `jpeg-encoder` với restart interval bằng đúng số MCU của dải, rồi ghép: header của dải đầu (sửa chiều cao SOF0) + dữ liệu entropy các dải + `RST0..7` xen giữa + EOI. Sau `RSTn` bộ giải mã đặt lại DC predictor và căn byte, nên file ghép **trùng từng byte** với encode một luồng có cùng restart interval (test `parallel_matches_single_thread_bytes`, cả 4:4:4 và 4:2:0, kích thước lẻ). Phí: ~3 byte mỗi dải (~70 byte cho ảnh 45 MP).

Tuần tự (CSV: [jpeg-par](data/export-bench-2026-12-19-dev-pixls-jpeg-par.csv)):

| Khâu (TB 36,9 MP) | Bước 5 | Bước 6 |
| --- | --- | --- |
| Unpack | 502 ms | 496 ms |
| Demosaic | 97 ms | 89 ms |
| Màu | 341 ms | 304 ms |
| **Encode JPEG** | 599 ms | **156 ms** |
| **Tổng / ảnh** | 1,54 s | **1,05 s** |

Thông lượng, đo A/B xen kẽ 3 lượt mỗi bản (cùng exe, chỉ khác encode một luồng / song song), ảnh/s quy về 45 MP:

| Ảnh đồng thời | Encode một luồng | Encode song song |
| --- | --- | --- |
| 3 | 0,90 / 0,94 / 0,94 (CPU 67–72%) | 0,91 / 1,07 / 1,03 (CPU 73–87%) |
| 4 | 0,92 / 0,99 / 1,03 | 1,05 / 1,06 / 1,07 (CPU 85–88%) |

- Thông lượng hàng loạt tăng ~8%: encode song song không bớt công CPU, chỉ lấp phần CPU còn trống. CPU nay 83–88%, gần bão hoà.
- Độ trễ một ảnh giảm 32% (1,54 → 1,05 s), có lợi khi xuất ít ảnh hoặc xuất thử.
- Kết quả dao động ±10% giữa các lượt vì máy dev là laptop (nhiệt độ, chế độ nguồn); một lượt bất thường (CPU 7%, 392 s) bị loại. Giữ `EXPORT_CONCURRENCY = 3`: K=4 chỉ nhỉnh hơn mà tốn thêm một ảnh trong RAM.

**Nút cổ chai còn lại:** unpack LibRaw đơn luồng (47% thời gian tuần tự). Khi chạy đồng thời, các unpack đã chồng lên khâu khác nên giới hạn thực tế giờ là tổng công CPU. Còn lại: đo máy tham chiếu 8 nhân, chạy tiêu chí 1 000 ảnh.

## Bước 7: chi phí của khôi phục vùng cháy và Highlights / Shadows (2026-12-22, cùng máy)

8 file đầu của bộ `pixls` (trung bình 31,5 MP), JPEG q92, đo xen kẽ hai lượt mỗi bản khi máy rảnh. "Có bước 4" là `export_bench --zones`: Highlights −40, Shadows +30, Whites +10, Blacks −10.

| | Không bước 4 | Có bước 4 |
| --- | --- | --- |
| Tuần tự, ms/ảnh | 1035 / 1029 | 1071 / 1076 (**+4%**) |
| Trong đó khâu màu | 329 / 327 ms | 405 / 406 ms (mask 22–23 ms) |
| 3 ảnh đồng thời, ảnh/s | 1,25 / 1,24 | 1,16 / 1,17 (**−6%**) |
| ≈ ảnh/s @45 MP | 0,87 / 0,87 | 0,81 / 0,82 |
| CPU | 86–89% | 92% |

Khôi phục vùng cháy chạy trong cả hai cột, khoảng 3 ns/điểm ảnh/luồng: điểm không cháy chỉ tốn ba phép so sánh. Không so trực tiếp với bảng ở bước 6 vì khác số ảnh.

Bản đầu của bước 4 chậm hơn 20–25%. Ba thay đổi giảm chi phí mà không đổi kết quả:

1. Nội suy mask theo dải 16 hàng (`MaskBand`): 25–28 → 5,3 ns/điểm ảnh/luồng.
2. Khi dựng mask chỉ lấy khoảng 6 mẫu mỗi trục cho một ô lưới. Ảnh 45 MP: ~105 → 20 ms.
3. Ảnh dọc đọc nguồn theo cột: 38–51 → 21–25 ms.

## Lỗi phát hiện khi đọc code (đã sửa)

`apps/desktop/src-tauri/src/export.rs` từng luôn truyền `None` cho LUT sáng tạo, nên file xuất bỏ qua LUT `.cube` dù preview có LUT. Đã sửa (2026-12-19): kho LUT theo nội dung, job xuất tra LUT theo `lut_ref.hash`.
