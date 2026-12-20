# modules/develop

Module Develop (chỉnh màu không phá huỷ real-time, Phase 1): tải ảnh làm việc `RGBA16F` từ `FrameServer` (ADR-09), render qua `@photo-auto/gl-pipeline` (WebGL2 + LUT 65³ nướng trên GPU), cung cấp thanh trượt Basic / Tone Curve / HSL 8 kênh / Creative `.cube` LUT, cắt & xoay (`R`), so sánh Trước/Sau (`\`), hoàn tác (`Ctrl+Z`) và lưu lịch sử vào `pa-catalog`.

## Bố cục

Theo các app chỉnh ảnh chuyên nghiệp: Toolbar trên cùng; panel trái (Preset, Lịch sử, Sao chép/Dán); vùng ảnh ở giữa với thanh Trước/Sau và zoom; panel phải (Histogram + thông số chụp, Cắt & Xoay, Cơ bản, Tone Curve, HSL, LUT); filmstrip dưới cùng là nơi duy nhất để chuyển ảnh.

Phím tắt: `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` bật/tắt thanh quét Trước/Sau, `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`, `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` mở hộp thoại Xuất, `Tab` ẩn/hiện hai panel, `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` về Thư viện, `R` mở công cụ Cắt & Xoay. Zoom: `Ctrl` + lăn chuột quanh con trỏ (12,5–800%).

Công cụ Cắt & Xoay: kéo cạnh/góc để đổi khung (`Shift` giữ tỉ lệ đang có, `Alt` đối xứng quanh tâm), kéo trong khung để di chuyển, kéo ngoài khung để căn thẳng (`Shift` bắt theo độ nguyên), nhấp đúp trong khung hoặc `Enter`/`R` để xong, `Esc` huỷ, `X` đảo dọc/ngang, `O` đổi lưới (1/3, tỉ lệ vàng, lưới, đường chéo), mũi tên dịch khung (`Shift` ×10). Khung luôn nằm trong ảnh khi xoay; vùng cắt lưu trong `recipe.crop` và áp khi xuất (`pa-render/src/crop.rs`).

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: xuất `DevelopWorkspace`, `DEVELOP_SHORTCUTS`, `CROP_SHORTCUTS` |
| `types/index.ts` | Kiểu DTO từ Rust (`FrameDescriptor`, `StoredRecipe`, `HistoryEntry`, `LoadedCubeLut`, `PresetItem`) |
| `api/develop.keys.ts` | Khoá React Query của module `develop` |
| `api/develop.api.ts` | Hàm gọi lệnh Tauri (`develop_*`) qua `@/core/ipc` |
| `store/develop.store.ts` | State UI cục bộ (Zustand): `recipe` đang chỉnh, `beforeMode`, LUT đang nạp (+ lỗi nạp LUT), ngăn xếp Undo/Redo, trạng thái công cụ Cắt (`cropMode`, tỉ lệ khoá, lưới, vùng cắt lúc mở để Huỷ) |
| `lib/crop-geometry.ts` | Hình học vùng cắt thuần (không React): đổi `CropRect` ↔ khung theo pixel, ràng buộc khung trong ảnh xoay, resize/di chuyển/xoay, tỉ lệ khung, nhãn kích thước |
| `lib/shortcuts.ts` | Mô tả phím tắt cho bảng phím tắt; sửa cùng chỗ xử lý phím |
| `hooks/use-creative-lut-sync.ts` | Giữ LUT trên GPU khớp `recipe.lut_ref.hash` (mở ảnh, áp preset, hoàn tác, dán): đọc LUT từ kho của dự án qua `develop_load_lut`, cache React Query theo hash |
| `components/develop-workspace.tsx` | Component gốc của route `/develop/:photoId`: ghép bố cục, tải dữ liệu, tự lưu, phím tắt, chuyển ảnh |
| `components/develop-toolbar.tsx` | Thanh trên: quay lại, tên ảnh + vị trí, Undo/Redo, ẩn/hiện panel, sidecar, trạng thái lưu, nút "Xuất…" (mở hộp thoại Xuất qua prop `onExport`) |
| `components/develop-left-panel.tsx` | Panel trái: Preset (tìm, áp, tạo, nhập `.xmp`, xoá), Lịch sử, Sao chép/Dán |
| `components/develop-canvas.tsx` | Vùng ảnh WebGL2 bọc `GlColorPipeline`: tải `Uint16Array` từ `FrameServer`, canvas theo kích thước vùng đã cắt, zoom Vừa khung/1:1/`Ctrl`+lăn quanh con trỏ, kéo để di chuyển, thanh Trước/Sau, phím của công cụ Cắt |
| `components/crop-overlay.tsx` | Lớp SVG của công cụ Cắt chồng lên canvas: phủ tối ngoài khung, 8 tay nắm, lưới hướng dẫn, kéo để resize/di chuyển/xoay, nhãn kích thước/góc |
| `components/crop-panel.tsx` | Mục "Cắt & Xoay" ở panel phải: tỉ lệ khung, đảo hướng, thanh Căn thẳng ±45°, xoay 90°, lưới, Đặt lại/Huỷ/Xong |
| `components/develop-controls.tsx` | Panel phải: Histogram + thông số chụp, Cắt & Xoay, Cơ bản, Tone Curve (điểm/tham số), HSL 8 kênh, LUT `.cube`, Đặt lại tất cả |
| `components/compare-split.tsx` | Thanh quét Trước/Sau chồng lên ảnh: kéo tay hoặc tự động quét qua lại, ảnh "Trước" chụp sẵn một lần mỗi ảnh |
| `components/tone-curve-editor.tsx` | Trình sửa Tone Curve dạng điểm (SVG): thêm/kéo/xoá điểm, vẽ đường cong bằng `sampleToneCurve1024` |
| `components/slider-row.tsx` | Một hàng thanh trượt: nhãn, giá trị, dải màu (nhiệt độ/tint/HSL), nhấp đúp để đặt lại |
| `components/collapsible-section.tsx` | Mục thu gọn dùng chung cho hai panel, có nút đặt lại mục |
| `components/histogram-chart.tsx` | Biểu đồ Histogram RGB + Luma (SVG) cập nhật trực tiếp từ WebGL2 |
| `components/develop-filmstrip.tsx` | Filmstrip dưới: ← →, vị trí, thumbnail (cờ, sao, nhãn màu), lọc Tất cả / Giữ / Có sao |
