# modules/develop

Module Develop (chỉnh màu không phá huỷ real-time, Phase 1): tải ảnh làm việc `RGBA16F` từ `FrameServer` (ADR-09), render qua `@photo-auto/gl-pipeline` (WebGL2 + LUT 65³ nướng trên GPU), cung cấp thanh trượt Basic / Tone Curve / HSL 8 kênh / Creative `.cube` LUT, so sánh Trước/Sau (`\`), hoàn tác (`Ctrl+Z`) và lưu lịch sử vào `pa-catalog`.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: chỉ xuất `DevelopWorkspace` |
| `types/index.ts` | Kiểu DTO từ Rust (`FrameDescriptor`, `StoredRecipe`, `HistoryEntry`, `LoadedCubeLut`) |
| `api/develop.keys.ts` | Khoá React Query của module `develop` |
| `api/develop.api.ts` | Hàm gọi lệnh Tauri (`develop_*`) qua `@/core/ipc` |
| `store/develop.store.ts` | State UI cục bộ (Zustand): `recipe` đang chỉnh, `beforeMode`, LUT đang nạp, ngăn xếp Undo/Redo |
| `components/develop-canvas.tsx` | Canvas WebGL2 bọc `GlColorPipeline`, tải mảng `Uint16Array` từ `FrameServer` và vẽ 60 fps |
| `components/histogram-chart.tsx` | Biểu đồ Histogram RGB + Luma (SVG 64 cột) cập nhật trực tiếp từ WebGL2 |
| `components/develop-controls.tsx` | Thanh bên chỉnh màu: Histogram, Cơ bản, Tone Curve, HSL 8 kênh, `.cube` LUT, Preset, lịch sử |
| `components/develop-workspace.tsx` | Component gốc của route `/develop/:photoId`, Copy/Paste, xuất `.pa.json`, tự lưu & phím tắt |
