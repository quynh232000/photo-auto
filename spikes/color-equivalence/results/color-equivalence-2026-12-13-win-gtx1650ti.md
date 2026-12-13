# Spike D3 — color-equivalence · 2026-12-13-win-gtx1650ti

Tiêu chí (ADR-03): ΔE2000 trung bình ≤ 0,5 và P99 ≤ 1,5 giữa GLSL và Rust CPU, cùng độ phân giải; kéo thanh trượt ≥ 50 fps ở 2560 px.

## Môi trường

- **Ngày:** 2026-12-13
- **WebView:** Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0
- **GPU (WebGL):** ANGLE (NVIDIA, NVIDIA GeForce GTX 1650 Ti (0x00001F95) Direct3D11 vs_5_0 ps_5_0, D3D11) · powerPreference=high-performance
- **LUT:** tổng hợp "film" 33³ (không có .cube mẫu)
- **Bộ thử:** 8 ảnh × 13 recipe = 208 lần render mỗi phía

## Tương đương màu — tính chính xác (GLSL vs Rust)

**Toàn bộ 416.6 triệu điểm ảnh:** ΔE TB **0.0011**, P99 **0.003**, max 0.120 → ✅ đạt

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max | lệch max (mã 8-bit) | CPU ms (trung vị) |
|---|---:|---:|---:|---:|---:|---:|
| identity | 0.0012 | 0.004 | 0.005 | 0.005 | 0.00 | 147 |
| exposure +1 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 147 |
| exposure -1, contrast +30 | 0.0012 | 0.004 | 0.005 | 0.005 | 0.00 | 314 |
| WB 3800 K tint +15 | 0.0009 | 0.003 | 0.004 | 0.005 | 0.00 | 150 |
| WB 9000 K tint -15 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 146 |
| contrast +60 | 0.0011 | 0.003 | 0.005 | 0.005 | 0.00 | 322 |
| S-curve | 0.0011 | 0.003 | 0.005 | 0.005 | 0.00 | 174 |
| faded curve | 0.0012 | 0.004 | 0.004 | 0.005 | 0.00 | 179 |
| HSL (cam, lam, lục) | 0.0012 | 0.004 | 0.005 | 0.005 | 0.01 | 346 |
| vibrance +50, saturation -20 | 0.0012 | 0.003 | 0.004 | 0.005 | 0.01 | 332 |
| LUT 100% | 0.0012 | 0.003 | 0.004 | 0.005 | 0.00 | 195 |
| tổng hợp (preset cưới) | 0.0010 | 0.003 | 0.004 | 0.044 | 0.18 | 610 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0010 | 0.003 | 0.004 | 0.120 | 0.49 | 545 |

Cặp (ảnh, recipe) có ΔE max lớn nhất:

- a001_EOS_R5_1.f16 (Canon EOS R5) · cực đoan (+2.5 EV, sat +60, LUT): max 0.120, P99 0.003, lệch 0.49 mã 8-bit
- a001_EOS_R5_1.f16 (Canon EOS R5) · tổng hợp (preset cưới): max 0.044, P99 0.003, lệch 0.18 mã 8-bit
- a004_X-T4_1.f16 (Fujifilm X-T4) · cực đoan (+2.5 EV, sat +60, LUT): max 0.032, P99 0.003, lệch 0.31 mã 8-bit
- a003_EOS_R6_Mark_II_1.f16 (Canon EOS R6 Mark II) · tổng hợp (preset cưới): max 0.022, P99 0.003, lệch 0.13 mã 8-bit
- a004_X-T4_1.f16 (Fujifilm X-T4) · tổng hợp (preset cưới): max 0.022, P99 0.003, lệch 0.13 mã 8-bit
## Tương đương màu — bước 7–10 nướng thành LUT 3D 65³ (GLSL nướng vs Rust nướng)

**Toàn bộ 416.6 triệu điểm ảnh:** ΔE TB **0.0011**, P99 **0.003**, max 0.025 → ✅ đạt

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max | lệch max (mã 8-bit) | CPU ms (trung vị) |
|---|---:|---:|---:|---:|---:|---:|
| identity | 0.0012 | 0.004 | 0.005 | 0.005 | 0.00 | 191 |
| exposure +1 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 190 |
| exposure -1, contrast +30 | 0.0012 | 0.004 | 0.005 | 0.005 | 0.00 | 376 |
| WB 3800 K tint +15 | 0.0009 | 0.003 | 0.004 | 0.005 | 0.00 | 190 |
| WB 9000 K tint -15 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 195 |
| contrast +60 | 0.0011 | 0.003 | 0.005 | 0.005 | 0.00 | 361 |
| S-curve | 0.0011 | 0.003 | 0.005 | 0.005 | 0.00 | 200 |
| faded curve | 0.0012 | 0.004 | 0.004 | 0.005 | 0.00 | 203 |
| HSL (cam, lam, lục) | 0.0012 | 0.004 | 0.005 | 0.005 | 0.01 | 202 |
| vibrance +50, saturation -20 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.03 | 200 |
| LUT 100% | 0.0012 | 0.003 | 0.004 | 0.005 | 0.00 | 193 |
| tổng hợp (preset cưới) | 0.0010 | 0.003 | 0.004 | 0.005 | 0.08 | 377 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0010 | 0.003 | 0.004 | 0.025 | 0.16 | 374 |

Cặp (ảnh, recipe) có ΔE max lớn nhất:

- a001_EOS_R5_1.f16 (Canon EOS R5) · cực đoan (+2.5 EV, sat +60, LUT): max 0.025, P99 0.003, lệch 0.16 mã 8-bit
- a005_X-T4_2.f16 (Fujifilm X-T4) · tổng hợp (preset cưới): max 0.005, P99 0.003, lệch 0.08 mã 8-bit
- a000_EOS_5D_Mark_IV_1.f16 (Canon EOS 5D Mark IV) · exposure -1, contrast +30: max 0.005, P99 0.004, lệch 0.00 mã 8-bit
- a001_EOS_R5_1.f16 (Canon EOS R5) · S-curve: max 0.005, P99 0.004, lệch 0.00 mã 8-bit
- a001_EOS_R5_1.f16 (Canon EOS R5) · exposure +1: max 0.005, P99 0.004, lệch 0.00 mã 8-bit
## Sai số do nướng LUT 65³ (Rust nướng vs Rust tính chính xác)

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max |
|---|---:|---:|---:|---:|
| identity | 0.0000 | 0.001 | 0.001 | 0.000 |
| exposure +1 | 0.0000 | 0.001 | 0.001 | 0.000 |
| exposure -1, contrast +30 | 0.0000 | 0.001 | 0.001 | 0.000 |
| WB 3800 K tint +15 | 0.0000 | 0.001 | 0.001 | 0.000 |
| WB 9000 K tint -15 | 0.0000 | 0.001 | 0.001 | 0.000 |
| contrast +60 | 0.0000 | 0.001 | 0.001 | 0.000 |
| S-curve | 0.0083 | 0.025 | 0.036 | 0.041 |
| faded curve | 0.0001 | 0.001 | 0.001 | 0.001 |
| HSL (cam, lam, lục) | 0.1297 | 0.516 | 0.715 | 0.751 |
| vibrance +50, saturation -20 | 0.0266 | 0.280 | 0.546 | 0.650 |
| LUT 100% | 0.0000 | 0.001 | 0.001 | 0.000 |
| tổng hợp (preset cưới) | 0.0487 | 0.259 | 0.649 | 1.033 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0077 | 0.034 | 1.175 | 2.218 |
| **tất cả** | **0.0170** | **0.294** | **0.657** | **2.218** |

CPU export (rayon, 8 luồng, ~4.4 MP/ảnh): tính chính xác 221 ms (~20 MP/s) · nướng LUT 209 ms gồm cả nướng (~21 MP/s)


CPU (rayon, 8 luồng): trung vị 215 ms / ảnh ~4.4 MP → ~20 MP/s cho toàn pipeline v0 (không gồm giải mã, resize, encode).

## Kéo thanh trượt (fps)

Ảnh a000_EOS_5D_Mark_IV_1.f16 (2560×1709), canvas = kích thước ảnh, mỗi khung đổi exposure rồi chạy toàn bộ pipeline.

| Recipe | Chế độ | GPU ms/khung (trung vị) | GPU ms P95 | fps tối đa ước tính | fps rAF đo được | khung > 20 ms | ≥ 50 fps |
|---|---|---:|---:|---:|---:|---:|:-:|
| identity | tính chính xác · kéo exposure | 0.70 | 7.30 | 1429 | 60.0 | 0/241 | ✅ |
| identity | LUT nướng 65³ · kéo exposure | 1.10 | 6.00 | 909 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | tính chính xác · kéo exposure | 1.60 | 6.00 | 625 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | LUT nướng 65³ · kéo exposure | 1.10 | 6.00 | 909 | 60.0 | 0/240 | ✅ |
| cực đoan (+2.5 EV, sat +60, LUT) | tính chính xác · kéo exposure | 1.20 | 5.80 | 833 | 60.0 | 0/240 | ✅ |
| cực đoan (+2.5 EV, sat +60, LUT) | LUT nướng 65³ · kéo exposure | 2.90 | 3.20 | 345 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | tính chính xác · kéo HSL | 3.50 | 3.80 | 286 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | LUT nướng 65³ · kéo HSL | 3.80 | 4.20 | 263 | 60.0 | 0/240 | ✅ |

- GPU ms/khung: vẽ + `readPixels` 1 px để buộc GPU xong, chạy liên tục (gồm cả độ trễ đồng bộ, nên là cận trên).
- fps rAF: bị giới hạn bởi tần số quét màn hình (60 Hz).
- Readback RGBA32F toàn ảnh (chỉ dùng cho kiểm thử): trung vị 78 ms.

