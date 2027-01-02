# modules/library

Module Thư viện ảnh (W1): tạo/mở dự án, nhập thư mục RAW/JPEG chạy nền, duyệt lưới ảnh ảo hoá, lọc theo cờ/sao/nhãn màu/đã chỉnh hay chưa/thư mục nguồn, xem lớn (Loupe) và phím tắt chuẩn photographer.

Lưới và ảnh xem lớn hiện **đúng chỉnh sửa của từng ảnh** (module [`edited-photo`](../edited-photo/README.md)): dán, áp preset hay hoàn tác xong là thấy đổi ngay.

- **Xem ảnh gốc:** giữ `\` ở lưới hoặc ở ảnh xem lớn, hoặc giữ nút **Ảnh gốc**; thả ra thì về lại.
- **Đã chỉnh:** ảnh người dùng đã chỉnh mang dấu thanh trượt ở góc dưới trái, và lọc được Đã chỉnh / Chưa chỉnh kèm số ảnh. Mới chỉ được cân theo cảnh thì vẫn là chưa chỉnh.
- **Màu chỉ gần đúng** vì vẽ từ JPEG của máy. Làm mịn da, vật đã xoá, bóp eo, vùng Người và Nền chưa hiện ở đây, và ảnh xem lớn ghi rõ phần nào còn thiếu.

Sau mỗi lần nhập xong (job `import_source` kết thúc `done`), nếu có ảnh chưa có recipe mà cạnh file gốc có sidecar `.pa.json`, dải nhắc dưới thanh công cụ hỏi **Khôi phục** / **Bỏ qua** (ADR-04: ảnh đã có recipe không bị đè). Mở dự án không tự hỏi, để không nhắc lại những ảnh đã bỏ qua.

Đầu trang có ba hàng: dự án + nhập/xuất, các bước chọn ảnh (Phân tích AI → Lọc tự động → Duyệt nhóm) và bộ lọc. Chỉ việc nên làm tiếp theo mang màu nhấn. Chọn ảnh thì hiện thanh thao tác nổi dưới lưới; rê chuột lên ảnh có nút giữ/loại nhanh.

Bước **Phân tích AI** chạy nền cho mọi ảnh còn thiếu kết quả (dừng và chạy tiếp được). Ảnh đã phân tích hiện khung mặt và số đo thô ở chế độ xem lớn.

Đổi dự án (tạo, mở, đóng) thì bỏ mọi dữ liệu đã đọc của **mọi** module, vì id ảnh đánh số lại từ đầu trong từng dự án (`useProjectSwitch` trong `hooks/use-library.ts`).

Khi đã có ảnh phân tích, thanh **lọc tự động** (module `culling`) gợi ý giữ/loại; lưới hiện điểm AI, huy hiệu viền rỗng cho gợi ý của AI (nền đặc là người dùng chọn) và nút số ảnh của nhóm để mở màn duyệt (phím `G`). Bộ lọc có thêm điểm AI tối thiểu và **Thu gọn nhóm**.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: xuất `LibraryWorkspace` (nhận `onExport`), `LIBRARY_SHORTCUTS`, `LIBRARY_COMMANDS` và các kiểu domain |
| `types/index.ts` | Kiểu dữ liệu khớp JSON camelCase từ `pa-catalog`, `pa-jobs`, `pa-desktop` |
| `api/library.keys.ts` | Khoá React Query cho dự án, thư mục nguồn, lưới ảnh, số ảnh đã chỉnh, ứng viên sidecar, phân tích AI |
| `api/library.api.ts` | Hàm gọi lệnh Tauri qua `@/core/ipc` |
| `api/analysis.api.ts` | Lệnh `analysis_*`: bắt đầu, dừng, tiến độ, kết quả một ảnh |
| `api/collections.api.ts` | Lệnh bộ sưu tập và `library_match_codes` |
| `api/client-photos.api.ts` | Lệnh chọn ảnh khách gửi và tìm ảnh gốc của một ảnh |
| `api/cameras.api.ts` | Lệnh đọc thân máy và chỉnh lệch giờ |
| `store/library.store.ts` | State UI cục bộ (Zustand): bộ lọc, vùng chọn, ảnh đang xem lớn, đang xem ảnh gốc, cỡ ô, tiến độ nhập, số lần nhập xong và trạng thái bỏ qua lời nhắc sidecar |
| `hooks/use-library.ts` | Hook React Query + lắng nghe event `jobs:event` để cập nhật tiến độ và lưới ảnh (chỉ tính nhóm job nhập, không tính job xuất hay đo), ghi nhận job nhập xong; đổi dự án; `useFlagCounts`, `useEditedCounts`; `useSidecarCandidates`, `useRestoreSidecars` |
| `hooks/use-library-shortcuts.ts` | Bắt phím: cờ, sao, nhãn, mở ảnh (đổi được, xem `lib/shortcuts.ts`); mũi tên, `Space`/`Enter`, `Esc` cố định |
| `hooks/use-hold-original.ts` | Giữ phím để xem ảnh gốc, thả ra thì về lại |
| `hooks/use-collections.ts` | Hook bộ sưu tập: danh sách, lưu, bỏ ảnh, xoá, tìm theo mã |
| `hooks/use-client-photos.ts` | Tìm ảnh gốc lần lượt cho nhiều ảnh khách gửi, dừng và chạy tiếp được |
| `hooks/use-cameras.ts` | Hook thân máy: danh sách, lưu độ lệch giờ |
| `hooks/use-analysis.ts` | Hook tiến độ (đọc mỗi giây khi còn ảnh chờ), bắt đầu/dừng, kết quả một ảnh |
| `lib/shortcuts.ts` | Lệnh và phím mặc định của Thư viện |
| `lib/crop-box.ts` | Đặt khung mặt lên ảnh đã cắt và xoay |
| `lib/clock.ts` | Khoá thân máy, đọc và viết độ lệch giờ |
| `lib/format.ts` | Định dạng tên file, tốc độ màn trập, bảng màu nhãn |
| `components/library-workspace.tsx` | Component gốc ghép toàn bộ màn hình Thư viện |
| `components/project-welcome.tsx` | Màn chào tạo dự án mới hoặc mở dự án có sẵn |
| `components/library-toolbar.tsx` | Đầu trang: dự án, nhập/xuất, các bước chọn ảnh |
| `components/library-filters.tsx` | Hàng lọc (cờ kèm số ảnh, sao, nhãn, đã chỉnh hay chưa, điểm AI, nhóm, thư mục, bộ sưu tập), nút Danh sách khách gửi và cỡ ô lưới |
| `components/client-list-dialog.tsx` | Hộp thoại tìm ảnh khách chọn: hai tab theo mã và theo ảnh, phần lưu vào bộ sưu tập |
| `components/client-codes-panel.tsx` | Tab theo mã: ô dán tin nhắn và kết quả |
| `components/client-photos-panel.tsx` | Tab theo ảnh: vùng thả ảnh, tiến độ, ảnh khách đặt cạnh ảnh gốc |
| `components/match-results.tsx` | Nhóm kết quả và dãy ảnh bấm để chọn, dùng chung cho hai tab |
| `components/camera-clock-dialog.tsx` | Hộp thoại chỉnh giờ máy ảnh, gõ tay hoặc tính từ hai ảnh chụp cùng lúc |
| `components/selection-bar.tsx` | Thanh thao tác nổi cho ảnh đang chọn: dán chỉnh sửa (chọn được phần mang theo) và áp preset qua module `batch-edit`, thêm/bỏ khỏi bộ sưu tập, nút Chỉnh da mở hộp thoại của `skin-batch` |
| `components/photo-marks.tsx` | Cụm nút giữ/loại, sao, nhãn màu dùng chung |
| `components/analysis-control.tsx` | Bước phân tích AI kèm tiến độ và lỗi |
| `components/face-overlay.tsx` | Khung mặt vẽ đè lên ảnh xem lớn |
| `components/photo-grid.tsx` | Lưới ảnh ảo hoá, mỗi ô là một `EditedPhoto` kèm dấu đã chỉnh; dùng `useVirtualGrid` và cách chọn ảnh của `core/lib/selection` như màn Cảnh |
| `components/sidecar-restore-banner.tsx` | Dải nhắc khôi phục recipe từ `.pa.json` sau khi nhập |
| `components/photo-loupe.tsx` | Màn xem lớn: EXIF, phần chỉnh sửa chưa hiện được, nút Ảnh gốc, gắn cờ/sao/nhãn, mở nhóm và Chỉnh màu |
| `components/loupe-stage.tsx` | Vùng ảnh của màn xem lớn: lật ảnh không chớp trống, dựng sẵn hai ảnh kề |

Nút **Danh sách khách gửi** mở hộp thoại có hai cách tìm. *Theo mã*: dán tin nhắn chứa mã ảnh (`0123, DSC_0789, 120-125`), Rust so theo tên file; mã trùng nhiều ảnh hoặc chỉ gần giống tên thì người dùng tự chọn. *Theo ảnh khách gửi*: thả ảnh đã nén, đổi màu, cắt hay chụp màn hình, app tìm ảnh gốc theo nội dung trong các ảnh đã Phân tích AI và chia ba nhóm chắc chắn, cần xem lại, không thấy. Chỉ ảnh chắc chắn được chọn sẵn, và không ảnh nào được lưu trước khi người dùng bấm Lưu. Kết quả lưu thành **bộ sưu tập** (tách khỏi cờ Giữ của AI), lọc được ở hàng lọc, thêm bớt ảnh được ở thanh thao tác. Bấm Xuất khi đang xem một bộ sưu tập thì hộp thoại Xuất chọn sẵn bộ đó.

Dự án có từ hai máy ảnh thì hàng lọc có nút **Giờ máy ảnh**. Cách nhanh nhất là chọn hai ảnh chụp cùng một lúc bằng hai máy rồi bấm **Khớp giờ** ở thanh thao tác: người dùng chỉ ra máy nào đúng giờ, app tính độ lệch của máy kia. Độ lệch nằm trong catalog và được cộng vào giờ chụp của ảnh xuất JPEG/TIFF; file gốc không đổi.

## Phụ thuộc

- `@/core/ipc`, `@/core/ui` và public API của `@/modules/culling`, `@/modules/skin-batch`, `@/modules/batch-edit`, `@/modules/edited-photo` (một chiều: các module đó không import `library`).
- Nối với Rust core qua lệnh `project_*`, `library_*`, `analysis_*`, `pick_folder`, sự kiện `jobs:event` và giao thức `pa://`.
