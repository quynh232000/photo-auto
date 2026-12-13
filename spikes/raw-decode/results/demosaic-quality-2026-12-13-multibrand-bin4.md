# Chất lượng demosaic — 2026-12-13-multibrand-bin4

Ảnh chuẩn = ảnh RAW thật gộp 2×2 (đủ R, G, B mỗi điểm), đã nhân WB as-shot, cắt ở mức trắng. Ghép lại thành mosaic RGGB rồi cho từng thuật toán dựng lại. So sau ma trận camera → sRGB, bỏ viền 8 px.

Lưu ý: ảnh gộp 2×2 mịn hơn ảnh thật (đã lọc thông thấp), nên số tuyệt đối đẹp hơn thực tế; thứ hạng giữa các thuật toán mới là điều đáng tin.

Ảnh (10): pixls/Canon-EOS_5D_Mark_IV/EOS_5D_Mark_IV_1.CR2 (Canon EOS 5D Mark IV) · pixls/Canon-EOS_R6/EOS_R6_1.CR3 (Canon EOS R6) · pixls/Leica-Q2/Q2_1.DNG (Leica Q2) · pixls/Nikon-D850/D850_2.NEF (Nikon D850) · pixls/Nikon-Z_6_2/Z_6_2_2.NEF (Nikon Z 6_2) · pixls/Nikon-Z_7_2/Z_7_2_2.NEF (Nikon Z 7_2) · pixls/Panasonic-DC-S5/DC-S5_1.RW2 (Panasonic DC-S5) · pixls/Sony-ILCE-7M4/ILCE-7M4_1.ARW (Sony ILCE-7M4) · pixls/Sony-ILCE-7RM3/ILCE-7RM3_1.ARW (Sony ILCE-7RM3) · pixls/Sony-ILCE-7RM5/ILCE-7RM5_1.ARW (Sony ILCE-7RM5)

| Thuật toán | CPSNR dB (TB) | CPSNR dB (min) | ΔE2000 TB | ΔE2000 P99 (TB các ảnh) | ΔE2000 P99 (max) |
|---|---:|---:|---:|---:|---:|
| bilinear (tự viết) | 32.59 | 22.47 | 3.510 | 20.29 | 37.47 |
| MHC (tự viết), mosaic đã WB | 34.16 | 24.06 | 2.998 | 17.05 | 34.50 |
| MHC (tự viết), mosaic chưa WB | 32.09 | 23.19 | 3.682 | 20.16 | 35.01 |
| LibRaw linear | 32.59 | 22.47 | 3.510 | 20.29 | 37.47 |
| LibRaw VNG | 35.37 | 26.02 | 2.670 | 15.89 | 31.14 |
| LibRaw PPG | 35.47 | 25.02 | 2.804 | 15.88 | 33.14 |
| LibRaw AHD | 35.67 | 25.72 | 2.688 | 15.01 | 31.31 |
| LibRaw DCB | 35.00 | 24.22 | 2.949 | 16.41 | 34.04 |
| LibRaw DHT | 36.62 | 25.62 | 2.565 | 14.86 | 32.83 |
| LibRaw AAHD | 34.65 | 25.08 | 2.870 | 16.08 | 32.23 |
