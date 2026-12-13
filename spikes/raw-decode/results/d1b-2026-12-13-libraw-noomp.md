# Spike D1b — demosaic tự viết · `2026-12-13-libraw-noomp`

25 file, 25 xử lý được, 8 luồng rayon. Thời gian tính từ sau khi mở file (không gồm `open`). "Tự viết" = LibRaw chỉ `unpack`, phần còn lại bằng Rust song song.

## So với ngân sách

| Thao tác | Ngân sách | LibRaw | Tự viết | Kết quả |
|---|---|---|---|---|
| Mở Develop cache nguội (ảnh làm việc) | < 1200 ms | trung vị 996 · P95 2229 ms | trung vị 735 · P95 1949 ms · máy ≥ 40 MP: tối đa 3202 ms | ❌ không đạt |
| Xuất full-size, chỉ giải mã (Bayer) | ≥ 1 ảnh/s @45 MP | (lần 2: ~0,24 ảnh/s) | 27.5 MP/s → **0.61 ảnh/s @45 MP** (song song trong 1 ảnh) | ❌ không đạt |

## Theo dòng máy (ms)

| Dòng máy | MP | CFA | unpack | → mặt phẳng f32 | → ảnh làm việc (kích thước) | **Mở Develop tự viết** | Mở Develop LibRaw | **Full tự viết** | Full LibRaw lần 2 | X-Trans LibRaw 1-pass |
|---|---|---|---|---|---|---|---|---|---|---|
| Canon EOS 5D Mark IV | 30 | Bayer | 1103 | 37 | 45 (3372×2251) | **1185** | 1587 | **1764** | 4568 | — |
| Canon EOS R5 | 45 | Bayer | 785 | 42 | 66 (4095×2731) | **893** | 1345 | **1638** | 5841 | — |
| Canon EOS R6 | 20 | Bayer | 493 | 23 | 24 (2748×1835) | **539** | 596 | **977** | 2655 | — |
| Canon EOS R6 Mark II | 24 | Bayer | 438 | 24 | 33 (3011×2012) | **496** | 678 | **942** | 3087 | — |
| Fujifilm X-T4 | 26 | XTrans | 1895 | 27 | 27 (2082×1390) | **1949** | 2229 | **—** | 17456 | 10852 |
| Fujifilm X-T5 | 40 | XTrans | 3126 | 50 | 37 (2584×1726) | **3202** | 3489 | **—** | 28431 | 17096 |
| Leica Q2 | 47 | Bayer | 878 | 46 | 66 (4196×2816) | **990** | 1286 | **1699** | 6447 | — |
| Nikon D850 | 46 | Bayer | 1136 | 47 | 60 (4144×2760) | **1239** | 1612 | **1934** | 6738 | — |
| Nikon Z 6_2 | 24 | Bayer | 684 | 27 | 31 (3032×2020) | **735** | 887 | **1107** | 3506 | — |
| Nikon Z 7_2 | 46 | Bayer | 1191 | 47 | 71 (4144×2760) | **1298** | 1697 | **2000** | 6511 | — |
| OM Digital OM-1 | 20 | Bayer | 927 | 22 | 27 (2610×1956) | **976** | 1163 | **1294** | 3066 | — |
| Panasonic DC-S5 | 24 | Bayer | 158 | 22 | 31 (3012×2008) | **212** | 518 | **571** | 3028 | — |
| Pentax K-1 Mark II | 36 | Bayer | 1027 | 40 | 48 (3688×2466) | **1115** | 1312 | **1750** | 4872 | — |
| Sony ILCE-7M4 | 33 | Bayer | 250 | 29 | 50 (3514×2344) | **329** | 608 | **883** | 4435 | — |
| Sony ILCE-7RM3 | 42 | Bayer | 325 | 47 | 59 (3984×2660) | **425** | 735 | **1109** | 5628 | — |
| Sony ILCE-7RM5 | 61 | Bayer | 420 | 63 | 86 (4782×3188) | **564** | 996 | **1543** | 7880 | — |

## JPEG nhúng lớn nhất: decode toàn ảnh vs decode thu nhỏ theo DCT (ms, crate `jpeg-decoder`)

| Dòng máy | Cạnh dài | Toàn ảnh | → ≥ 320 px | → ≥ 2048 px |
|---|---|---|---|---|
| Canon EOS 5D Mark IV | 6720 | 210 | 88 | 129 |
| Canon EOS R5 | 8192 | 320 | 129 | 131 |
| Canon EOS R6 | 5472 | 127 | 61 | 80 |
| Canon EOS R6 Mark II | 6000 | 170 | 94 | 114 |
| Fujifilm X-T4 | 4416 | 117 | 74 | 91 |
| Fujifilm X-T5 | 4416 | 108 | 72 | 86 |
| Leica Q2 | 8368 | 271 | 119 | 122 |
| Nikon D850 | 8256 | 295 | 126 | 140 |
| Nikon Z 6_2 | 6048 | 159 | 74 | 99 |
| Nikon Z 7_2 | 8256 | 258 | 113 | 124 |
| OM Digital OM-1 | 3200 | 52 | 29 | 51 |
| Panasonic DC-S5 | 1920 | 19 | 14 | 19 |
| Pentax K-1 Mark II | 7360 | 240 | 115 | 139 |
| Sony ILCE-7M4 | 7008 | 269 | 160 | 178 |
| Sony ILCE-7RM3 | 1616 | 15 | 8 | 14 |
| Sony ILCE-7RM5 | 9504 | 426 | 227 | 242 |

## Không xử lý được bằng đường tự viết (0)


## Lưu ý

- Ảnh làm việc tự viết: Bayer gộp 2×2 (½ cạnh), X-Trans siêu điểm 3×3 (⅓ cạnh). Chưa gồm WB/ma trận màu/f16/zstd.
- Full tự viết = unpack + mặt phẳng + Malvar–He–Cutler, song song theo hàng trong một ảnh. Chất lượng so với AHD **chưa đánh giá**, để D3.
- "Full LibRaw lần 2" lấy từ lần chạy đa hãng trước (AHD; X-Trans là Markesteijn 3-pass).
