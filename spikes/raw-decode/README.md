# Spike D1 — raw-decode (kèm D1b, D3a)

Kiểm chứng LibRaw (qua FFI Rust) cho Phase 0: lấy embedded JPEG, giải mã half-size và full-size, tốc độ nhập ảnh.
Tiêu chí: [03-planning.md § Phase 0](../../docs/design/03-planning.md#phase-0--spike-kỹ-thuật-23-tuần).

## Chạy

Yêu cầu môi trường theo [dev-setup.md](../../docs/guides/dev-setup.md) (Rust, LLVM, vcpkg + LibRaw).

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\raw-decode'   # build output on D:
cargo build --release
# Đo đầy đủ: preview, nhập song song, half-size (20 file), full-size (5 file + song song)
& D:\dev\target\raw-decode\release\raw-decode.exe D:\dev\raw-samples --half 20 --full 5 --label <ngày>-<máy> --out results
# So sánh thuật toán demosaic full-size
& D:\dev\target\raw-decode\release\raw-decode.exe D:\dev\raw-samples --demosaic-bench 4 --label <ngày>-<máy> --out results
```

Chương trình chỉ đọc file RAW. DLL của vcpkg được build script copy cạnh file `.exe`.

## Kết quả lần 1 (2026-12-13)

Máy: Intel i5-10300H (4 nhân / 8 luồng), 16 GB RAM, SSD. Bộ mẫu: 368 file Sony ILCE-7M3 (24 MP).
Chi tiết: [raw-decode](./results/raw-decode-2026-12-13-win-i5-10300h.md) · [demosaic](./results/demosaic-2026-12-13-win-i5-10300h.md) · [CSV từng file](./results/raw-decode-2026-12-13-win-i5-10300h.csv).

| Thao tác | Ngân sách | Đo được | Kết quả |
|---|---|---|---|
| Embedded preview (open + thumb) | ≤ 50 ms | trung vị 0,8 ms · P95 1,7 ms | ✅ dư rất nhiều |
| Nhập + thumbnail 320 px, song song | ≥ 30 ảnh/s | 128 ảnh/s (cache ấm) | ✅ |
| Mở Develop cache nguội (half-size) | < 1,2 s @45 MP | P95 526 ms @24 MP → ~0,98 s @45 MP | ✅ sát |
| Xuất: giải mã full-size song song (AHD) | ≥ 1 ảnh/s @45 MP | 0,99 ảnh/s @24 MP → ~0,54 ảnh/s @45 MP | ❌ |

**Đọc kết quả:**
1. **Đọc file và lấy ảnh nhúng không phải nút thắt.** Phần tốn thời gian khi nhập là decode JPEG (16 ms) và resize (10 ms); vẫn dư 4 lần ngân sách.
2. **Full-size chậm vì `dcraw_process` của LibRaw**, không phải vì đọc RAW: `unpack` chỉ ~125 ms. Bỏ demosaic (linear) vẫn còn ~900 ms → khoảng 800 ms là các bước màu/hậu xử lý đơn luồng của LibRaw.
3. **Demosaic PPG tốn 29% thời gian so với AHD**; DCB, DHT, AAHD chậm hơn AHD.
4. **Song song chỉ tăng ~3,6×** trên 4 nhân vật lý (8 luồng): ước lượng "1 ảnh × số luồng" lạc quan gấp đôi. Luôn đo song song thật.
5. **JPEG nhúng của Sony A7 III là 1616×1080** cho cả 368 file → nhỏ hơn preview 2048 px mục tiêu.

**Đề xuất (ghi vào docs, chờ D3 xác nhận chất lượng):**
- LibRaw chỉ làm `unpack` + demosaic. Mọi bước sau demosaic (WB, ma trận màu, tone…) do `pa-color` làm, song song và SIMD, đúng ADR-03.
- Demosaic mặc định: PPG cho preview half-size và xuất thu nhỏ; AHD (hoặc tốt hơn) là tuỳ chọn cho xuất full-res. Chốt sau khi so chất lượng ở D3.

## Kết quả lần 2: đa hãng (2026-12-13)

Bộ mẫu: 24 file CC0 từ raw.pixls.us (16 dòng máy: Canon R5/R6/R6 II/5D IV, Nikon D850/Z6 II/Z7 II, Fujifilm X-T4/X-T5, Sony A7 IV/A7R III/A7R V, Panasonic S5, Leica Q2, Pentax K-1 II, OM-1) + 1 file trong thư mục có dấu tiếng Việt.
Chi tiết: [raw-decode đa hãng](./results/raw-decode-2026-12-13-multibrand-win-i5-10300h.md) · [CSV](./results/raw-decode-2026-12-13-multibrand-win-i5-10300h.csv).

| Thao tác | Ngân sách | Đo được | Kết quả |
|---|---|---|---|
| Đọc được file | mọi dòng máy mẫu | 25/25, kể cả đường dẫn có dấu | ✅ |
| Embedded preview (open + thumb) | ≤ 50 ms | trung vị 8,6 ms · P95 20,5 ms | ✅ |
| Nhập, decode ảnh nhúng **lớn nhất** | ≥ 30 ảnh/s | 16,7 ảnh/s | ❌ |
| Nhập, chọn ảnh nhúng **nhỏ nhất ≥ 320 px** | ≥ 30 ảnh/s | **59,7 ảnh/s** | ✅ |
| Mở Develop cache nguội (half-size LibRaw) | < 1,2 s @45 MP | P95 1,7 s; Fujifilm 1,7–2,7 s | ❌ |
| Xuất: giải mã full-size song song (AHD) | ≥ 1 ảnh/s @45 MP | ~0,24 ảnh/s (Fujifilm 17–28 s/ảnh) | ❌ |

**Phát hiện thêm:**
1. **Nhiều máy nhúng JPEG full-size** (Canon R5 8192 px, Sony A7R V 9504 px, Nikon 8256 px). Decode cả ảnh đó để làm thumbnail là nguyên nhân nhập chậm. Đa số file có thêm ảnh nhúng 640–1620 px; riêng Fujifilm (4416 px), Pentax (7360 px), OM-1 (3200 px) chỉ có ảnh lớn → cần decode JPEG thu nhỏ theo DCT (libjpeg-turbo scale 1/2–1/8). Canon 5D IV: ảnh nhúng 430×284 không phải JPEG → phải lọc theo định dạng.
2. **Preview 2048 px:** hầu hết máy có ảnh nhúng 1616–1620 px hoặc full-size; rất ít máy có đúng ~2048 px.
3. **`unpack` (chỉ đọc dữ liệu RAW, đơn luồng) đã là mức sàn đáng kể:** Fujifilm X-T5 3,35 s, X-T4 1,5 s; NEF/CR2 nén ~0,95 s @45 MP; Sony/Canon R 0,17–0,6 s.
4. **Phần hậu xử lý của LibRaw** vẫn tốn ~680 ms ngay cả với demosaic PPG và tắt ma trận màu/gamma ([so sánh demosaic](./results/demosaic-2026-12-13-win-i5-10300h.md)).

**Hướng xử lý đề xuất** (chờ chủ dự án duyệt, có thể cần spike D1b):

| Vấn đề | Hướng xử lý |
|---|---|
| Nhập chậm do ảnh nhúng lớn | Chọn ảnh nhúng JPEG nhỏ nhất đủ kích thước; nếu chỉ có ảnh lớn thì decode thu nhỏ theo DCT. *(Đã chứng minh phần đầu: 59,7 ảnh/s.)* |
| Mở Develop chậm | Hiện ảnh nhúng ngay (< 150 ms), giải mã RAW chạy nền rồi thay vào. Tạo sẵn ảnh làm việc half-size bằng job nền cho ảnh Pick sau khi lọc, và prefetch ảnh kế tiếp. Ngân sách đổi thành "thấy ảnh < 150 ms, chỉnh được < 1,2 s khi đã cache". |
| `dcraw_process` đơn luồng, chậm | LibRaw chỉ `unpack`. Demosaic tự viết trong Rust, chia ô chạy song song trong một ảnh (SIMD; GPU sau). Ảnh làm việc half-size dùng gộp 2×2 (Bayer) hoặc siêu điểm 3×3 (X-Trans) thay cho demosaic, nhanh và đủ cho preview. |
| `unpack` chậm ở RAF/NEF nén | Build LibRaw với OpenMP (một số bộ giải nén, ví dụ Fujifilm compressed, chạy song song theo dải) và đo lại. |

## Spike D1b: demosaic tự viết + LibRaw OpenMP (2026-12-13)

Chạy: `raw-decode.exe <dir> --d1b --baseline results\raw-decode-…-multibrand-….csv --label <nhãn>`. Đặt biến `D1B_DUMP=<thư mục>` để xuất PNG kiểm tra bằng mắt.
Code: [src/demosaic.rs](./src/demosaic.rs) (gộp 2×2 Bayer, siêu điểm 3×3 X-Trans, Malvar–He–Cutler), [src/d1b.rs](./src/d1b.rs).
Kết quả: [trước OpenMP](./results/d1b-2026-12-13-libraw-noomp.md) · [sau OpenMP](./results/d1b-2026-12-13-libraw-omp.md).

**Cách làm:** LibRaw chỉ `unpack`. Rust tạo mặt phẳng CFA f32 (trừ black level, chuẩn hoá), rồi:
- ảnh làm việc: Bayer gộp 2×2 (½ cạnh), X-Trans siêu điểm 3×3 (⅓ cạnh), song song theo hàng;
- full-size Bayer: Malvar–He–Cutler, song song theo hàng;
- full-size X-Trans: tạm dùng LibRaw Markesteijn 1-pass (`user_qual = 2`).

Đã kiểm bằng mắt (Canon R6, Fujifilm X-T4 có ColorChecker, Nikon Z6 II crop 100%): màu đúng loại, không lệch mẫu CFA, không thấy vân răng cưa.

| Thao tác | Ngân sách | LibRaw nguyên bản | Tự viết, LibRaw không OpenMP | **Tự viết, LibRaw OpenMP** |
|---|---|---|---|---|
| Mở Develop cache nguội, P95 | < 1,2 s | 2,2 s | 1,95 s | **1,13 s ✅** (tối đa 1,34 s: Nikon Z7 II) |
| Xuất @45 MP, 1 ảnh/lần | ≥ 1 ảnh/s | ~0,24 ảnh/s | 0,61 ảnh/s | 0,71 ảnh/s |
| Xuất @45 MP, **3 ảnh cùng lúc** | ≥ 1 ảnh/s | — | — | **1,04 ảnh/s ✅** (chỉ phần giải mã) |
| Fujifilm X-T5 full-size | — | 28,4 s (3-pass) | — | 5,4 s (1-pass) |

**Unpack trước → sau OpenMP:** Fujifilm X-T5 3126 → 853 ms, X-T4 1895 → 672 ms, Canon CR3 (R5/R6) nhanh 2,7–3,3×, Sony nhanh ~1,3×. **NEF (Nikon) và CR2 không đổi** (~1–1,2 s @45 MP): bộ giải nén của hai định dạng này vẫn chạy 1 luồng.

**Kết luận D1b:**
1. **Chốt hướng:** LibRaw (build OpenMP) chỉ `unpack`; mặt phẳng CFA, ảnh làm việc và demosaic full-size do Rust làm. Nhanh gấp 2,6–6× LibRaw AHD.
2. **Ảnh làm việc bằng gộp điểm** (2×2 / 3×3) đủ nhanh (25–85 ms sau unpack). Kích thước: ½ cạnh (Bayer), ⅓ cạnh (X-Trans, vd. X-T5 → 2584 px). Đủ cho canvas 2560 px, trừ máy Bayer dưới 20 MP.
3. **Xuất file chạy 2–3 ảnh cùng lúc** để che thời gian unpack đơn luồng. Đạt ngân sách trên máy 4 nhân, chưa tính toán màu/resize/encode → còn rủi ro, đo lại ở Phase 2.
4. **Còn lại:** NEF/CR2 unpack ~1–1,2 s @45 MP là mức sàn → dựa vào UX (hiện ảnh nhúng trước, cache nền). X-Trans full-size cần demosaic Markesteijn tự viết (song song) → việc của Phase 2. Chất lượng MHC so với AHD → spike D3.
5. **Phân phối:** `raw_r.dll` bản OpenMP cần `VCOMP140.DLL` → bộ cài phải kèm VC++ runtime (Tauri/WiX làm được).
6. **Decode JPEG thu nhỏ bằng `jpeg-decoder`** chỉ nhanh ~2× (vẫn giải mã entropy toàn ảnh). Đủ dùng khi kết hợp chọn ảnh nhúng nhỏ nhất; cân nhắc libjpeg-turbo ở Phase 1.

## Spike D3a: chất lượng demosaic (2026-12-13)

```powershell
# ảnh chuẩn gộp 4×4 (ít nhiễu hơn); bỏ biến môi trường để dùng 2×2
$env:D3_TRUTH_BIN = '4'
& D:\dev\target\raw-decode\release\raw-decode.exe D:\dev\raw-samples\_multi --demosaic-quality 10 --label <nhãn> --out results
# xuất ảnh làm việc Rec.2020 f16 cho spike color-equivalence
& D:\dev\target\raw-decode\release\raw-decode.exe <thư mục RAW> --export-working D:\dev\cache\d3-working --edge 2560 --max 40
```

Cách đo:
1. Lấy ảnh RAW thật, gộp điểm để có ảnh "chuẩn" đủ R, G, B ở mỗi điểm. Nhân WB as-shot và cắt ở mức trắng.
2. Ghép lại thành mosaic RGGB.
3. Cho từng thuật toán dựng lại. Các thuật toán của LibRaw chạy qua `libraw_open_bayer`.
4. So với ảnh chuẩn sau khi đổi sang sRGB (CPSNR, ΔE2000), bỏ viền 8 px.

Đối chứng: bilinear tự viết cho kết quả **trùng khớp** với "LibRaw linear", chứng tỏ cách ghép mosaic, căn vị trí và hiệu chỉnh gain đều đúng.

10 file Bayer, ảnh chuẩn gộp 4×4 ([bảng](results/demosaic-quality-2026-12-13-multibrand-bin4.md); bản gộp 2×2 [ở đây](results/demosaic-quality-2026-12-13-multibrand.md)):

| Thuật toán | CPSNR dB | ΔE2000 TB | ΔE2000 P99 |
|---|---:|---:|---:|
| bilinear | 32,59 | 3,51 | 20,3 |
| **MHC tự viết, mosaic đã WB** | **34,16** | **3,00** | **17,1** |
| MHC tự viết, mosaic **chưa** WB (cách D1b đang làm) | 32,09 | 3,68 | 20,2 |
| LibRaw VNG | 35,37 | 2,67 | 15,9 |
| LibRaw AHD | 35,67 | 2,69 | 15,0 |
| LibRaw DHT | **36,62** | **2,57** | **14,9** |

Kết luận:
- **Phải nhân WB trước khi demosaic.** MHC chạy trên dữ liệu chưa WB còn kém cả bilinear, do giả định tương quan giữa các kênh bị lệch. Sửa ở bản sản phẩm; ADR-12 đã ghi.
- MHC kém AHD ~1,5 dB và kém DHT ~2,5 dB. Đủ cho bản nháp nhanh, nhưng chưa đủ cho file xuất cuối của ảnh cưới (chi tiết vải, tóc). Phase 2: tự viết một thuật toán chất lượng cao (ứng viên: RCD, DHT), đo lại bằng chính bài này.
- Ảnh gộp 2×2 còn nhiễu nên che mất khác biệt: MHC chỉ hơn bilinear 0,03 dB. Từ đây dùng ảnh chuẩn 4×4.

## Còn thiếu để D1 xong

- [x] Thêm dòng máy khác (16 dòng máy CC0 từ raw.pixls.us).
- [x] File trong thư mục có dấu tiếng Việt: đọc được.
- [x] Đo hậu xử lý tối thiểu: còn ~680 ms → xác nhận cần tự làm demosaic.
- [x] D1b: demosaic Rust song song + gộp 2×2 / 3×3; LibRaw OpenMP; decode JPEG thu nhỏ theo DCT.
- [ ] *(Phase 2)* demosaic X-Trans Markesteijn tự viết; demosaic Bayer chất lượng cao (RCD/DHT) thay MHC cho file xuất; đo xuất đầy đủ (gồm màu, resize, encode).
- [ ] Đo lại trên Mac M-series (D5).
