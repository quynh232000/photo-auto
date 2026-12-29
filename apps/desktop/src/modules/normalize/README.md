# modules/normalize

Module Cân theo cảnh (W3, Smart Normalize): màn **Cảnh** (`/normalize`). App chia buổi chụp thành các cảnh theo ánh sáng, bù phơi sáng và cân bằng trắng để da người sáng đều và màu trắng trung tính; người dùng duyệt theo cảnh thay vì từng ảnh. Thuật toán nằm ở [`pa-normalize`](../../../../../crates/pa-normalize/README.md), đo ảnh và ghi kết quả ở [`pa-desktop`](../../../src-tauri/README.md).

## Màn hình

```
┌ Cân theo cảnh · 31 cảnh, 313 ảnh ─── cỡ ảnh · Trước/Sau · Bỏ cân · Cân lại ┐
│ (hàng thứ hai chỉ hiện khi có điều cần biết: đang đo, ảnh chưa cân, lỗi)   │
├ Danh sách cảnh ┬ Ảnh của cảnh đang xem ┬ Chỉnh cảnh ────────────────────────┤
│ ảnh đại diện   │ vẽ trực tiếp theo     │ lý do cần duyệt, khoá              │
│ giờ, số ảnh, K │ recipe của từng ảnh   │ Phơi sáng, Lạnh/Ấm, Lục/Hồng       │
│ Cần duyệt/Khoá │                       │ gộp cảnh trước / sau               │
│                │                       │ Cả buổi chụp: ảnh màu da chuẩn,    │
│                │ [thanh ảnh đang chọn] │ da, hai thanh tông, độ mạnh        │
└────────────────┴───────────────────────┴────────────────────────────────────┘
```

- **Cân** đo những ảnh chưa đo (chạy nền trong hàng đợi, rời màn vẫn chạy tiếp) rồi chia cảnh và tính. **Cân lại** tính lại mọi cảnh chưa khoá. App tắt giữa chừng thì lần mở dự án sau đo tiếp phần còn lại; vào màn Cảnh lúc còn đang đo thì đo xong app tự cân.
- **Kéo thanh trượt** của cảnh thì mọi ảnh đang hiện đổi ngay (giao diện tự tính, `lib/preview.ts`); thả tay mới ghi. Cảnh vừa chỉnh, tách hay gộp thì tự khoá, để lần Cân lại sau không xoá công của người dùng.
- **Tách, gom, chuyển, gộp** đều là một lệnh `normalize_regroup` với danh sách ảnh khác nhau.
- **Màu da chuẩn** (nút trên thanh chọn, hoặc `R`): lấy da của một ảnh, đúng như đang hiện ra, rồi cân mọi cảnh chưa khoá cho giống. Ảnh đó giữ nguyên hình, cảnh của nó tự khoá. Ảnh nhiều người thì app lấy mặt lớn nhất trong vùng nét. Kéo thanh trượt sau đó không làm mất ảnh chuẩn, nhấp đúp thanh thì về đúng màu da của ảnh; bỏ ảnh chuẩn thì mục tiêu trở về như trước khi chọn.
- **Mất ảnh đo:** ô vẽ từ ảnh thu nhỏ trong `cache/normalize/`. Cache bị xoá hoặc hỏng thì ô báo "Mất ảnh đo, bấm Cân lại"; lần cân đó chỉ đo lại các ảnh thiếu, xong thì ô tự vẽ lại.
- **Phần lễ** (Vu quy, Rước dâu…): chọn ở panel phải cho cả cảnh; bảng "Các phần lễ" đếm ảnh Giữ của từng phần (chưa giữ ảnh nào thì đếm mọi ảnh không bị loại) và báo phần có ảnh nhưng ít hơn mức tối thiểu. Nhãn lưu theo ảnh nên Cân lại, tách, gộp không làm mất. Danh sách phần sửa được theo từng dự án.
- **Cần duyệt** là cảnh có độ tin dưới 0,5 và chưa khoá. Đang lọc theo mục này thì khoá xong tự sang cảnh kế tiếp.
- Mở một ảnh ở Chỉnh màu (`D`, `Enter` hoặc nhấp đúp), `Esc` để quay lại đúng cảnh, đúng ảnh.

## Quy ước

- Id cảnh là id nhỏ nhất trong các ảnh của nó, nên đổi khi cảnh bị chia lại; `findCurrent` tìm cảnh gần nhất đứng trước.
- Phần chỉnh của người dùng (`userEv`, `userWarmth`, `userTint`) luôn tách khỏi số máy tính. Độ ấm tính bằng **mired** (dương là ấm hơn), EV theo stop.
- `strength` của ảnh khác `strength` chung nghĩa là ảnh đó được chỉnh riêng ở Chỉnh màu; kéo Độ mạnh chung không đụng tới nó.
- Module khác không import kết quả cân; Chỉnh màu báo thay đổi qua khoá React Query `["normalize","results"]`.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `NormalizeWorkspace`, `NORMALIZE_SHORTCUTS`; `PhotoTile` + `PhotoTileProvider` để màn khác vẽ ảnh nhỏ theo recipe |
| `types/index.ts` | Kiểu khớp JSON từ Rust (`NormalizeOverview`, `SceneView`, `MeasureProgress`…), `DEFAULT_SETTINGS` |
| `api/normalize.api.ts` | Lệnh `normalize_*`, `ceremony_*`, `project_current`, đọc LUT sáng tạo |
| `api/normalize.keys.ts` | Khoá React Query; mọi thứ đổi theo kết quả cân nằm dưới `results()` |
| `store/normalize.store.ts` | Zustand: cảnh và ảnh đang chọn, Trước/Sau, bộ lọc, phần đang kéo, việc sẽ làm khi đo xong |
| `hooks/use-normalize.ts` | Đọc kết quả và tiến độ; `useSceneActions` gom mọi thao tác ghi (không ném lỗi, lỗi nằm ở `error`) |
| `hooks/use-ceremony.ts` | Đọc phần lễ, đặt phần cho cảnh, sửa danh sách phần |
| `hooks/use-balance.ts` | Luồng "đo rồi cân" của nút Cân |
| `hooks/use-preview.ts` | Recipe để vẽ: đã lưu + phần đang kéo, theo Trước/Sau |
| `hooks/use-scene-shortcuts.ts` | Bắt phím của màn |
| `lib/preview.ts` | Đổi lớp `normalize` ở phía UI, khớp `combine` trong `normalize.rs` |
| `lib/tile-renderer.ts` | Vẽ hàng chục ảnh nhỏ bằng **một** ngữ cảnh WebGL dùng chung rồi chép sang canvas của ô |
| `lib/labels.ts` | Lý do cần duyệt, giờ chụp, định dạng số |
| `lib/shortcuts.ts` | Mô tả phím tắt cho bảng phím tắt; sửa cùng `hooks/use-scene-shortcuts.ts` |
| `components/normalize-workspace.tsx` | Component gốc: chưa mở dự án / chưa cân / duyệt cảnh |
| `components/normalize-welcome.tsx` | Màn cân lần đầu, nhắc Phân tích AI trước |
| `components/normalize-toolbar.tsx` | Đầu trang và các dòng nhắc |
| `components/measure-status.tsx` | Tiến độ đo kèm nút Dừng |
| `components/scene-review.tsx` | Ghép ba cột; quyết định mỗi phím, mỗi nút làm gì |
| `components/scene-list.tsx` | Cột trái: các cảnh, lọc cần duyệt |
| `components/scene-grid.tsx` | Lưới ảnh ảo hoá của cảnh |
| `components/photo-tile.tsx` | Một ô vẽ theo recipe |
| `components/photo-tile-provider.tsx` | Bộ vẽ dùng chung cho các ô đặt ở màn của module khác |
| `components/scene-selection-bar.tsx` | Thanh nổi: tách, gom, chuyển cảnh, chọn màu da chuẩn, mở Chỉnh màu |
| `components/ceremony-picker.tsx` | Ô chọn phần lễ của cảnh đang xem |
| `components/ceremony-summary.tsx` | Bảng đếm ảnh theo phần lễ, báo phần còn ít |
| `components/ceremony-editor.tsx` | Hộp thoại sửa danh sách phần lễ |
| `components/scene-panel.tsx` | Panel phải: chỉnh cảnh, mục tiêu cả buổi và thẻ ảnh màu da chuẩn |

## Hot path

Kéo thanh trượt ở cảnh 60 ảnh với 22 ô đang vẽ: trung vị 16,6 ms, P95 20 ms một khung hình (i5-10300H, đồ hoạ tích hợp Intel UHD, bản release). Giữ được vậy nhờ:

- ảnh đo và mask chỉ tải một lần lên GPU (LRU trong `TileRenderer`), kéo thanh trượt chỉ chạy lại shader;
- mọi yêu cầu vẽ trong một khung hình được gộp, ảnh dùng chung đường cong / HSL / LUT vẽ liền nhau;
- phần đang kéo ở Zustand, không ghi xuống Rust cho tới khi thả tay.

## Phụ thuộc

- `@/core/ui`, `@/core/ipc`, `@/core/lib`, `@photo-auto/gl-pipeline`.
- `@/modules/develop`: chỉ `developKeys`, để Chỉnh màu đọc lại recipe sau khi cân. `develop` không import ngược lại.
- `@/modules/engine`: dải nhắc chuyển nền màu, và khoá để đếm lại sau khi cân (Cân lại chuyển các cảnh chưa khoá sang nền mới).
- Ảnh đo và mask tải từ `FrameServer` (ADR-09), không qua `invoke`.

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở dự án đã Phân tích AI rồi vào Cảnh. Đo bằng số trên một dự án thật: test `report_on_project` trong [`normalize_report.rs`](../../../src-tauri/src/normalize_report.rs).
