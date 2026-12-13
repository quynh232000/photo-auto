# Chất lượng demosaic — 2026-12-13-multibrand

Ảnh chuẩn = ảnh RAW thật gộp 2×2 (đủ R, G, B mỗi điểm), đã nhân WB as-shot, cắt ở mức trắng. Ghép lại thành mosaic RGGB rồi cho từng thuật toán dựng lại. So sau ma trận camera → sRGB, bỏ viền 8 px.

Lưu ý: ảnh gộp 2×2 mịn hơn ảnh thật (đã lọc thông thấp), nên số tuyệt đối đẹp hơn thực tế; thứ hạng giữa các thuật toán mới là điều đáng tin.

Ảnh (10): pixls/Canon-EOS_5D_Mark_IV/EOS_5D_Mark_IV_1.CR2 (Canon EOS 5D Mark IV) · pixls/Canon-EOS_R6/EOS_R6_1.CR3 (Canon EOS R6) · pixls/Leica-Q2/Q2_1.DNG (Leica Q2) · pixls/Nikon-D850/D850_2.NEF (Nikon D850) · pixls/Nikon-Z_6_2/Z_6_2_2.NEF (Nikon Z 6_2) · pixls/Nikon-Z_7_2/Z_7_2_2.NEF (Nikon Z 7_2) · pixls/Panasonic-DC-S5/DC-S5_1.RW2 (Panasonic DC-S5) · pixls/Sony-ILCE-7M4/ILCE-7M4_1.ARW (Sony ILCE-7M4) · pixls/Sony-ILCE-7RM3/ILCE-7RM3_1.ARW (Sony ILCE-7RM3) · pixls/Sony-ILCE-7RM5/ILCE-7RM5_1.ARW (Sony ILCE-7RM5)

| Thuật toán | CPSNR dB (TB) | CPSNR dB (min) | ΔE2000 TB | ΔE2000 P99 (TB các ảnh) | ΔE2000 P99 (max) |
|---|---:|---:|---:|---:|---:|
| bilinear (tự viết) | 34.24 | 23.62 | 3.274 | 17.52 | 36.55 |
| MHC (tự viết), mosaic đã WB | 34.27 | 23.60 | 3.181 | 16.38 | 36.61 |
| MHC (tự viết), mosaic chưa WB | 32.67 | 22.77 | 3.725 | 19.56 | 38.49 |
| LibRaw linear | 34.24 | 23.62 | 3.273 | 17.52 | 36.55 |
| LibRaw VNG | 35.35 | 25.04 | 2.910 | 14.95 | 32.66 |
| LibRaw PPG | 35.17 | 24.66 | 3.034 | 15.59 | 34.81 |
| LibRaw AHD | 35.33 | 24.96 | 2.943 | 14.92 | 33.19 |
| LibRaw DCB | 35.11 | 24.45 | 3.097 | 15.94 | 35.51 |
| LibRaw DHT | 35.64 | 24.87 | 2.913 | 15.39 | 33.98 |
| LibRaw AAHD | 34.66 | 24.59 | 3.089 | 15.78 | 33.73 |
