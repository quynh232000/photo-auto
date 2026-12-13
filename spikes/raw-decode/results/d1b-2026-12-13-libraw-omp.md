# Spike D1b — demosaic tự viết · `2026-12-13-libraw-omp`

25 file, 25 xử lý được, 8 luồng rayon. Thời gian tính từ sau khi mở file (không gồm `open`). "Tự viết" = LibRaw chỉ `unpack`, phần còn lại bằng Rust song song.

## So với ngân sách

| Thao tác | Ngân sách | LibRaw | Tự viết | Kết quả |
|---|---|---|---|---|
| Mở Develop cache nguội (ảnh làm việc) | < 1200 ms | trung vị 719 · P95 1328 ms | trung vị 598 · P95 1128 ms · máy ≥ 40 MP: tối đa 1338 ms | ✅ đạt |
| Xuất full-size, chỉ giải mã (Bayer) | ≥ 1 ảnh/s @45 MP | (lần 2: ~0,24 ảnh/s) | 32.3 MP/s → **0.72 ảnh/s @45 MP** (song song trong 1 ảnh) | ❌ không đạt |

## Theo dòng máy (ms)

| Dòng máy | MP | CFA | unpack | → mặt phẳng f32 | → ảnh làm việc (kích thước) | **Mở Develop tự viết** | Mở Develop LibRaw | **Full tự viết** | Full LibRaw lần 2 | X-Trans LibRaw 1-pass |
|---|---|---|---|---|---|---|---|---|---|---|
| Canon EOS 5D Mark IV | 30 | Bayer | 985 | 34 | 46 (3372×2251) | **1065** | 1230 | **1654** | 4568 | — |
| Canon EOS R5 | 45 | Bayer | 289 | 44 | 60 (4095×2731) | **393** | 548 | **1022** | 5841 | — |
| Canon EOS R6 | 20 | Bayer | 148 | 25 | 26 (2748×1835) | **199** | 339 | **497** | 2655 | — |
| Canon EOS R6 Mark II | 24 | Bayer | 172 | 21 | 30 (3011×2012) | **224** | 331 | **572** | 3087 | — |
| Fujifilm X-T4 | 26 | XTrans | 672 | 27 | 24 (2082×1390) | **723** | 908 | **—** | 17456 | 3555 |
| Fujifilm X-T5 | 40 | XTrans | 853 | 41 | 33 (2584×1726) | **923** | 1152 | **—** | 28431 | 5398 |
| Leica Q2 | 47 | Bayer | 754 | 47 | 65 (4196×2816) | **866** | 1021 | **1526** | 6447 | — |
| Nikon D850 | 46 | Bayer | 1022 | 49 | 59 (4144×2760) | **1128** | 1378 | **1794** | 6738 | — |
| Nikon Z 6_2 | 24 | Bayer | 638 | 25 | 33 (3032×2020) | **688** | 803 | **1041** | 3506 | — |
| Nikon Z 7_2 | 46 | Bayer | 1208 | 60 | 71 (4144×2760) | **1338** | 1320 | **2004** | 6511 | — |
| OM Digital OM-1 | 20 | Bayer | 782 | 18 | 22 (2610×1956) | **822** | 920 | **1099** | 3066 | — |
| Panasonic DC-S5 | 24 | Bayer | 129 | 22 | 26 (3012×2008) | **178** | 362 | **503** | 3028 | — |
| Pentax K-1 Mark II | 36 | Bayer | 795 | 31 | 42 (3688×2466) | **868** | 1087 | **1393** | 4872 | — |
| Sony ILCE-7M4 | 33 | Bayer | 198 | 28 | 44 (3514×2344) | **269** | 401 | **744** | 4435 | — |
| Sony ILCE-7RM3 | 42 | Bayer | 248 | 37 | 54 (3984×2660) | **334** | 558 | **923** | 5628 | — |
| Sony ILCE-7RM5 | 61 | Bayer | 356 | 55 | 81 (4782×3188) | **492** | 704 | **1343** | 7880 | — |

## JPEG nhúng lớn nhất: decode toàn ảnh vs decode thu nhỏ theo DCT (ms, crate `jpeg-decoder`)

| Dòng máy | Cạnh dài | Toàn ảnh | → ≥ 320 px | → ≥ 2048 px |
|---|---|---|---|---|
| Canon EOS 5D Mark IV | 6720 | 188 | 88 | 111 |
| Canon EOS R5 | 8192 | 239 | 94 | 104 |
| Canon EOS R6 | 5472 | 125 | 59 | 73 |
| Canon EOS R6 Mark II | 6000 | 154 | 79 | 98 |
| Fujifilm X-T4 | 4416 | 108 | 85 | 85 |
| Fujifilm X-T5 | 4416 | 100 | 66 | 78 |
| Leica Q2 | 8368 | 235 | 100 | 101 |
| Nikon D850 | 8256 | 244 | 121 | 114 |
| Nikon Z 6_2 | 6048 | 140 | 68 | 93 |
| Nikon Z 7_2 | 8256 | 263 | 98 | 100 |
| OM Digital OM-1 | 3200 | 53 | 26 | 41 |
| Panasonic DC-S5 | 1920 | 16 | 10 | 17 |
| Pentax K-1 Mark II | 7360 | 209 | 94 | 132 |
| Sony ILCE-7M4 | 7008 | 216 | 126 | 145 |
| Sony ILCE-7RM3 | 1616 | 15 | 9 | 15 |
| Sony ILCE-7RM5 | 9504 | 387 | 207 | 195 |

## Không xử lý được bằng đường tự viết (0)


## Lưu ý

- Ảnh làm việc tự viết: Bayer gộp 2×2 (½ cạnh), X-Trans siêu điểm 3×3 (⅓ cạnh). Chưa gồm WB/ma trận màu/f16/zstd.
- Full tự viết = unpack + mặt phẳng + Malvar–He–Cutler, song song theo hàng trong một ảnh. Chất lượng so với AHD **chưa đánh giá**, để D3.
- "Full LibRaw lần 2" lấy từ lần chạy đa hãng trước (AHD; X-Trans là Markesteijn 3-pass).

## Xuất theo đường ống (Bayer, 21 file, nhiều ảnh cùng lúc)

| Số ảnh cùng lúc | ảnh/s (bộ mẫu) | MP/s | Quy đổi @45 MP | Ngân sách ≥ 1 ảnh/s |
|---|---|---|---|---|
| 1 | 0.86 | 31.7 | **0.71 ảnh/s** | ❌ |
| 2 | 1.14 | 42.0 | **0.93 ảnh/s** | ❌ |
| 3 | 1.27 | 46.7 | **1.04 ảnh/s** | ✅ |

Gồm cả open + unpack + mặt phẳng + MHC; chưa gồm toán màu, resize, encode.
