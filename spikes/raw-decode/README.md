# Spike D1 — raw-decode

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

## Còn thiếu để D1 xong

- [ ] Thêm ≥ 9 dòng máy (Canon CR3/CR2, Nikon NEF, Fujifilm RAF X-Trans, DNG…): kiểm tra đọc được và kích thước JPEG nhúng từng hãng.
- [ ] 1–2 file trong `D:\dev\raw-samples\thư mục có dấu tiếng Việt\` (đường dẫn Unicode; đã kiểm thủ công ở A10).
- [ ] Đo "chỉ unpack + demosaic" (dùng `raw2image` + demosaic, không chạy phần màu của LibRaw) để xác nhận ước lượng ở mục 2.
- [ ] Đo lại trên Mac M-series (D5).
