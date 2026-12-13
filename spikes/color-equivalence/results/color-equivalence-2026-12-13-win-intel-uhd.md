# Spike D3 — color-equivalence · 2026-12-13-win-intel-uhd

Tiêu chí (ADR-03): ΔE2000 trung bình ≤ 0,5 và P99 ≤ 1,5 giữa GLSL và Rust CPU, cùng độ phân giải; kéo thanh trượt ≥ 50 fps ở 2560 px.

## Môi trường

- **Ngày:** 2026-12-13
- **WebView:** Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0
- **GPU (WebGL):** ANGLE (Intel, Intel(R) UHD Graphics (0x00009BC4) Direct3D11 vs_5_0 ps_5_0, D3D11) · powerPreference=default
- **LUT:** tổng hợp "film" 33³ (không có .cube mẫu)
- **Bộ thử:** 40 ảnh × 13 recipe = 1040 lần render mỗi phía

## Tương đương màu — tính chính xác (GLSL vs Rust)

**Toàn bộ 2243.5 triệu điểm ảnh:** ΔE TB **0.0011**, P99 **0.003**, max 0.196 → ✅ đạt

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max | lệch max (mã 8-bit) | CPU ms (trung vị) |
|---|---:|---:|---:|---:|---:|---:|
| identity | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 170 |
| exposure +1 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 172 |
| exposure -1, contrast +30 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 363 |
| WB 3800 K tint +15 | 0.0009 | 0.003 | 0.004 | 0.005 | 0.00 | 164 |
| WB 9000 K tint -15 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 170 |
| contrast +60 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 360 |
| S-curve | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 201 |
| faded curve | 0.0012 | 0.003 | 0.004 | 0.005 | 0.00 | 206 |
| HSL (cam, lam, lục) | 0.0012 | 0.003 | 0.004 | 0.005 | 0.07 | 389 |
| vibrance +50, saturation -20 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.07 | 375 |
| LUT 100% | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 239 |
| tổng hợp (preset cưới) | 0.0010 | 0.003 | 0.005 | 0.175 | 1.36 | 716 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0010 | 0.003 | 0.005 | 0.196 | 1.54 | 649 |

Cặp (ảnh, recipe) có ΔE max lớn nhất:

- b010_A7_02132.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.196, P99 0.003, lệch 1.11 mã 8-bit
- a001_EOS_R5_1.f16 (Canon EOS R5) · cực đoan (+2.5 EV, sat +60, LUT): max 0.182, P99 0.003, lệch 0.88 mã 8-bit
- b007_A7_01770.f16 (Sony ILCE-7M3) · tổng hợp (preset cưới): max 0.175, P99 0.003, lệch 0.87 mã 8-bit
- b007_A7_01770.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.152, P99 0.003, lệch 1.01 mã 8-bit
- b008_A7_01939.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.146, P99 0.003, lệch 0.83 mã 8-bit
## Tương đương màu — bước 7–10 nướng thành LUT 3D 65³ (GLSL nướng vs Rust nướng)

**Toàn bộ 2243.5 triệu điểm ảnh:** ΔE TB **0.0011**, P99 **0.003**, max 0.065 → ✅ đạt

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max | lệch max (mã 8-bit) | CPU ms (trung vị) |
|---|---:|---:|---:|---:|---:|---:|
| identity | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 225 |
| exposure +1 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 224 |
| exposure -1, contrast +30 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 423 |
| WB 3800 K tint +15 | 0.0009 | 0.003 | 0.004 | 0.005 | 0.00 | 218 |
| WB 9000 K tint -15 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 221 |
| contrast +60 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 420 |
| S-curve | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 215 |
| faded curve | 0.0012 | 0.003 | 0.004 | 0.005 | 0.00 | 223 |
| HSL (cam, lam, lục) | 0.0012 | 0.003 | 0.004 | 0.010 | 0.15 | 239 |
| vibrance +50, saturation -20 | 0.0011 | 0.003 | 0.004 | 0.005 | 0.16 | 235 |
| LUT 100% | 0.0011 | 0.003 | 0.004 | 0.005 | 0.00 | 225 |
| tổng hợp (preset cưới) | 0.0010 | 0.003 | 0.004 | 0.039 | 0.63 | 451 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0010 | 0.003 | 0.014 | 0.065 | 0.44 | 444 |

Cặp (ảnh, recipe) có ΔE max lớn nhất:

- b010_A7_02132.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.065, P99 0.003, lệch 0.44 mã 8-bit
- a001_EOS_R5_1.f16 (Canon EOS R5) · cực đoan (+2.5 EV, sat +60, LUT): max 0.061, P99 0.003, lệch 0.38 mã 8-bit
- b013_A7_02556.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.058, P99 0.003, lệch 0.35 mã 8-bit
- b007_A7_01770.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.056, P99 0.003, lệch 0.38 mã 8-bit
- b014_A7_02660.f16 (Sony ILCE-7M3) · cực đoan (+2.5 EV, sat +60, LUT): max 0.040, P99 0.003, lệch 0.22 mã 8-bit
## Sai số do nướng LUT 65³ (Rust nướng vs Rust tính chính xác)

| Recipe | ΔE TB | ΔE P99 | ΔE P99.99 | ΔE max |
|---|---:|---:|---:|---:|
| identity | 0.0000 | 0.001 | 0.001 | 0.000 |
| exposure +1 | 0.0000 | 0.001 | 0.001 | 0.000 |
| exposure -1, contrast +30 | 0.0000 | 0.001 | 0.001 | 0.000 |
| WB 3800 K tint +15 | 0.0000 | 0.001 | 0.001 | 0.000 |
| WB 9000 K tint -15 | 0.0000 | 0.001 | 0.001 | 0.000 |
| contrast +60 | 0.0000 | 0.001 | 0.001 | 0.000 |
| S-curve | 0.0079 | 0.024 | 0.035 | 0.041 |
| faded curve | 0.0001 | 0.001 | 0.001 | 0.001 |
| HSL (cam, lam, lục) | 0.1276 | 0.501 | 0.698 | 0.751 |
| vibrance +50, saturation -20 | 0.0443 | 0.316 | 0.556 | 0.661 |
| LUT 100% | 0.0000 | 0.001 | 0.001 | 0.000 |
| tổng hợp (preset cưới) | 0.0618 | 0.394 | 0.702 | 1.068 |
| cực đoan (+2.5 EV, sat +60, LUT) | 0.0082 | 0.043 | 1.065 | 2.311 |
| **tất cả** | **0.0192** | **0.313** | **0.657** | **2.311** |

CPU export (rayon, 8 luồng, ~4.4 MP/ảnh): tính chính xác 261 ms (~17 MP/s) · nướng LUT 253 ms gồm cả nướng (~17 MP/s)


CPU (rayon, 8 luồng): trung vị 254 ms / ảnh ~4.4 MP → ~17 MP/s cho toàn pipeline v0 (không gồm giải mã, resize, encode).

## Kéo thanh trượt (fps)

Ảnh a000_EOS_5D_Mark_IV_1.f16 (2560×1709), canvas = kích thước ảnh, mỗi khung đổi exposure rồi chạy toàn bộ pipeline.

| Recipe | Chế độ | GPU ms/khung (trung vị) | GPU ms P95 | fps tối đa ước tính | fps rAF đo được | khung > 20 ms | ≥ 50 fps |
|---|---|---:|---:|---:|---:|---:|:-:|
| identity | tính chính xác · kéo exposure | 9.20 | 12.20 | 109 | 60.0 | 0/240 | ✅ |
| identity | LUT nướng 65³ · kéo exposure | 11.30 | 11.50 | 88 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | tính chính xác · kéo exposure | 20.80 | 23.30 | 48 | 46.4 | 54/185 | ❌ |
| tổng hợp (preset cưới) | LUT nướng 65³ · kéo exposure | 9.40 | 9.80 | 106 | 60.0 | 0/240 | ✅ |
| cực đoan (+2.5 EV, sat +60, LUT) | tính chính xác · kéo exposure | 16.30 | 16.60 | 61 | 60.0 | 0/240 | ✅ |
| cực đoan (+2.5 EV, sat +60, LUT) | LUT nướng 65³ · kéo exposure | 9.50 | 9.80 | 105 | 60.0 | 0/240 | ✅ |
| tổng hợp (preset cưới) | tính chính xác · kéo HSL | 20.60 | 26.00 | 49 | 43.8 | 60/175 | ❌ |
| tổng hợp (preset cưới) | LUT nướng 65³ · kéo HSL | 10.70 | 13.50 | 93 | 60.0 | 0/240 | ✅ |

- GPU ms/khung: vẽ + `readPixels` 1 px để buộc GPU xong, chạy liên tục (gồm cả độ trễ đồng bộ, nên là cận trên).
- fps rAF: bị giới hạn bởi tần số quét màn hình (60 Hz).
- Readback RGBA32F toàn ảnh (chỉ dùng cho kiểm thử): trung vị 68 ms.

