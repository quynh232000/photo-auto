# packages/gl-pipeline

`@photo-auto/gl-pipeline`: bản cài đặt WebGL2 / GLSL 300 es của pipeline màu, khớp 1-1 với crate `pa-color` (ADR-03, ADR-05, [05-pipeline-spec.md](../../docs/design/05-pipeline-spec.md)).

## Cấu trúc

| Đường dẫn | Vai trò |
| --- | --- |
| `src/index.ts` | Public API duy nhất của package |
| `src/types.ts` | Kiểu `EditRecipe`, `HslBand`, `ToneCurve`, `ColorGrade`, `Lut3DData`, `ToneMaskData`, `SkinRetouch`, `SkinMapData`, `RetouchOp`, `LocalArea`, `PresetRef`, `PersonMaskData` khớp `pa-color`; `RetouchTiles` (các vùng ảnh đã xoá vật thể); `SourceImage` (ảnh nguồn RGBA16F hoặc RGB9E5) |
| `src/math.ts` | Ma trận WB Bradford + Exposure (Kim 2002), mức đổi sáng của Highlights / Shadows / Whites / Blacks, đường cong tone map của hai engine (`engineOf`, `filmCurve`), `NOMINAL_BASELINE_EV` và lấy mẫu Tone Curve 1024 điểm (Fritsch–Carlson), chung (`sampleToneCurve1024`) và từng kênh (`sampleCurveChannels`); `normalizedTemp`: nhiệt độ của ảnh sau lớp Smart Normalize, trước khi cộng phần chỉnh tay (K); `neutralOffsets`: phần chỉnh tay Nhiệt độ và Ngả màu để một màu thành trung tính |
| `src/auto.ts` | `autoTone`: gợi ý Phơi sáng, Vùng sáng/tối, Điểm trắng/đen từ điểm ảnh; `averageAt`: màu trung bình quanh một điểm cho ống hút cân bằng trắng. Chỉ ra giá trị thanh trượt, không thêm bước màu |
| `src/skin.ts` | Mức chỉnh da của từng người: ghép mức riêng với khuôn mặt (`skinPersonOf`), dựng uniform cho shader |
| `src/effects.ts` | Hiệu ứng cả ảnh: `effectsOf`, `withEffects`, `mergeEffects`, `needsToneMask`, dựng uniform Độ trong, viền, khử nhiễu, hạt phim |
| `src/grade.ts` | Màu theo vùng sáng tối (bước 9a): `gradeOf`, `withGrade`, `NO_GRADE`, dựng uniform cho shader nướng LUT; cùng công thức với `pa-color/src/grade.rs` |
| `src/local.ts` | Chỉnh từng vùng: `localOf`, `isLocalActive`, `needsPersonMask`, vẽ nét cọ ra lưới (`StrokeLayer`), dựng uniform cho shader |
| `src/shaders.ts` | Vertex shader toàn màn hình, fragment shader nướng LUT 65³ (bước 7–10) và fragment shader hiển thị (làm mịn da, bước 2–6, chỉnh từng vùng + nội suy tứ diện + sRGB) |
| `src/gl-pipeline.ts` | Lớp `GlColorPipeline`: quản lý ngữ cảnh WebGL2, nạp ảnh làm việc `RGBA16F` kèm mask tông `RG32F` do Rust tính, nướng LUT 65³ vào atlas `RGBA32F` và vẽ lên canvas; `displayLutKey` cho biết hai recipe có dùng chung được một LUT không; `createImage` / `bindImage` / `deleteImage` giữ sẵn nhiều ảnh trên GPU; `setImageSkin` gắn bản đồ da cho một ảnh; `setImagePerson` gắn mask người, `setShownArea` tô đỏ một vùng chỉnh; `setImageRetouch` dán các vùng đã xoá vật thể, `showRetouch` đổi qua lại với ảnh gốc để so sánh; `createImageSmoothly` nạp ảnh lớn theo dải để giao diện không khựng; `createImageFromDisplay` dựng ảnh từ JPEG xem trước; mipmap để vẽ thu nhỏ không răng cưa; `computeHistogram` đếm ở nền; `readScene` đọc về ảnh tuyến tính thu nhỏ; `renderThumbnail` vẽ một ảnh nhỏ theo recipe khác mà không đụng tới canvas; `setCrop` (vùng cắt/xoay qua ma trận UV `uUvXform`), `setOutsideColor` (màu vùng ngoài ảnh khi xoay, alpha 0, bỏ khỏi histogram) |
| `src/crop.ts` | `FULL_CROP`, `isIdentityCrop`, `cropOutputSize` (kích thước canvas sau cắt), `cropUvMatrix`: cùng quy ước với `pa-render/src/crop.rs` |
| `golden/run-gpu.mjs` | Bước GPU của golden-image test ADR-03: đóng gói `src/` bằng esbuild, render từng recipe trong trình duyệt headless (`playwright-core`, Edge/Chrome có sẵn), ghi điểm ảnh để `pa-color` so ΔE2000 |

## Kiểm tra

```powershell
mise exec -- pnpm check:types
mise exec -- pnpm test:golden   # ở gốc repo; so với pa-color CPU
```

Biến môi trường của `golden/run-gpu.mjs`: `PA_GOLDEN_BROWSER` (`msedge` mặc định trên Windows, `chrome` nơi khác, hoặc `chromium`), `PA_GOLDEN_BROWSER_PATH` (file chạy trình duyệt), `PA_GOLDEN_SWIFTSHADER=1` (WebGL phần mềm như CI).
