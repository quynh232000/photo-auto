# Spike D1 — raw-decode · `2026-12-13-multibrand-win-i5-10300h`

| Môi trường | Giá trị |
|---|---|
| LibRaw | 0.22.3-Release (1258 dòng máy) |
| Luồng (rayon) | 8 |
| Số file RAW | 25 (lỗi: 0) |
| Độ phân giải | ~30.4 MP |
| Mẫu half-size / full-size | 25 / 25 file |

## So với ngân sách hiệu năng

| Thao tác | Ngân sách | Đo được | Kết quả |
|---|---|---|---|
| Embedded preview (open + thumb) | ≤ 50 ms/ảnh | trung vị 8.6 ms · P95 20.5 ms | ✅ đạt |
| Nhập + thumbnail 320 px (song song) | ≥ 30 ảnh/s | **16.7 ảnh/s** (25 ảnh / 1.5 s) | ❌ không đạt |
| Nhập + thumbnail, **chọn ảnh nhúng nhỏ nhất ≥ 320 px** | ≥ 30 ảnh/s | **59.7 ảnh/s** | ✅ đạt |
| Mở Develop, cache nguội (≈ giải mã half-size) | < 1200 ms (45 MP) | trung vị 932 ms · P95 1708 ms (30 MP) → quy đổi 45 MP ≈ 2531 ms | ❌ không đạt |
| Xuất full-size (chỉ phần giải mã, đo song song 8 luồng) | ≥ 1 ảnh/s (45 MP) | **0.36 ảnh/s** (16 ảnh / 44.5 s, 30 MP) → quy đổi 45 MP ≈ 0.24 ảnh/s; 1 ảnh tuần tự: 5628 ms | ❌ không đạt |

## Chi tiết các bước (trung vị · P95, ms)

| Bước | Trung vị | P95 |
|---|---|---|
| open (đọc metadata) | 4.6 | 14.1 |
| unpack embedded thumbnail | 3.0 | 9.8 |
| decode JPEG nhúng | 125.9 | 297.2 |
| resize → 320 px | 54.5 | 93.5 |
| half-size demosaic | 931.9 | 1707.8 |
| full-size demosaic | 5628.5 | 22849.3 |

## Theo dòng máy

| Dòng máy | Số file | Kích thước | Các ảnh nhúng | Thumbnail 320 (ms): lớn nhất → chọn thông minh | Half-size (ms) | Unpack (ms) | Full-size AHD (ms) |
|---|---|---|---|---|---|---|---|
| Canon EOS 5D Mark IV | 1 | 6744×4502 | 160x120, 430x284, 6720x4480 | 236 → NaN (0×0) | 1088 | 984 | 4568 |
| Canon EOS R5 | 1 | 8191×5463 | 0x0, 160x120, 1620x1080 | 290 → 29 (1620×1080) | 969 | 617 | 5841 |
| Canon EOS R6 | 2 | 5496×3670 | 0x0, 160x120, 1620x1080 | 140 → 34 (1620×1080) | 762 | 296 | 2655 |
| Canon EOS R6 Mark II | 1 | 6022×4024 | 0x0, 160x120, 1620x1080 | 199 → 25 (1620×1080) | 594 | 331 | 3087 |
| Fujifilm X-T4 | 2 | 6246×4170 | 160x120, 4416x2944 | 174 → 162 (4416×2944) | 1708 | 1507 | 17456 |
| Fujifilm X-T5 | 2 | 7752×5178 | 160x120, 4416x2944 | 124 → 137 (4416×2944) | 2666 | 3353 | 28431 |
| Leica Q2 | 1 | 8392×5632 | 720x480, 1620x1080, 8368x5584 | 230 → 14 (720×480) | 1042 | 701 | 6447 |
| Nikon D850 | 2 | 8288×5520 | 160x120, 640x424, 1620x1080, 8256x5504 | 264 → 11 (640×424) | 1400 | 943 | 6738 |
| Nikon Z 6_2 | 2 | 6064×4040 | 160x120, 640x424, 1620x1080, 6048x4024 | 150 → 14 (640×424) | 819 | 587 | 3507 |
| Nikon Z 7_2 | 2 | 8288×5520 | 160x120, 640x424, 1620x1080, 8256x5504 | 241 → 27 (640×424) | 1440 | 976 | 6511 |
| OM Digital OM-1 | 1 | 5220×3912 | 3200x2400 | 61 → 61 (3200×2400) | 842 | 670 | 3066 |
| Panasonic DC-S5 | 1 | 6024×4016 | 1920x1280 | 28 → 32 (1920×1280) | 379 | 104 | 3028 |
| Pentax K-1 Mark II | 1 | 7376×4932 | 160x120, 7360x4912 | 212 → 299 (7360×4912) | 996 | 684 | 4872 |
| Sony ILCE-7M4 | 2 | 7028×4688 | 160x120, 1616x1080, 7008x4672 | 249 → 33 (1616×1080) | 444 | 174 | 4435 |
| Sony ILCE-7RM3 | 2 | 7968×5320 | 160x120, 1616x1080 | 29 → 34 (1616×1080) | 603 | 217 | 5628 |
| Sony ILCE-7RM5 | 2 | 9564×6376 | 160x120, 1616x1080, 9504x6336 | 422 → 30 (1616×1080) | 1231 | 311 | 7880 |

## JPEG nhúng so với preview mục tiêu 2048 px

- 1616×1080: 2 file
- 1920×1280: 1 file
- 3200×2400: 1 file
- 4416×2944: 4 file
- 5472×3648: 2 file
- 6000×4000: 1 file
- 6048×4024: 2 file
- 6720×4480: 1 file
- 7008×4672: 2 file
- 7360×4912: 1 file
- 8192×5464: 1 file
- 8256×5504: 4 file
- 8368×5584: 1 file
- 9504×6336: 2 file
- **3/25 file có JPEG nhúng nhỏ hơn 2048 px** → cần đường dự phòng (05 §1).
- Kích thước half-size: 3372×2251.

## Lỗi (0)

Không có.

## Lưu ý khi đọc số liệu

- Pass 1 chạy trước (đĩa gần như nguội), pass 2 chạy sau (đĩa có thể đã nằm trong cache của OS) → thông lượng nhập là con số cache ấm.
- Nhập chưa gồm encode WebP và ghi SQLite. Develop chưa gồm chuyển f16 tuyến tính + nén zstd. Xuất chưa gồm toán màu, resize, encode.
- Demosaic dùng mặc định của LibRaw (AHD), 16-bit, WB của máy.
