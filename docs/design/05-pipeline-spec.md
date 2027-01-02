# Moc Studio — Đặc tả pipeline ảnh & AI

> Đặc tả kỹ thuật cho `pa-color`, `pa-render`, `pa-ai`. Chỉ thiết kế, chưa có code.
> Các con số (ngưỡng, kích thước) là **giá trị khởi đầu**, sẽ hiệu chỉnh ở Phase 0/3/4 trên bộ dữ liệu đánh giá.

## 1. Tổng quan luồng dữ liệu

```text
RAW file (RO)
  ├─► [Nhập] EXIF + embedded JPEG ─► thumb 320px (WebP) + preview 2048px (JPEG)
  │                                     └─► [Analysis/Culling] (dùng preview 2048)
  ├─► [Develop] LibRaw half-size demosaic ─► linear Rec.2020 f16 ─► cache đĩa (LRU)
  │                                     ├─► [Normalize] thống kê + vùng da (dùng ảnh này, thu nhỏ 512)
  │                                     └─► UI: float texture ─► GLSL pipeline ─► canvas
  └─► [Export] LibRaw full-size demosaic ─► RetouchOps (miếng vá) ─► pa-color CPU pipeline
                                         ─► libvips: resize ─► sharpen ─► ICC ─► encode ─► file
```

| Ảnh trung gian | Kích thước | Định dạng | Dùng cho |
|---|---|---|---|
| Thumbnail | cạnh dài 320 px | WebP q80, sRGB | lưới |
| Preview | cạnh dài ≤ 2048 px | Chọn ảnh nhúng **JPEG nhỏ nhất đủ kích thước** trong danh sách ảnh nhúng (LibRaw `thumbs_list`); nếu file chỉ có ảnh nhúng lớn (vd. Fujifilm 4416 px, Pentax 7360 px) thì decode thu nhỏ theo DCT (libjpeg-turbo 1/2–1/8). Phải lọc theo định dạng (Canon 5D IV có ảnh nhúng không phải JPEG). Loupe 100% lấy từ ảnh làm việc. Theo spike D1, đa số máy có ảnh nhúng 1616–1620 px hoặc full-size | culling, loupe nhanh |
| Ảnh làm việc | Bayer: gộp 2×2 → ½ cạnh (45 MP → ~11 MP); X-Trans: siêu điểm 3×3 → ⅓ cạnh (40 MP → ~4,5 MP) | RGBA f16 tuyến tính Rec.2020, không nén (~48 MB với máy 24 MP). File cache tên `<file_hash>`; ảnh nguồn JPEG ở engine 2 thêm đuôi `-film` vì cách đọc khác (§2, bước 3) | develop, normalize (ADR-12) |
| Ảnh đo | cạnh dài 512 px, thu từ ảnh làm việc | RGB9E5 tuyến tính Rec.2020, ~0,7 MB | normalize: đo da, vẽ lưới ảnh theo cảnh (§5) |
| Mask tông (bước 4) | lưới cạnh dài 512, không theo số pixel ảnh nguồn | hệ số guided filter `[a, b]`, RG32F | Highlights / Shadows ở preview và export |
| Full-size | gốc | f32 trong RAM, xử lý theo dải (strip) | export |

## 2. Pipeline màu (color pipeline)

Thứ tự **cố định**. Preview (GLSL) và export (Rust) đều phải theo đúng thứ tự này. Mỗi bước có version trong `engine_version`.

| # | Bước | Không gian | Tham số recipe | Ghi chú |
|---|---|---|---|---|
| 0 | Unpack + black/white level + demosaic | camera RGB tuyến tính | `demosaic` | LibRaw (OpenMP) **chỉ** `unpack`; phần còn lại tự viết (ADR-12). Nhân WB as-shot **trước** demosaic. Ảnh làm việc: gộp 2×2 / 3×3. Full-size: MHC (nhanh), thuật toán chất lượng cao (RCD/DHT, Phase 2) cho file xuất; Markesteijn cho X-Trans (Phase 2). Khôi phục vùng cháy: xem dưới bảng |
| 1 | Camera → XYZ → **Rec.2020 tuyến tính** | scene-linear | `camera_profile` | ma trận LibRaw hoặc profile riêng theo dòng máy |
| 1a | **Xoá vật thể** | scene-linear | `retouch_ops` | dán các miếng vá dựng sẵn ở cỡ gốc, xem [§6.2](#62-xoá-vật-thể). Mọi bước sau, kể cả mask của bước 4 và bản đồ da, thấy ảnh đã xoá |
| 1a' | **Khử nhiễu** | scene-linear | `effects.denoise` | sau khi dán miếng vá, trước làm mịn da, xem [§2.2](#22-hiệu-ứng-cả-ảnh) |
| 1b | **Làm mịn da** | scene-linear | `skin.smooth/even` | nhân từng điểm theo bản đồ da dựng sẵn, xem [§6.1](#61-làm-mịn-da). Mask của bước 4 vẫn dựng từ ảnh **chưa** làm mịn |
| 2 | **White balance** | scene-linear | `normalize.temp/tint` + `basic.temp_offset/tint_offset` | dùng Bradford CAT. Temp/Tint quy đổi qua quỹ tích Planck |
| 3 | **Exposure** | scene-linear | `normalize.ev` + `basic.exposure` | nhân `2^EV`, `EV = nền phơi sáng + normalize.ev × strength + exposure`. Nền đo theo từng ảnh, xem dưới bảng (engine 1: không có nền) |
| 4 | Highlights / Shadows và Độ trong, rồi Whites / Blacks | scene-linear | `basic.*`, `effects.clarity` | Highlights / Shadows chỉnh **cục bộ** theo mask luminance (guided filter, giữ biên nên không có quầng sáng). Whites / Blacks là phép **toàn ảnh** theo từng kênh. Công thức: xem dưới bảng |
| 4a | **Chỉnh từng vùng**, viền ảnh | scene-linear | `local`, `effects.vignette` | chen giữa Highlights / Shadows và Whites / Blacks, xem [§2.1](#21-chỉnh-từng-vùng) |
| 5 | Contrast | số mũ của đường cong bước 6 | `basic.contrast` | ghim hai đầu đen, trắng và xám 0,18 |
| 6 | **Tone mapping** → display-referred | scene → display | cố định theo `engine_version` | đường cong có vai mềm, trắng = mức cảm biến bão hoà. Công thức: xem dưới bảng |
| 7 | Tone Curve (tham số, điểm chung, điểm riêng từng kênh) | display Rec.709 gamma 2.4 | `tone_curve` | spline đơn điệu (Fritsch–Carlson) để không bị đảo tông. Đường riêng của đỏ, lục, lam áp sau đường chung |
| 8 | HSL (8 dải: đỏ, cam, vàng, lục, lam ngọc, lam, tím, hồng) | OkLCh | `hsl` | trọng số dải mượt (raised cosine) |
| 9 | Vibrance / Saturation | OkLCh | `basic.vibrance/saturation` | vibrance bảo vệ tông da |
| 9a | **Màu theo vùng sáng tối** | Rec.709 tuyến tính | `grade` | màu và độ sáng riêng cho vùng tối, giữa, sáng, xem [§2.3](#23-màu-theo-vùng-sáng-tối) |
| 10 | **Creative 3D LUT** | display Rec.709 gamma 2.4 | `lut_ref` (gồm `lut_ref.strength`) | nội suy tứ diện, LUT 17³–65³, trộn theo `strength` |
| 12 | Chuyển gam màu đầu ra + OETF | sRGB / AdobeRGB / P3 | `export_profile` | export: hiện chỉ sRGB; `pa-render` nhúng profile ICC sRGB v2 tự sinh (`src/icc.rs`) vào JPEG/TIFF. AdobeRGB/P3: TBD. Preview: sRGB hoặc màn hình (TBD) |
| 13 | **Hạt phim** | sRGB đã mã hoá | `effects.grain` | trước khi đổi cỡ và làm nét đầu ra, xem [§2.2](#22-hiệu-ứng-cả-ảnh) |

**Làm nét đầu ra (sau bước 12, chỉ khi xuất):** thuộc `ExportProfile.sharpen_output`, không thuộc EditRecipe, nên preview không hiển thị và không nằm trong ràng buộc tương đương của ADR-03. Thứ tự khi xuất: cắt → resize → làm nét → encode. Unsharp mask trên luma Rec.709 của giá trị sRGB đã mã hoá (cùng delta cho R, G, B), ngưỡng mềm 1/255. Bán kính tính theo **pixel đầu ra**, không theo cạnh dài (khác quy tắc của tham số recipe), vì độ mềm cần bù phụ thuộc mật độ điểm ảnh của file đích. Giá trị v1 (σ px; hệ số Nhẹ/Chuẩn/Cao): Màn hình 0,6; 0,30/0,55/0,85 · Giấy bóng 0,8; 0,45/0,80/1,15 · Giấy mờ 1,0; 0,60/1,00/1,40. In ấn chưa tính theo ppi. Code: `crates/pa-render/src/sharpen.rs`.

**Khôi phục vùng cháy (bước 0, chốt 2026-12-22, `pa-color/src/highlight.rs`):** chạy trên camera RGB đã nhân WB as-shot, trước khi đổi sang Rec.2020. Vì WB giữ kênh G ở hệ số 1, điểm cháy hoàn toàn có giá trị kiểu (2,0; 1,0; 1,6) và hiện màu hồng nếu không xử lý. Với mỗi điểm ảnh:
1. `fill_c = rgb_c / wb_c` (1 = kênh chạm mức bão hoà), độ cháy của kênh `t_c = smoothstep(0,95; 1,0; fill_c)`.
2. Kênh cháy được **nâng** (không bao giờ hạ) tới số lớn hơn trong hai số: trung bình hai kênh kia có trọng số `1 − t`, và trung bình thường của chúng.
3. Kéo về xám trung tính ở mức kênh lớn nhất theo trọng số `max(t_c) × smoothstep(0,75; 1,0; min(fill_c))`: chỉ khi cả ba kênh gần đầy, nên đèn màu bão hoà vẫn giữ sắc.

Đo trên 16 dòng máy, mức bão hoà thật nằm trong 1,000–1,015 lần `maximum` của LibRaw, nên không cần dò riêng từng file.

**Bước 4 (chốt 2026-12-22, `pa-color/src/zones.rs`, shader trong `packages/gl-pipeline`):**
- **Mask:** `L = log2(max(Y, 2⁻¹⁴))` với `Y` là luminance Rec.2020 trước WB người dùng, lấy trung bình **tuyến tính** trong từng ô của lưới cạnh dài 512 rồi mới lấy log2. Guided filter tự dẫn trên lưới: bán kính `0,025 × cạnh dài`, `ε = 0,5 EV²`, cho hệ số `[a, b]`. Mask dựng trên ảnh **chưa cắt**, chỉ phụ thuộc ảnh nên tính một lần; Rust tính cho cả preview lẫn export, GPU nhận sẵn.
- **Nền sáng của điểm ảnh** (EV so với xám 0,18): `x = a·log2(Y) + b + EV − log2(0,18)`. Đổi Exposure chỉ là cộng hằng số, không lọc lại.
- **Highlights / Shadows:** nhân sáng `2^Δ`, `Δ = 1,25·h·S(−0,5; 3,0; x) + 2,0·s·(1 − S(−4,5; 0,5; x))`, với `h`, `s` là thanh trượt / 100 và `S` là smoothstep. `x + Δ(x)` luôn tăng nên không đảo tông.
- **Whites / Blacks** (sau Highlights / Shadows, từng kênh `v`): Whites nhân `2^(1,25·w·S(0,5; 3,5; log2(v/0,18)))`. Blacks > 0 cộng `0,023·k·(1 − S(0; 0,09; v))` (engine 1: 0,008; đường cong mới dốc hơn ở vùng tối nên phải cộng nhiều hơn để đen hiện cùng mức ~22/255); Blacks < 0 trừ tối đa `0,015·|k|` theo chân mềm `1 − e^(−v/c)` để vùng tối chìm dần, không bị cắt cứng.
- **Khác bản thiết kế đầu:** trước đây cả bốn thanh trượt dùng mask. Whites / Blacks đổi thành phép toàn ảnh vì đó là nghĩa của hai thanh này trong Lightroom (đặt điểm trắng, điểm đen), cần để preset `.xmp` nhập vào cho kết quả gần giống.
- Hằng số trên là v1, đã xem trên ảnh thật ở ±100 (không thấy quầng sáng), chưa hiệu chỉnh với photographer. Đổi thì phải đổi cả `zones.rs`, `shaders.ts` và `math.ts`.

**Nền phơi sáng (bước 3, engine 2, cài đặt 2026-12-24, `pa-render/src/baseline.rs`):** số EV cộng sẵn để Phơi sáng = 0 ra sáng bằng JPEG mà chính máy ảnh dựng từ cùng file. Máy ảnh luôn chụp tối hơn ảnh nó hiện để chừa vùng sáng, mỗi dòng máy chừa một kiểu.
- **Đo trên từng ảnh**, không tra bảng theo dòng máy: cùng một máy còn đổi theo ISO mở rộng và chế độ chừa sáng, và máy mới ra vẫn đúng mà không phải cập nhật app. Thu ảnh làm việc và JPEG nhúng về cùng một lưới 96 ô, dựng ảnh làm việc bằng đường cong bước 6, rồi tìm EV trong −1,5..4,5 cho độ chênh luma nhỏ nhất (mỗi ô chặn ở 40/255). Làm tròn 0,01 EV.
- **Không đo được** (JPEG cắt khung khác, ảnh gần đen hoặc cháy hết, độ chênh trung bình còn trên 24/255) thì dùng **1,2 EV**. Ghép đúng ảnh cho độ chênh dưới 19, ghép nhầm ảnh cho trung vị 30.
- **Lưu một lần, giữ mãi** trong bảng `analysis` (`kind = baseline`, `base-look@1`): mọi con số phơi sáng trong recipe cộng thêm vào nó. Phép đo là một phần của engine 2, đổi hằng số là phải tăng `engine_version`.
- **Ảnh nguồn JPEG:** gỡ đường cong bước 6 ở nền 1,2 EV khi đọc file, nên recipe mặc định ra lại đúng ảnh JPEG đó. Engine 1 vẫn đọc như cũ (sRGB → tuyến tính).

  Nền đo được và độ chênh luma còn lại (0–255) trên 24 file mẫu, chạy lại bằng `cargo run -p pa-render --release --example base_look`:

  | Máy | Nền (EV) | Chênh | Máy | Nền (EV) | Chênh |
  |---|---|---|---|---|---|
  | Canon 5D IV | 1,87 | 7,8 | Nikon D850 | 1,16 | 4,6 |
  | Canon R5 | 1,63 | 3,9 | Nikon Z6 II | 1,30 | 18,8 |
  | Canon R6 | 1,53 | 3,4 | Nikon Z7 II | 1,30 | 8,3–8,7 |
  | Canon R6 II | 1,91 | 7,0 | OM System OM-1 | 1,26 | 6,6 |
  | Fujifilm X-T4 | 0,89–0,90 | 10,4 | Panasonic S5 | 0,77 | 7,7 |
  | Fujifilm X-T5 | 1,15 | 6,3 | Pentax K-1 II | 0,49 | 5,4 |
  | Leica Q2 | 0,73 | 6,9 | Sony A7 IV | 1,08 | 6,3–6,8 |
  | Sony A7R III | 1,21 | 3,7–4,0 | Sony A7R V | 1,05 | 3,2–3,3 |

  Trên 313 ảnh cưới (Sony A7 III): nền trung vị 1,16 EV, độ lệch chuẩn 0,03, hai tấm liền nhau lệch nhau nhiều nhất 0,023 EV; độ chênh luma so với JPEG của máy còn 3,3 (engine 1: 15,2).

**Bước 5–6, tone map (engine 2, `pa-color/src/tone.rs`):** tính cho từng kênh Rec.2020 `x` đã nhân phơi sáng:

```text
c = 1,6 · 2^(contrast / 160)
W = max(2^EV, 1,2)              // EV gồm cả nền: mức cảm biến bão hoà sau khi nhân phơi sáng
w = W^c,  g = 0,18^c
knee = 0,82 · g · w / (0,18 · w − g)
gain = (w + knee) / w
y = gain · x^c / (x^c + knee)
```

- `0,18 → 0,18` và `W → 1` ở mọi mức phơi sáng và tương phản. Tăng Phơi sáng không cắt thêm vùng sáng nào mà cảm biến còn ghi được; Contrast kéo hết cỡ cũng không cháy sáng hay bệt đen.
- `W` không xuống dưới 1,2: giảm Phơi sáng mạnh thì vùng cháy thành xám.
- `c = 1,6` cho sai số nhỏ nhất so với JPEG của máy trên hai bộ ảnh ở trên.
- **Engine 1** (recipe `1.x`): Contrast là `0,18·(x/0,18)^(1 + contrast/200)`, tone map là Reinhard mở rộng `x(1 + x/256)/(1 + x)`, không có nền phơi sáng. Giữ nguyên để recipe cũ ra đúng hình cũ.
- Preview chạy cùng công thức ở `packages/gl-pipeline` (`math.ts`, `shaders.ts`).

**Các phép hình học (thực hiện trước bước 4, trên dữ liệu tuyến tính):** Inpaint (cache) → BodyReshape (warp + composite) → Crop/Rotate. Lý do: thao tác cục bộ theo mask cần chạy trước thay đổi tông để blend đúng vật lý.

**Quy ước `crop`:** `x, y, w, h` chuẩn hoá 0..1 theo `W × H` của ảnh đã xoay EXIF; tâm khung `pc = ((x + w/2)·W, (y + h/2)·H)`, khung xuất `w·W × h·H` px theo trục riêng của khung; `angle` (độ) dương = ảnh quay theo chiều kim đồng hồ trong ảnh xuất; điểm xuất lệch `d` khỏi tâm lấy mẫu tại `pc + R(−angle)·d`. Preview: `packages/gl-pipeline/src/crop.ts`; export: `crates/pa-render/src/crop.rs` (cắt thẳng sao chép đúng pixel, có xoay nội suy song tuyến).

**Bước 7–10 nướng thành LUT 3D (ADR-03, chốt sau D3):** tone curve, HSL, vibrance/saturation, màu theo vùng và creative LUT là một hàm thuần của giá trị display. `pa-color` lấy mẫu hàm này trên lưới **65³** rồi tra bằng nội suy tứ diện. Preview (GLSL) và export (Rust) dùng cùng cách, nên hai bên khớp tới ΔE max 0,07. Sai số của lưới 65³ so với tính trực tiếp (ΔE P99 0,31) được chấp nhận như một phần của đặc tả. Thứ tự và công thức của từng bước 7–10 vẫn giữ nguyên như bảng trên; chúng chỉ chạy lúc **nướng**, không chạy cho từng điểm ảnh.

**Không gian display-referred (bước 7–10):** primaries Rec.709, hàm truyền **gamma 2.4 thuần** (BT.1886, đen = 0). Mọi phép từ Tone Curve tới LUT đều tính trên mã này. Chỉ ở bước 12 mới đổi sang OETF của đích (sRGB piecewise, Adobe RGB 2.2, Display P3 sRGB-TRC).

**Ngưỡng tương đương (ADR-03):** golden set ≥ 40 ảnh × ≥ 12 recipe. So sánh **ở cùng độ phân giải**: bản CPU render từ cùng ảnh làm việc half-size với bản GLSL (không so preview half-res với file xuất full-size). Bài kiểm tra full-size và half-size riêng chỉ để xác nhận phép cục bộ không phụ thuộc độ phân giải (ngưỡng nới hơn, TBD ở Phase 0).

**Công thức chờ chốt (TBD):**
- xấp xỉ quỹ tích Planck dùng để đổi Temp/Tint (bước 2);
- tâm và độ rộng 8 dải HSL trong OkLCh (bước 8).

Spike D3 đã dùng **giá trị tạm v0** cho các mục trên, liệt kê trong [README của spike](../../spikes/color-equivalence/README.md#pipeline-v0). Phase 1 tinh chỉnh tiếp bằng cách so với ảnh photographer đã chỉnh. ΔE2000 trung bình ≤ 0,5, P99 ≤ 1,5. Shader dùng `highp float` và texture RGBA16F. LUT được nạp dạng 3D texture **có nội suy tứ diện tự viết** (không dùng trilinear của phần cứng, vì sẽ lệch khỏi bản CPU).

### 2.1 Chỉnh từng vùng
Cài đặt 2027-01-02: `pa-color/src/local.rs` và `gl-pipeline/src/local.ts` + `LOCAL_GLSL`. Mỗi ảnh có tối đa 8 vùng, mỗi vùng có bốn thanh: Sáng (EV), Tương phản, Ấm / lạnh, Độ màu.

**Trọng số** 0..1 của một vùng tại mỗi điểm, tính theo thứ tự:
1. Hình: `person` (mask người), `linear` (dải chuyển, `1 − S(0; 1; t)` từ `from` tới `to`), `radial` (bầu dục, tan dần trong phần `feather` ngoài cùng), `brush` (trống).
2. Đảo nếu `invert`. "Nền" là `person` đảo lại.
3. Nét cọ theo thứ tự tô: nét thêm `w = max(w, s)`, nét bớt `w = w·(1 − s)`. Gộp lại đúng bằng `w = max(w₀·giữ, thêm)` nên mỗi vùng chỉ cần một lưới `RG8`, cạnh dài 1024. Nét đậm đều tới nửa bán kính rồi tan dần.

Mọi kích thước tính theo cạnh dài của ảnh đã xoay EXIF, **chưa cắt**, nên cắt hay xuất cỡ khác không làm vùng xê dịch.

**Áp:** cộng `trọng số × mức` của mọi vùng rồi áp một lần, với `k = 2^EV`:
- Sáng: `k ≤ 1` thì nhân `k`. `k > 1` thì `max(x, x·k / (1 + (k − 1)·x / W))`, `W = max(2^EV_ảnh, 1,2)` là mức cảm biến bão hoà (engine 1: 16), nên áo trắng không cháy thêm.
- Tương phản `c`: nhân `2^(0,5·c·3·tanh(s / 3))`, `s` là số EV so với xám 0,18.
- Ấm / lạnh `t`: nhân đỏ `2^(0,35·t)`, lam `2^(−0,35·t)`, rồi chia để màu trung tính giữ độ sáng.
- Độ màu `d`: `Y + (x − Y)·(1 + d)`.

**Mask người** (`pa-retouch/src/person.rs`): model tách người của Bóp eo ([§7.1](#71-bóp-eo)) chỉ nhìn 256 × 256, nên chạy một lượt cả ảnh rồi từng khung quanh mỗi cụm người và mỗi khuôn mặt (tối đa 10 khung), làm sắc mép theo chính ảnh rồi ghép lại. Lưu một lần ở `cache/person/`, màn Chỉnh màu và bản xuất đọc cùng file. Ảnh không có ai thì Nền là cả ảnh. Không dựng được mask thì bản xuất báo lỗi ảnh đó, không xuất thiếu vùng.

- Đo trên 15 ảnh cưới thật, máy dev (i5-10300H, GTX 1650 Ti): 86–657 ms mỗi ảnh, 1–6 lượt. Cụm mà model chỉ ngờ ngợ (không ô nào đạt 0,9) bị bỏ.
- Còn yếu: người cắt sát khung, người tối và mờ ở tiền cảnh, hoa hay bình trắng sát người, bàn tay với ra xa; thỉnh thoảng nhận nhầm một mảng trên cánh cửa tối và nhòe. Người dùng sửa bằng cọ Tô thêm / Bớt đi.
- Lưới ảnh ở màn Cảnh **chưa** tải mask người, nên vùng Người và Nền không hiện ở đó; các loại vùng khác có.

### 2.2 Hiệu ứng cả ảnh
Cài đặt 2027-01-02: `pa-color/src/effects.rs` và `gl-pipeline/src/effects.ts` + `EFFECTS_GLSL`; Độ trong nằm trong `zones.rs`, viền ảnh trong `local.rs`.

- **Độ trong** (`clarity`, −100..100): dùng lại mask của bước 4. `nền = a·log2(Y) + b`, `d = log2(Y) − nền`, nhân sáng `2^(q·d·2/(2 + |d|)·S(−7; −3; x))`, `q = 0,7·clarity/100` khi dương, `0,6·clarity/100` khi âm, `x` là nền sáng so với xám 0,18. Mask giữ biên nên không có quầng sáng; vùng gần đen không bị đụng vì ở đó chi tiết chủ yếu là nhiễu.
- **Viền ảnh** (`vignette`, −100..100): cộng `2 EV · vignette/100 · S(0,3; 1; r)` vào mức Sáng của §2.1, nên viền sáng cũng không làm cháy. `r` là khoảng cách tới tâm **khung đã cắt**, tính theo hình bầu dục của khung, bằng 1 ở góc.
- **Khử nhiễu** (`denoise`, 0..100): bộ lọc giữ biên trong miền căn bậc hai, nơi nhiễu hạt ánh sáng gần đều nhau ở mọi độ sáng. Phần sáng lấy 24 điểm (5 × 5), phần màu thêm 16 điểm ở xa tới 6 bậc và ngưỡng rộng gấp 2,5. Ngưỡng `0,16·s^1,5·(1 + 0,4·(bậc − 1))`; một bậc là `max(1, làm tròn(cạnh dài / 3400))` điểm ảnh, để ảnh nửa cỡ và ảnh đủ cỡ lọc gần cùng một vùng.
  - Lưới ảnh theo cảnh và hình tạm từ JPEG không khử nhiễu: ảnh đã thu nhỏ thì hết nhiễu sẵn.
- **Hạt phim** (`grain`, 0..100): nhiễu hai lớp trên lưới 2000 ô dọc cạnh dài, cộng như nhau vào ba kênh sRGB, biên độ `0,11·grain/100`, tắt dần ở trắng và đen. Gắn với ảnh gốc. Điểm ảnh rộng hơn một ô thì biên độ chia cho bề rộng đó, nên ảnh xem nhỏ giống ảnh xuất đã thu nhỏ.

Khâu màu khi xuất trên máy dev (i5-10300H, ảnh 24 MP, hai file, một ảnh một lúc): không hiệu ứng 223–228 ms, Độ trong 292–297 ms, khử nhiễu 761–956 ms, viền + hạt phim 710–724 ms. Soi lại: `cargo run -p pa-render --release --example effects_look`.

- Còn yếu: bộ ảnh mẫu chỉ tới ISO 500, nên khử nhiễu mới thử với nhiễu **mô phỏng** ISO 3200 và 12800; ở ISO 12800 còn sót hạt trong vùng tối. Cần ảnh tiệc tối thật để hiệu chỉnh.

### 2.3 Màu theo vùng sáng tối
Cài đặt 2027-01-02: `pa-color/src/grade.rs`, `gl-pipeline/src/grade.ts` + `BAKE_LUT_FRAG`. Như Color Grading của Lightroom: vùng tối, vùng giữa, vùng sáng và cả ảnh, mỗi phần có Màu `h` (0–360°), Đậm nhạt `s` (0–100), Độ sáng `l` (−100..100). Thêm Pha trộn `blending` (0–100, mặc định 50) và Cân bằng `balance` (−100..100). Chạy sau bước 9 nên nhuộm được cả ảnh đen trắng, và chỉ chạy lúc nướng LUT 65³.

**Vùng** xét theo mức xám `t` của điểm ảnh: mã sRGB (0..1) của màu xám có cùng độ sáng OkLab. Với `u = t^(2^(−1,2·balance/100))` và `r = 0,19 + 0,1·blending/100`:
- tối `1 − S(0,29 − r; 0,29 + r; u)`, sáng `S(0,71 − r; 0,71 + r; u)`, giữa là phần còn lại. Ba trọng số luôn cộng lại bằng 1.

**Độ sáng** chạy trước: lần lượt vùng tối, giữa, sáng, rồi `l` của cả ảnh cho từng vùng, mỗi lần tính lại `t` và trọng số. Với `a = trọng số · l/100`, độ sáng tuyến tính `Y` thành:
- tối: `Y·(1 + 0,95·a) + 0,006·max(a, 0)`, nâng cả điểm đen như ảnh phim;
- giữa: `Y·(1 + 0,75·(1 − t)·a)`;
- sáng: `Y + 0,9·a·(1 − Y)` khi `a > 0`, về trắng chứ không cháy; `Y·(1 + 0,25·a)` khi `a < 0`, hạ cả điểm trắng.

Phần cộng vào là xám, nên hạt nhiễu có màu ở chỗ gần đen không bị khuếch đại. Kéo mọi thanh Độ sáng hết cỡ cũng không đảo thứ tự sáng tối.

**Màu** áp sau, trên ba màu gốc của ProPhoto (tuyến tính, trắng D65), cho từng kênh `c`:

```text
x_c ← x_c · (1 + (1 − t′) · Σ_vùng w · K · Σ_(vùng, cả ảnh) s/100 · (p_c − t′))
```

`w` là trọng số theo mức xám lúc đầu, `t′` là mức xám sau khi đổi độ sáng, `K` là 2,5 (tối, sáng) hoặc 1,95 (giữa), `p` là màu thuần của `h` (HSV với S = V = 1). Nhờ vậy lục và vàng làm sáng lên, lam và tím làm trầm xuống, như Lightroom; đen vẫn là đen, trắng vẫn là trắng.

**Hiệu chỉnh:** công thức là của dự án. Các hằng số được chỉnh cho ra màu gần Lightroom, theo ảnh trước và sau mà các bài hướng dẫn đã công bố kèm thông số:
- [Digital Photography School](https://digital-photography-school.com/lightroom-color-grading): một ảnh ngõ phố dùng cả ba vùng, Pha trộn 0, Cân bằng −54.
- [Scott Davenport](https://scottdavenportphoto.com/blog/color-grading-balance-blending-sliders-whats-the-difference): bảng ô xám, ba màu đậm khoảng 89, Pha trộn 0 và 100. Số đo nằm trong test `close_to_published_lightroom_patches`.
- [Fstoppers](https://fstoppers.com/education/five-things-you-didnt-know-about-color-grading-lightroom-532383): dải đen tới trắng với Độ sáng 0 và 100.

Sai số còn lại, tính bằng khoảng cách OkLab × 100 (gần cỡ ΔE): ảnh ngõ phố trung bình 0,9–1,3 ở chỗ gần xám và 1,1–2,0 ở chỗ có màu; bảng ô xám trung bình 1,4 (Pha trộn 0) và 2,5 (Pha trộn 100), nhiều nhất 4,1. Chưa so với preset thật của photographer.

Tốc độ trên máy dev (i5-10300H, Intel UHD): kéo vòng màu 60 khung/giây, như các thanh HSL. Khi xuất, nướng LUT ở Rust mất 47 ms thay vì 27 ms, một lần cho mỗi kiểu màu.

Adobe có bằng sáng chế về tạo đường cong nhuộm màu ([US7830548](https://patents.google.com/patent/US7830548B2/en), Google Patents ghi còn hiệu lực tới 4/2027; chưa nhờ luật sư xem). Vì vậy bước này cố ý nhuộm theo độ sáng chung của điểm ảnh, không dùng đường cong riêng cho từng kênh.

## 3. EditRecipe — schema

```jsonc
{
  "schema_version": 1,
  "engine_version": "2.0.0",
  "camera_profile": "auto",                 // "auto" | id profile riêng
  "normalize": {                            // do Smart Normalize sinh, tách khỏi chỉnh tay
    "ev": 0.35, "temp": 5200, "tint": 6,
    "scene_cluster_id": "sc_12", "strength": 1.0, "model_ref": "normalize-stat@2"
  },
  "basic": {                                // chỉnh tay / preset (tương đối so với normalize)
    "exposure": 0.0, "temp_offset": 0, "tint_offset": 0,
    "contrast": 10, "highlights": -30, "shadows": 20, "whites": 5, "blacks": -5,
    "vibrance": 10, "saturation": 0
  },
  "tone_curve": { "parametric": { "h": 0, "l": 0, "d": 0, "s": 0 }, "points_rgb": [[0,0],[1,1]],
                  "points_blue": [[0,0.1],[1,0.94]] }, // points_red/green/blue thiếu = kênh đó không có đường riêng
  "hsl": { "orange": { "h": -3, "s": -5, "l": 4 } },
  "grade": {                                // thiếu = mọi số ở mặc định (§2.3)
    "shadows": { "h": 210, "s": 14, "l": 8 }, "midtones": { "h": 0, "s": 0, "l": 0 },
    "highlights": { "h": 42, "s": 12, "l": 0 }, "global": { "h": 0, "s": 0, "l": 0 },
    "blending": 50, "balance": 10
  },
  "lut_ref": { "hash": "sha256:…", "name": "Warm Film 01", "strength": 0.8, "input_space": "rec709_g24" },
  "preset_ref": { "id": "builtin-am-nhe", "strength": 0.6 }, // preset đang dùng; thiếu = không có, pipeline không đọc
  "crop": { "x": 0.02, "y": 0.0, "w": 0.96, "h": 1.0, "angle": 0.4 },
  "effects": { "clarity": 15, "vignette": -10, "grain": 0, "denoise": 30 }, // thiếu = không có (§2.2)
  "skin": { "smooth": 40, "even": 30,       // 0–100, thiếu = 0 (tắt); bản đồ da là cache, không nằm trong recipe
            "people": [ { "at": [0.41, 0.32], "smooth": 0, "even": 0 } ] }, // mức riêng từng người, thiếu = không có (§6.1)
  "retouch_ops": [
    { "kind": "inpaint", "id": "3f9a1c02", "variant": 0,   // nét cọ; miếng vá là cache (§6.2)
      "strokes": [{ "radius": 0.012, "fill": true, "points": [[0.31, 0.22], [0.35, 0.24]] }] },
    { "kind": "body_reshape", "target": { "face_embedding_ref": "…" }, "params": { "waist": 0.3, "legs": 0.2 }, "model_ref": "rtmpose@1+modnet@1", "enabled": true }
  ],
  "local": [                                // thiếu = không có vùng nào (§2.1)
    { "id": "7c1e02aa", "shape": { "kind": "person" }, "invert": false,
      "strokes": [{ "erase": true, "radius": 0.04, "points": [[0.5, 0.4]] }],
      "exposure": 0.5, "contrast": 0, "warmth": 0, "saturation": 0 },
    { "id": "b20d9f31", "shape": { "kind": "linear", "from": [0.5, 0.1], "to": [0.5, 0.5] }, "invert": false,
      "strokes": [], "exposure": -0.8, "contrast": 0, "warmth": -10, "saturation": 0 }
  ]
}
```

**`normalize`:** `ev` theo stop, tính từ nền phơi sáng của ảnh (engine 2); `temp` neo ở **6500 = WB lúc chụp** (lớn hơn là ấm hơn), `tint` cộng thêm vào WB lúc chụp. `strength` nhân vào cả ba. Giá trị cuối của ảnh là `normalize` cộng `basic`.

**Quy tắc merge Preset → Recipe:** Preset chỉ chứa `basic` (trừ `exposure`, `temp_offset`, `tint_offset`, trừ khi preset được đánh dấu `include_wb_exposure`), `tone_curve`, `hsl`, `grade`, `lut_ref`, `effects` (trừ `denoise`, vì nhiễu tuỳ từng ảnh chụp). Không bao giờ đụng tới `normalize`, `crop`, `skin`, `retouch_ops`, `local`. Preset có sẵn trong app (`pa-color/src/looks.rs`) theo cùng quy tắc và không bao giờ đánh dấu `include_wb_exposure`; id bắt đầu bằng `builtin-`.

**Độ đậm của preset:** `preset_ref` ghi ảnh đang dùng preset nào, ở độ đậm `k` nào (0–1). Các số trong recipe đã nhân sẵn với `k`, nên preview và bản xuất không cần đọc `preset_ref`.

- Thanh trượt, HSL, hiệu ứng và `lut_ref.strength` nhân với `k`. `grade` chỉ nhân `s` và `l`: màu nhạt đi chứ không đổi sang màu khác. Điểm của đường cong chung và từng kênh dời về đường chéo: `y = x + (y₀ − x)·k`; preset cắt đen hoặc cắt trắng được ghim thêm điểm ở mép và cạnh chỗ gãy, vì ngoài điểm đầu và điểm cuối đường cong nằm ngang. Kết quả tính tới phần nghìn; `k = 1` giữ nguyên số của preset.
- Đổi độ đậm chỉ đổi những số còn đúng bằng số của preset ở độ đậm cũ. Số khác đi là người dùng đã tự chỉnh, giữ nguyên.
- Phép nhân chỉ có ở giao diện (`modules/develop/lib/presets.ts`). Rust chỉ chép `preset_ref` đi cùng các số khi áp hàng loạt hay dán, và bỏ nó khi tạo preset mới.

**Đọc preset Lightroom** (`.xmp`, `pa-color/src/xmp.rs`): lấy các thanh cơ bản, đường cong chung và từng kênh, HSL, Color Grading, Clarity, viền, hạt. Ảnh đen trắng thì tỉ lệ đen trắng theo màu thành Độ sáng của tám dải HSL. Split Toning của các bản cũ không ghi Pha trộn, Lightroom coi là 100 nên app cũng vậy.
- **Đường cong:** Lightroom vẽ theo mã sRGB và nối điểm bằng spline bậc 3 tự nhiên (suy từ [DNG SDK](https://android.googlesource.com/platform/external/dng_sdk/+/refs/heads/main/source/dng_spline.cpp) mà Adobe công bố); app vẽ theo gamma 2.4, spline đơn điệu. Bộ đọc đổi trục các điểm rồi thêm tối đa 8 điểm vào chỗ lệch nhất, tới khi hai đường cách nhau không quá 1/255. Chỉ đổi trục thì đường cong kiểu phim lệch tới 5–11 mức.
- **Phần chưa làm được** (profile màu, Calibration, Dehaze, Texture, Point Color, Masking, các thanh sáng tối trước 2012) được ghi tên vào preset (`gaps`) và báo cho người dùng.
- **Nhập lại** một file đã nhập thì thay số trong preset cũ, kể cả preset do bản app trước nhập, chứ không sinh bản trùng. File `.xmp` không có thông số chỉnh màu (sidecar của máy ảnh) bị bỏ qua và báo tên.

**Migration:** mỗi lần tăng `schema_version` có một hàm `migrate_vN_to_vN+1` thuần, có test. `engine_version` tăng major khi thuật toán làm đổi pixel. Recipe cũ vẫn render bằng nhánh tương thích, ra đúng từng điểm ảnh như trước.

**Hai thế hệ engine:** `1.x` không có nền phơi sáng; `2.x` có nền phơi sáng và đường cong mới (§2, bước 3, 5, 6 và mức nâng của Blacks). Các bước khác giống nhau. Recipe mới tạo mang `2.0.0`. App không bao giờ tự đổi engine của một recipe đang có.

**Chuyển dự án sang engine 2** (`apps/desktop/src-tauri/src/engine.rs`): người dùng bấm nút trên dải nhắc, cả dự án chuyển trong một giao dịch, mỗi ảnh thêm một mục lịch sử để quay lại được.
- Ảnh đã cân: `normalize.ev` đổi sao cho da người giữ nguyên độ sáng.
- Ảnh có chỉnh Phơi sáng tay: con số đổi theo đường cong mới để chủ thể sáng như cũ (vd. +1,05 thành khoảng +0,62).
- Ảnh chưa chỉnh sáng: sáng bằng JPEG của máy. Ảnh cân dưới 100% nằm giữa JPEG và mức cân.
- Phần chỉnh của cụm cảnh cũng quy đổi; cụm đã khoá vẫn khoá.
- Tương phản và màu theo đường cong mới, nên ảnh trong và đậm hơn dù da sáng như cũ.

### 3.1 Mang chỉnh sửa sang ảnh khác

Dán chỉnh sửa, áp cho cả nhóm ảnh và áp preset theo cùng một quy tắc: `EditRecipe::take_parts` ở `pa-color/src/parts.rs`, và `takeParts` ở `modules/develop/lib/parts.ts`. Hai bên phải cho cùng kết quả. Đối chiếu ngày 2027-01-02 trên 4.000 cặp recipe ngẫu nhiên: không ca nào khác.

Recipe chia thành tám phần, người dùng chọn phần nào được mang theo:

| Phần | Gồm | Chọn sẵn |
| --- | --- | --- |
| Phơi sáng | `basic.exposure` | có |
| Cân bằng trắng | `basic.temp_offset`, `basic.tint_offset` | có |
| Tông sáng tối | `basic.contrast`, `highlights`, `shadows`, `whites`, `blacks`; `tone_curve` | có |
| Màu sắc | `basic.vibrance`, `basic.saturation`, `hsl`, `grade`, `lut_ref` | có |
| Hiệu ứng | `effects` | có |
| Mức da | `skin.smooth`, `skin.even` | không |
| Vùng Người, Nền | các vùng `person` của `local` đang chỉnh mà chưa tô cọ | không |
| Khung cắt | `crop` | không |

`normalize`, `engine_version`, `retouch_ops`, `skin.people` và vùng tự vẽ chỉ đúng với chính một ảnh, nên không thuộc phần nào và không bao giờ đi theo. `preset_ref` đi cùng khi mang cả Tông sáng tối lẫn Màu sắc; mang một nửa thì ảnh vẫn tính là theo preset cũ của nó.

Một số phần được sửa lại cho hợp với ảnh nhận:

- **Nhiệt độ:** các ảnh ấm lên bằng nhau tính theo mired (10⁶/K), so với nền `normalize.temp` của từng ảnh. Cùng thêm một số Kelvin thì ảnh dưới đèn vàng đổi màu nhiều hơn hẳn ảnh ngoài trời. Hai ảnh cùng nền thì chép đúng con số.
- **Khử nhiễu:** chỉ đổi khi nguồn có khử nhiễu, vì nhiễu tuỳ từng ảnh.
- **Vùng Người, Nền:** thay cho vùng cùng loại ở ảnh nhận, vì mỗi ảnh tự tìm người của nó. Nguồn không có vùng nào như vậy thì giữ nguyên.
- **Khung cắt:** chỉ sang ảnh cùng chiều và lệch tỉ lệ không quá 1%. Ảnh khác giữ khung của nó, và kết quả nói rõ có mấy ảnh như vậy. Nguồn không cắt thì ảnh nhận cũng bỏ cắt.

**Áp một lượt** (`batch_edit.rs` ở `pa-desktop`, `modules/batch-edit` ở UI): mọi ảnh ghi trong một giao dịch, mỗi ảnh thêm một mục lịch sử; ảnh vốn đã như vậy thì không ghi. Mỗi lượt là một nhóm job `edit` nhớ mục lịch sử nó đã thêm cho từng ảnh, nên dữ liệu để hoàn tác vẫn còn sau khi mở lại app; thẻ kết quả thì chỉ hiện lượt mới nhất của phiên đang mở. Hoàn tác chỉ trả lại các phần đã mang theo; ảnh đã được chỉnh lại ở đúng những phần đó thì giữ nguyên. Áp cho 1.000 ảnh mất khoảng 0,6 s (bản debug, máy dev i5-10300H).

**Chỉnh cùng lúc** (`modules/develop/lib/live-edit.ts`): thao tác trên ảnh đang mở được làm lại trên từng ảnh của nhóm, ở sáu phần đầu của bảng trên.

- Phơi sáng, Nhiệt độ và Ngả màu **đổi thêm cùng một lượng** (Nhiệt độ theo mired), vì mỗi ảnh đang có số riêng. Các số khác **về cùng một số**. Nhấp đúp hoặc Đặt lại thì mọi ảnh về mặc định.
- Đang kéo thì chỉ tính recipe của những ảnh đang hiện ở dải ảnh; kéo xong hoặc tới lúc lưu mới tính cho cả nhóm. Nhóm 1.000 ảnh kéo mượt như một ảnh: trung vị 16,5 ms một khung hình, P95 44 ms, bằng lúc chỉnh một ảnh (Chrome trên máy dev i5-10300H, dữ liệu giả).
- Mỗi bước Hoàn tác nhớ recipe của mọi ảnh nó đã đổi, kể cả một lượt áp. Các lần tự lưu cách nhau dưới 10 phút của ảnh đi cùng chung một mục lịch sử.

### 3.2 Ảnh đã chỉnh ở ngoài màn Chỉnh màu

Lưới và ảnh xem lớn của Thư viện, màn Soát lỗi và dải ảnh vẽ từng ảnh theo recipe của nó (`modules/edited-photo` ở UI). Shader là shader của preview, nhưng nguồn là JPEG của máy, vì ảnh nào cũng có sẵn và nhẹ. Vì vậy màu chỉ gần đúng; hình đúng là ở màn Chỉnh màu và trong file xuất.

| Phần của recipe | Ảnh nhỏ (320 px) | Ảnh xem lớn (2048 px) |
| --- | --- | --- |
| Cân theo cảnh, tông, màu, LUT, khung cắt, độ trong, viền ảnh | có | có |
| Vùng tự vẽ | chỉ vùng chưa tô cọ | có |
| Hạt phim | không, quá nhỏ để thấy | có |
| Khử nhiễu | không, máy đã khử khi ghi JPEG | không |
| Da, vật đã xoá, bóp eo, vùng Người và Nền | không | không; màn ghi rõ phần nào còn thiếu |

Ảnh không có RAW mà recipe còn ở engine 1 thì hiện JPEG của máy, vì engine đó đọc ảnh nguồn JPEG theo cách khác.

**Đã chỉnh** (`EditRecipe::is_edited`) là recipe có phần do người dùng chỉnh đang làm đổi ảnh. `normalize` không tính, vì cân một lần là mọi ảnh của dự án đều có. Mục còn nằm đó nhưng mọi mức bằng 0 (preset ở độ đậm 0, vùng chưa chỉnh gì, khung cắt cả ảnh) cũng không tính. Dấu này được tính lúc lưu recipe và nằm ở cột `edit_recipe.edited`, nên lưới và bộ lọc không phải đọc recipe của cả dự án.

## 4. AI Culling

### 4.1 Phân tích cho mỗi ảnh (trên preview 2048 px)
1. **Phát hiện mặt** (YuNet / BlazeFace, đầu vào ~640 px): bbox, 5 điểm, điểm tin cậy.
2. **Landmark mặt + biểu cảm** (MediaPipe Face Landmarker v2: landmarker 478 điểm + model blendshape 52 hệ số, ONNX) cho mặt có cạnh ≥ 64 px trên preview và diện tích ≥ 15% mặt lớn nhất, tối đa 8 mặt: cắt hình vuông 1,5 × khung YuNet, xoay cho hai mắt nằm ngang, 256 px, lô cố định 4 mặt. Lưu `presence`, `eyeBlink`, `eyeLookDown`, `eyeSquint` từng mắt, cười, roll.
   - *Đã thử và bỏ (2026-12-20):* Face Mesh v1 + EAR. Mesh v1 luôn vẽ mi hé mở: mắt nhắm rõ cho EAR 0,17–0,25, ngang mắt mở (trung vị 0,25) và cao hơn cười híp (0,12–0,15).
3. **Embedding ảnh** (MobileNetV3-Large, đầu ra lớp gộp trung bình, 224 px): vector 960 chiều, lưu f16, chuẩn hoá L2. Dự án phân tích bằng model cũ chỉ tính lại phần này, không chạy lại mặt và mắt.
4. **Độ nét:**
   - Toàn cục: phương sai Laplacian trên ảnh xám 1024 px, chia theo lưới 4×4, lấy P90 các ô (chủ thể thường chỉ chiếm vài ô).
   - Trên mặt: phương sai Laplacian của crop mặt resize về 128 px, chuẩn hoá theo ISO (hệ số hiệu chỉnh nhiễu).
   - Mờ chuyển động: tỉ lệ năng lượng gradient theo hướng chính / hướng vuông góc.
5. **Phơi sáng:** % pixel cháy (> 0.98) và đen (< 0.02) trên histogram luminance.

### 4.2 Gom burst
1. Sắp ảnh theo `capture_time` (sub-second nếu có), tách theo thân máy (serial) khi có nhiều máy.
2. Ứng viên cùng burst: Δt ≤ `T` (3 s) **và** cosine(embedding) ≥ `S` (0,86). `S` gắn với model embedding, hiệu chỉnh trên 59 cặp gán nhãn bằng mắt ([báo cáo](../reports/embedding-model.md)).
3. Nối chuỗi liền kề; chuỗi dài > 30 ảnh bị cắt dần ở mối nối có cosine thấp nhất.
4. Ảnh không có thời gian chụp: union-find theo embedding trong cửa sổ 20 ảnh theo tên file, cosine ≥ 0,94 (chặt hơn vì thiếu bằng chứng thời gian).
5. Tách theo hãng + dòng máy + serial (`photo.body_serial`). File không ghi serial thì các máy cùng dòng vẫn bị coi là một.

### 4.3 Điểm tổng & chọn best
```text
overall = w1·norm(face_sharpness hoặc global_sharpness)
        + w2·eyes_open_trong_burst
        + w3·(1 − motion_blur)
        + w4·exposure_ok
        + w5·face_frontalness
(mặc định w = 0.35, 0.30, 0.15, 0.10, 0.10; hiệu chỉnh bằng logistic regression trên nhãn Pick của photographer)
```
- **Cài đặt (`pa-culling@2`):** độ nét đưa về 0..1 theo thang log (mặt 5–500, toàn ảnh 15–1000). Thành phần chưa đo được (mắt ở ảnh lẻ, hoặc góc mặt khi không có mặt) bị bỏ khỏi trung bình và trọng số chia lại. Chưa chuẩn hoá theo ISO.
- **Mắt chỉ chấm trong burst:** đo trên 349 ảnh cưới đã chọn và 13 ảnh nhắm mắt công khai, `eyeBlink` 0,5–0,8 xuất hiện ở cả mắt nhắm lẫn cô dâu nhìn xuống và người cười híp; mắt nhắm cũng có `eyeLookDown` cao như nhìn xuống. Vì vậy: với mỗi mặt chủ thể (`presence` ≥ 0,5), ghép cùng người ở các tấm khác của burst (tâm khung lệch ≤ 0,6 cạnh khung, diện tích trong khoảng ×2), mốc = mức khép thấp nhất (`min(blink trái, blink phải)`), `vượt = khép − mốc`; `eyes_open = 1 − clamp((vượt − 0,15) / 0,35)`, ảnh nhiều mặt lấy mặt tệ nhất. Ảnh lẻ không có điểm mắt. Ngưỡng chưa hiệu chỉnh trên burst có chớp mắt thật.
- **Mặt chủ thể:** không phải mặt lớn nhất (trong ảnh sự kiện đó thường là đầu khách mờ ở tiền cảnh) mà là mặt nét nhất trong các mặt tin cậy ≥ 0,6 và có diện tích ≥ 15% mặt lớn nhất.
- **Pick đề xuất:** best của mỗi burst nếu `overall ≥ τ_pick`; ảnh lẻ (không thuộc burst) nếu `overall ≥ τ_single`.
- **Reject đề xuất:** chỉ khi chắc chắn: đen/cháy > 60% diện tích, hoặc nét toàn cục < τ_blur_hard. **Không** loại vì mắt (xem trên); tấm chớp mắt không được chọn làm best và mang lý do `eyes_closed`.
  Chân dung xoá phông (toàn ảnh mờ nhưng có mặt nét) không bị coi là mờ.
- Thanh "độ nghiêm" `s` (0..1, mặc định 0,5) ánh xạ tuyến tính: `τ_pick = 0,15 + 0,6s`, `τ_single = 0,20 + 0,6s`, `τ_blur_hard = 4 + 20s`, ngưỡng cháy/đen `0,8 − 0,4s`.
- **Áp vào cờ:** đề xuất ghi thẳng vào `photo.flag` với `flag_source = ai`. Ảnh người dùng đã quyết định (kể cả bỏ cờ) giữ nguyên; nhóm đã có Pick của người dùng thì AI không Pick thêm.

## 5. Smart Normalize

Bản đang chạy: phép đo `color-stat@1`, bộ giải `normalize-stat@2` (`crates/pa-normalize`; `@1` là bản cho engine 1), nối vào app ở `apps/desktop/src-tauri/src/{measure,proxy,normalize}.rs`. Số đo chất lượng: [báo cáo Phase 4](../reports/phase-4-normalize.md). Hằng số dưới đây hiệu chỉnh trên **một** job cưới.

**Phép đo**, một lần cho mỗi ảnh, trên bản thu nhỏ **512 px** của ảnh làm việc (Rec.2020 tuyến tính, chưa áp recipe), lưu vào bảng `analysis`; cân lại không phải mở RAW.
- **Độ sáng:** luminance trung vị có trọng số tâm khung (σ 0,25 cạnh ảnh), phân vị 1–99%, phần điểm cháy (kênh > 0,98).
- **Màu xám khung hình:** tìm cụm màu dày nhất quanh xám (mean-shift trên `[ln(R/G), ln(B/G)]`, σ 0,15, trọng số √Y, bỏ điểm cháy), kèm phần khung hình ủng hộ nó. *Khác bản thiết kế đầu:* thay cho gray-world + white-patch, vì hai cách đó dễ bị một mảng màu lớn trong khung (tường sơn, váy hồng) kéo lệch.
- **Da:** hai má và trán của mỗi mặt (từ landmark), lấy trung vị trong khoảng P25–P85 luminance để bỏ bóng đổ và điểm bóng.
- **Nguồn sáng tuyệt đối** `(mired, tint)`: đổi mọi ảnh về cùng một mốc (WB daylight của chính máy đó), nên so được các ảnh chụp ở WB khác nhau.

### 5.1 Gom cụm cảnh
- Chia dãy ảnh theo giờ chụp, tách theo thân máy. Ảnh không có giờ chụp đi thành dãy riêng.
- Chọn cách cắt có **tổng chi phí nhỏ nhất** (quy hoạch động): độ lệch của từng ảnh quanh trung vị đoạn (mired /12, tint /10, EV /0,5, đã lọc trung vị 3 ảnh) cộng giá 10 cho mỗi nhát cắt. Nhát cắt rẻ dần theo khoảng nghỉ, còn 15% giá khi nghỉ từ 5 phút.
- EV của một đoạn xét hai giả thuyết và lấy cái khớp hơn: ánh sáng không đổi (đổi khẩu, tốc, ISO thì bù theo EV100), hoặc máy đo sáng tự bám theo ánh sáng.
- *Khác bản thiết kế đầu* (Δt > 3 phút hoặc ΔEV100 > 1,5 thì cắt, rồi gộp đoạn giống nhau): trên job thử, quy tắc đó cho 18 cảnh với lượng sáng cần bù trong cảnh lệch nhau P80 0,62 EV; cách hiện tại cho 33 cảnh, P80 0,48 EV. Chưa cần tới embedding ở bước này.
- Người dùng tách, gộp, khoá được cụm.

### 5.2 Ước lượng cho mỗi cụm
1. **WB:** trung bình theo nghịch đảo phương sai của ba ước lượng độc lập, từng trục mired và tint:

   | Bằng chứng | σ mired | σ tint | Ghi chú |
   |---|---|---|---|
   | Da so với **màu da chuẩn** Lab (62, 12, 17) | 11/√n ⊕ 8 | 12/√n ⊕ 6 | n = tổng độ tin của các mặt, tối đa 4 |
   | Màu xám khung hình | 16/√w | 13/√w | w = phần khung hình ủng hộ |
   | WB lúc chụp; riêng tint thêm quỹ tích Planck | 60 | 12 và 14 | thiếu bằng chứng thì gần như giữ WB lúc chụp |

   Người dùng cộng thêm độ ấm (±30 mired) và độ hồng (±20 tint) chung cho cả buổi.

   Màu da trong bảng đo trên da châu Á. Để hợp với người trong ảnh và gu của người chụp, người dùng chọn **một ảnh màu da chuẩn** cho dự án:
   - Đo da của ảnh đó như đang hiện ra (nền phơi sáng + cân + chỉnh tay phơi sáng, WB; không kể preset, đường cong, LUT). Ảnh nhiều người lấy mặt lớn nhất trong vùng nét.
   - Tìm mục tiêu (L\*, độ ấm, độ hồng) để **trung vị** da của các cảnh chưa khoá bằng ảnh đó: cân thử, bù phần lệch, 4 lượt. Mục tiêu bị kẹp trong dải của thanh trượt; chạm dải thì UI báo.
   - Ảnh chuẩn giữ nguyên hình, cảnh của nó bị khoá. Bỏ ảnh chuẩn thì mục tiêu trở về như trước khi chọn.
2. **EV:** đưa da về **L\* 67** trên ảnh hiển thị (đổi ngược qua tone map của engine 2), rồi trừ nền phơi sáng của từng ảnh vì pipeline đã cộng sẵn; người dùng chỉnh được 55–78. Mặt lớn và rõ có trọng số cao hơn. Ảnh không có mặt suy từ độ sáng giữa khung: `0,68·log2(0,18/Y) + b`, `b` lấy theo các ảnh có mặt của chính job đó (dưới số tối thiểu thì theo độ sáng JPEG của máy, tức nền phơi sáng), không nâng P99 quá L\* 92 (phần chặn này không bao giờ làm ảnh tối hơn JPEG của máy, để cửa sổ cháy sáng không kéo tối cả phòng); độ tin chỉ 0,15. Độ dốc < 1 giữ cảnh tối vẫn hơi tối.
3. **Từng ảnh** = giá trị cụm + phần lệch riêng, kẹp ±0,5 EV, ±10 mired (≈ ±300 K quanh 5500 K), ±8 tint. Phần lệch được **làm mượt theo các ảnh giống nó và chụp gần nó** (σ 25 s, cosine embedding) rồi co lại (0,7 cho EV, 0,5 cho màu) trước khi kẹp. Nếu chỉ kẹp từng ảnh, hai tấm gần như trùng nhau vẫn nhấp nháy tới 1 EV (P80 0,34); có làm mượt thì P80 còn 0,145.
4. **Độ tin** của cụm là tích các hệ số phạt; mỗi hệ số kèm một lý do cho người duyệt. Dưới 0,5 là "cần duyệt".

   | Lý do | Điều kiện | Hệ số |
   |---|---|---|
   | `no_faces` | không ảnh nào có mặt đủ tin | 0,45 |
   | `few_faces` | chỉ một ảnh có mặt, dưới nửa cụm | 0,7 |
   | `no_neutral` | sai số nguồn sáng > 30 mired | 0,6 |
   | `light_conflict` | da và màu xám lệch nhau > 1,6 lần sai số | 0,6 |
   | `uneven_exposure` | lượng sáng cần bù trong cụm lệch > 0,45 EV | 0,6 |
   | `mixed_light` | nguồn sáng từng ảnh lệch > 22 mired hoặc > 14 tint | 0,7 |
   | `out_of_range` | vượt dải của recipe | 0,4 |
5. `strength ∈ [0, 1]` nội suy giữa "không chỉnh" và kết quả trên.

**Giới hạn:** `normalize.temp` neo ở 6500 = WB lúc chụp và chỉ chạy trong 2000–24000 K. Ảnh chụp ngoài trời mà máy để WB đèn vàng chỉ kéo ấm lại được chừng 110 mired, và được báo `out_of_range`.

### 5.3 Về sau (khi có dữ liệu)
Mỗi lần người dùng chỉnh lại `basic.exposure/temp_offset` sau normalize là một nhãn. Có thể học một mô hình nhỏ (gradient boosting trên đặc trưng thống kê, hoặc CNN nhỏ) dự đoán phần sai lệch, áp dụng theo người dùng (cá nhân hoá local).

### 5.4 Trong app
- **Ảnh đo** 512 px được lưu lại (`cache/normalize/`, RGB9E5) để đo da khi kết quả nhận diện mặt tới sau, và để vẽ cả lưới ảnh của một cảnh trên GPU theo recipe hiện tại.
- Ba phần tách nhau: giá trị **máy tính** của từng ảnh (`scene_photo`), phần **người dùng chỉnh cho cả cụm** (`scene.user_*`), và `recipe.normalize` = tổng của hai phần. Cân lại hay đổi mục tiêu không bao giờ cộng dồn.
- **Cân lại** chia lại mọi cụm chưa khoá và bỏ phần chỉnh của chúng. **Đổi mục tiêu** (độ sáng da, độ ấm) giữ nguyên thành viên và phần chỉnh, chỉ tính lại giá trị. Chỉnh, tách hay gộp cụm bằng tay thì cụm tự khoá; cụm đã khoá không bị hai thao tác trên đụng tới.
- **"Áp cho cả cảnh"** từ Chỉnh màu: phần Phơi sáng, Nhiệt độ, Tint chỉnh tay của ảnh chuyển thành phần chỉnh của cụm sao cho chính ảnh đó trông không đổi.
- **Dự án của engine 1:** Cân lại chuyển các cảnh được giải lại và ảnh của chúng sang engine 2; cụm đã khoá và ảnh của nó ở lại engine cũ cho tới khi người dùng chuyển cả dự án (§3).
- Ảnh `Reject` không được cân. Ảnh mới bỏ cờ loại được báo để cân lại.

## 6. Retouch da & Inpainting (Phase 6)

### 6.1 Làm mịn da

Đã cài đặt 2026-12-24: `pa-retouch` (dựng bản đồ), `pa-ai/src/skin.rs` (tìm da), `pa-color/src/skin.rs` và `SKIN_GLSL` (áp bản đồ). Số đo: [báo cáo](../reports/phase-6-skin.md).

**Bản đồ da** (`SkinMap`) là lượng đổi của từng điểm ở độ mạnh tối đa: `[ΔY, Δ(R/G), Δ(B/G)]` tính bằng EV, 8-bit, ±0,75 EV, lưới cạnh dài 2048. Mỗi ảnh dựng một lần, lưu `cache/skin/<ảnh>.<MAP_VERSION>.png`; preview và export đọc cùng file. Trên mỗi điểm, trước cân bằng trắng:

```text
gain = 2^( smooth/100 · ΔY + even/100 · [Δ(R/G), 0, Δ(B/G)] )
```

**Dựng bản đồ**, mọi độ dài tính theo bề rộng khuôn mặt `f`:
1. **Tìm da** bằng model (da mặt + da cơ thể): cả ảnh một lượt, thêm một lượt quanh mỗi mặt. Xác suất 0,5 → 0,9 thành mask 0 → 1, trừ mắt kèm lông mày và môi.
2. **Loang sáng tối:** trên `log2` của độ sáng, chênh giữa ảnh lọc nhẹ (σ = 0,009·f) và guided filter (bán kính 0,06·f) là phần cần bỏ. Mọi phép lọc chỉ tính các điểm trong mask. Chênh lớn (nốt ruồi đậm, nếp cằm, viền mũi) thì trả lại dần.
3. **Vân da:** chi tiết nhỏ hơn mức lọc nhẹ chỉ giảm 40%, nên lỗ chân lông vẫn còn.
4. **Loang màu:** tỉ lệ R/G và B/G kéo về trung bình trong bán kính 0,035·f. Má hồng rộng hơn thế nên còn nguyên.
5. **Nhiều người:** các mặt chia tối đa 4 nhóm theo cỡ, mỗi nhóm lọc theo cỡ của nó, trộn theo khoảng cách tới các mặt.

Ảnh không có mặt cho bản đồ rỗng. Người quay lưng không được làm mịn, vì không có mặt thì không biết cỡ và model dễ nhận nhầm gỗ, cát là da.

**Khác bản thiết kế đầu:** không chạy phép lọc trong shader và không chạy lại lúc xuất. Nhờ đó hai bên khớp nhau tuyệt đối về phép lọc, và kéo thanh trượt không tốn thêm gì. Phép này đứng trước cân bằng trắng chứ không ở sau LUT, nên đổi preset hay phơi sáng không phải tính lại.

**Mức riêng từng người** (cài đặt 2026-12-26). `skin.people` ghi tâm khuôn mặt và mức **thay cho** mức chung của người đó. Bản đồ da mang theo các mặt `(tâm c, cỡ s)` mà nó được dựng từ đó, tối đa 64, `s = √(rộng · cao)` của khung mặt theo cạnh dài.
1. **Ghép mức với mặt:** mỗi mặt lấy mục gần tâm nó nhất trong 0,5·s; không có thì theo mức chung. Mục không trúng mặt nào thì bỏ qua.
2. **Điểm da là của ai:** với `d = (p − c) / s`, khoảng cách tới một người là `|d|`; ở dưới tâm mặt (`d.y > 0`) thì lấy `min(|d|, 0,6 + |d.x| + 0,3·d.y)`, vì thân người nằm dưới mặt. Hệ số 0,3 giữ cho cổ của người đứng trước không bị tính cho người đứng sau.
3. **Ranh giới mềm:** trọng số `max(0, 1 − (khoảng cách − gần nhất) / 0,3)²`, mức tại điểm đó là trung bình có trọng số của `smooth` và `even`.

Mọi người cùng mức thì bỏ qua phép chia này. Rust (`SkinTone`) và GLSL (`skinLevel`) cùng công thức, golden có ca `skin-people`. Phép chia chỉ dựa vào vị trí: tay người này đặt lên người kia thì nhận mức của người kia. Mức riêng không đi theo khi áp preset, dán chỉnh sửa hay áp cho nhiều ảnh, và ảnh nhận giữ nguyên mức riêng của nó.

**Áp cho nhiều ảnh** (`skin_batch.rs` ở `pa-desktop`, `modules/skin-batch` ở UI):
- Mức `skin` của mọi ảnh được ghi trong **một giao dịch**, mỗi ảnh đổi thêm một mục lịch sử. Chỉ đụng tới mức chung của `skin`. Mức mới có hiệu lực ngay, vì bản đồ da thiếu sẽ được dựng lúc mở ảnh hoặc lúc xuất.
- Sau đó mỗi ảnh một job nền `skin_map` dựng sẵn bản đồ, từng ảnh một, ưu tiên thấp hơn phân tích và đo. Dừng các job này không đổi mức da.
- Mức cũ của từng ảnh nằm trong `meta` của nhóm job, nên hoàn tác được cả lượt. Ảnh đã được chỉnh da lại sau lượt đó thì giữ nguyên.
- Nhóm ảnh: cùng cảnh, đã Giữ, hoặc cả dự án, đều trừ ảnh đã loại; ở Thư viện thì là đúng các ảnh đang chọn.
- Mức riêng của một người cũng áp được cho nhiều ảnh, xem dưới.
- Độ sáng và tông da không nằm ở đây: đó là việc của Smart Normalize (§5), gồm nút áp cho cả cảnh và ảnh màu da chuẩn.

**Một người ở mọi ảnh** (cài đặt 2026-12-26; `pa-ai/src/identity.rs`, `pa-ai/src/people.rs`, `people.rs` ở `pa-desktop`):
1. **Nhận diện**, chỉ khi người dùng yêu cầu: mỗi ảnh một job `identify_faces`. Mặt rộng từ 50 px trên ảnh xem trước được cắt thẳng về 112×112 theo 5 điểm mốc YuNet, model cho vector 512 chiều, lưu f16 vào bảng `analysis` (`kind = identity`).
2. **Gom mặt rõ** (rộng từ 80 px, mũi lệch khỏi giữa hai mắt ≤ 0,35 lần khoảng cách hai mắt): gộp dần hai nhóm có độ giống trung bình cao nhất, dừng ở 0,35. Hai nhóm có chung ảnh không bao giờ gộp.
3. **Gán mặt khó** cho nhóm có mặt trung bình giống nhất, từ 0,35; nhóm phải có từ 3 mặt; mỗi người một mặt mỗi ảnh.
4. **Người dùng xem lại:** các mặt của người đó đã chọn sẵn, kém chắc nhất đứng đầu; dưới là tối đa 28 mặt có độ giống từ 0,3, chưa chọn. Nhóm từng đứng chung ảnh với người đó chắc chắn là người khác nên không được gợi ý, dù mặt giống. Mặt được giữ và mặt bị bỏ ra được nhớ theo dự án, là ràng buộc cứng của lần gom sau.
5. **Áp:** ghi mức riêng (`skin.people`) cho từng khuôn mặt, đi chung đường với áp hàng loạt nên hoàn tác được cả lượt. Mức chung và mức của người khác giữ nguyên.

Ảnh thêm vào sau không tự nhận mức: mở lại hộp thoại rồi áp, app chỉ nhận diện phần ảnh mới. Ảnh có JPEG khác khung với RAW (máy tự cắt 16:9) không được tìm tới, vì không biết mặt nằm đâu trên RAW.

**Riêng tư:** vector khuôn mặt là dữ liệu sinh trắc. App hỏi trước khi tính, chỉ lưu trong thư mục dự án, không ghi vào sidecar hay log, và có nút xoá: vector được ghi đè trong SQLite, ảnh nhỏ và danh sách người đã nhớ cũng mất. Mức da đã áp thì giữ.

### 6.2 Xoá vật thể

Đã cài đặt 2026-12-25: `pa-retouch` (vùng tô, dựng miếng vá), `pa-ai/src/inpaint.rs` (LaMa), `pa-color/src/patch.rs` (dán miếng vá), `retouch.rs` ở `pa-desktop` (cache). Số đo: [báo cáo](../reports/phase-6-object-removal.md).

**Recipe chỉ lưu nét cọ** (`InpaintOp`, §3), theo tỉ lệ ảnh đã xoay theo EXIF và chưa cắt. Miếng vá là cache dựng lại được: `cache/retouch/<ảnh>.<băm>.patch`, tối đa 4 GB mỗi dự án. Băm gồm nét cọ, lần thử, model, `PATCH_VERSION`, và băm của những lần xoá **trước đó ở gần**, nên sửa một vùng chỉ phải dựng lại các vùng chạm bối cảnh của nó.

**Miếng vá** (`Patch`) là điểm ảnh Rec.2020 tuyến tính f16 kèm độ che phủ, ở **cỡ gốc**, đứng trước mọi bước màu. Preview dán bản thu nhỏ của nó, bản xuất dán thẳng: hai bên cùng một kết quả, và đổi màu không phải chạy lại AI.

Mỗi lần xoá:
1. **Vùng tô:** nét khoanh kín (`fill`) lấy cả phần bên trong. Các nét gần nhau gộp thành một vùng, nét ở xa dựng riêng.
2. **Nới vùng** 7% cỡ của nó cộng 0,2% cạnh dài ảnh (tối đa 1,6%). Mép mờ của vật nằm ngoài nét tô là nguyên nhân chính làm model vẽ lại bóng ma của vật.
3. **Khung vuông** quanh vùng, rộng gấp 2,2 lần (tối thiểu 1.024 px gốc), đổi sang ảnh hiển thị bằng tone map với nền phơi sáng của ảnh, thu về 512 điểm rồi chạy LaMa.
4. **Bỏ màu lạ:** mỗi điểm vừa dựng tìm mảng ảnh thật giống nhất trong khung (PatchMatch). Chỗ nào lệch hẳn mọi mảng thật thì thay bằng trung bình các mảng đó; nền trơn giữ nguyên của model.
5. **Trả chi tiết:** phóng lên cỡ gốc, ghép phần chi tiết nhỏ và hạt nhiễu của các mảng thật vừa tìm được, để vùng vá không mịn hơn xung quanh.
6. Đổi ngược về tuyến tính, viền mềm bằng 40% phần nới (tối thiểu 2 px).

**"Cách khác"** tăng `variant`: bốn cách dựng quay vòng, khác nhau ở độ rộng khung, độ nới và lật ngang ảnh đưa cho model.

**Thứ tự với phần khác:** mask của bước 4 và bản đồ da dựng trên ảnh **đã xoá**. Lần xoá sau thấy kết quả của lần trước. "Trước" trong so sánh Trước/Sau là ảnh chưa xoá.

**Xuất ảnh:** thiếu miếng vá thì dựng lúc xuất; không dựng được thì ảnh đó báo lỗi, không xuất ảnh còn nguyên vật. Dải ảnh dưới, lưới Thư viện và lưới Cảnh vẫn hiện ảnh chưa xoá.

**Khác bản thiết kế đầu:** không lưu mask và kết quả trong recipe (`mask_ref`, `result_ref`), không chạy nhiều mức cho vùng lớn.

## 7. Body reshape (Phase 7)

> **Kết quả thử 2026-12-25** ([body-reshape](../../spikes/body-reshape/results/body-reshape-2026-12-25-i5-10300H.md)): tách lớp giữ nền thẳng, kéo cả nền thì không. Chỉ 16/125 người trong ảnh cưới thử đủ điều kiện tự động, nên bản đầu là công cụ có người chỉ dẫn (đặt vùng eo, kéo thanh trượt), pose chỉ để gợi ý. Mask lấy từ `skin_segmenter` rồi làm sắc theo ảnh, chưa cần MODNet; áo trắng trên nền sáng là ca khó nhất.

### 7.1 Bóp eo

Đã cài đặt 2026-12-26: `pa-retouch/src/waist.rs`, `segment_person` trong `pa-ai`, `retouch.rs` ở `pa-desktop` (cache). Số đo: [báo cáo](../reports/phase-7-waist.md).

Recipe lưu `{"kind": "waist", "id", "from", "to", "reach", "amount"}` trong `retouch_ops`: đường ngang eo (tỉ lệ ảnh đã xoay theo EXIF, chưa cắt), tầm ảnh hưởng theo độ dài đường, mức 0–100 (100 = hẹp đi 12%).

1. **Lớp nền** (cần AI, một lần cho mỗi vị trí): `skin_segmenter` chạy cả ảnh rồi khung quanh eo → xác suất là người → làm sắc theo màu ảnh gốc bằng guided filter hai lượt → LaMa dựng nền ở đúng phần người che, nền thật còn thấy thì giữ nguyên.
2. **Co** (không cần AI): mỗi điểm lấy từ điểm xa tâm eo hơn, dọc theo đường eo. Lượng co lớn nhất ở eo, tắt theo cos về hai đầu tầm ảnh hưởng, và tắt dần tới hai lần nửa đường eo sang hai bên. Trường này không gấp ảnh. Ở mép, màu lấy từ điểm chắc chắn thuộc thân gần nhất, để không mang viền nền cũ theo.
3. Ghép lên nền đã dựng thành **miếng vá** ở cỡ gốc như §6.2, nên màn Chỉnh màu và bản xuất dùng chung.

Cache: `<ảnh>.<băm>.base.patch` cho bước 1, `<ảnh>.<băm>-<mức>.patch` cho mức đang dùng. Không thấy người ở đường eo thì báo lỗi, không sửa ảnh. Dải mép nhoè rộng quá 5% nửa đường eo thì nhắc người dùng xem kỹ.

### 7.2 Hướng ban đầu cho chạy hàng loạt (chưa làm)

```text
preview 1024 ─► pose (RTMPose, 17 điểm) ─► chọn người mục tiêu (embedding mặt + kích thước + vị trí)
            ─► matting chủ thể (MODNet, alpha mềm)
full-res    ─► vùng ảnh hưởng = dilate(alpha, d) quanh eo/đùi/chân
            ─► inpaint nền trong vùng ảnh hưởng (LaMa, như §6.2) → nền "sạch"
            ─► trường biến dạng (TPS / Moving Least Squares) từ điểm điều khiển:
                 eo: kéo 2 điểm hông-eo vào trong theo pháp tuyến thân, ∝ waist
                 chân: giãn trục dọc dưới gối, ∝ legs, cố định bàn chân/sàn
                 điểm neo cố định: vai, đầu, tay (nếu không chạm eo), viền ảnh
            ─► warp lớp chủ thể (RGB + alpha) bằng cùng trường biến dạng
            ─► composite: out = warped_subject·α' + clean_bg·(1 − α')
```
- **Độ tin cậy:** điểm pose < 0,5 ở hông/gối, mặt bị che, tay chạm eo, nhiều người chồng lấn → `needs_review = true`, mặc định **không áp**.
- **Giới hạn:** mức tối đa cấu hình được (vd. eo ≤ 12% bề ngang, chân ≤ 6% chiều dài). Thanh trượt UI 0–100 ánh xạ lên khoảng này.
- **Kiểm tra đường thẳng:** phát hiện cạnh thẳng mạnh (tường, khung cửa) trong vùng ảnh hưởng. Nếu trường biến dạng chạm vào (vì matting sai) → giảm mức hoặc đưa vào "cần duyệt".
- **Lưu trữ:** chỉ lưu tham số + `model_ref`. Trường biến dạng và nền sạch là cache có thể tính lại.

## 8. Model registry (khởi đầu)

| Tác vụ | Ứng viên | Đầu vào | License (cần xác minh) | Gói | Fallback |
|---|---|---|---|---|---|
| Phát hiện mặt | YuNet | 640 | MIT | core (trong bộ cài) | BlazeFace |
| Landmark mặt + biểu cảm | MediaPipe Face Landmarker v2 (landmarker + blendshape, `tools/model-export/tflite_to_onnx.py`) | 256 / 146 điểm | Apache-2.0 (đã xác minh) | core | không chấm mắt |
| Embedding ảnh | MobileNetV3-Large (12 MB) | 224 | Apache-2.0 | core | pHash + histogram màu |
| Embedding mặt (chọn người) | AuraFace-v1 bản 16-bit (130 MB, `tools/model-export/to_fp16.py`); [kết quả thử](../../spikes/face-identity/results/face-identity-2026-12-26-i5-10300H.md) | 112, cắt thẳng theo 5 điểm mốc | Apache-2.0; tác giả không công bố tên bộ ảnh huấn luyện, cần hỏi lại trước khi bán. ⚠️ Không dùng các file InsightFace đi kèm | retouch | chọn thủ công |
| Tìm da | MediaPipe selfie multiclass (16 MB, `tools/model-export/tflite_to_onnx.py`) | 256, cả ảnh + quanh từng mặt | Apache-2.0 (đã xác minh) | retouch | không làm mịn được, báo thiếu model |
| Pose | RTMPose-m (body 17 điểm) + detector người | 256×192 | Apache-2.0 | reshape | — (tắt tính năng) |
| Matting | MODNet | 512 | Apache-2.0 | retouch | — |
| Inpainting | Big-LaMa (ONNX FP32, 209 MB, `tools/model-export/fix_lama.py`) | 512 | Apache-2.0 (đã xác minh; huấn luyện trên Places2, cần xem lại điều khoản của bộ ảnh trước khi bán) | retouch | không xoá được, báo thiếu model |

Mỗi mục trong registry ghi: `name@version`, `sha256`, `input_spec` (kích thước, mean/std, layout), `output_spec`, `ep_tested` (DML/CoreML/CPU), `license`, `weights_license`, `dataset`, `commercial_ok`, `golden_input → golden_output`.

## 9. Lập lịch job & tài nguyên

| Lớp tài nguyên | Số luồng mặc định | Job tiêu biểu |
|---|---|---|
| `io` | 4 | quét, đọc EXIF, embedded preview |
| `cpu` | số nhân − 2 | demosaic, render export, thumbnail |
| `gpu` | 1 hàng đợi (batch hoá trong worker) | inference (phân tích culling chạy ở lớp `cpu`, tối đa 2 ảnh cùng lúc; supervisor xếp suy luận tuần tự, để tiền xử lý chồng lên GPU) |
| `ui-priority` | luôn chen đầu | giải mã ảnh đang mở trong Develop |

- Ưu tiên: thao tác tương tác > nhập > phân tích > xuất (người dùng đổi được thứ tự).
- Giới hạn RAM: mỗi job render full-size ước lượng `W·H·16 byte`. Scheduler không chạy song song quá ngân sách RAM (mặc định 50% RAM trống). Job xuất chạy **2–3 ảnh cùng lúc** (ADR-12): mỗi ảnh tự song song khi demosaic, nhiều ảnh cùng lúc để che phần `unpack` đơn luồng.
- Khi người dùng đang kéo thanh trượt: tạm hạ ưu tiên job nền để giữ fps.

## 10. Kiểm thử chất lượng

| Loại | Nội dung | Khi chạy |
|---|---|---|
| Golden màu | preview GLSL (headless) và CPU, ΔE2000 | mọi PR chạm `pa-color` / shader |
| Golden model | output tensor trên input cố định, sai lệch < 1e-3 | khi đổi model / EP / `ort` |
| Bộ đánh giá culling | precision/recall Pick, tỉ lệ Reject sai | mỗi lần đổi ngưỡng/model, báo cáo trong PR |
| Bộ đánh giá normalize | độ lệch EV/ΔE trong cụm (`normalize_report.rs` trong `pa-desktop`), so với chỉnh tay của photographer (chưa có dữ liệu) | như trên |
| Hiệu năng | benchmark nhập/develop/export trên máy tham chiếu | hằng tuần + trước phát hành |
| Tương thích RAW | ≥ 30 file mẫu từ các dòng máy phổ biến | khi nâng LibRaw |
