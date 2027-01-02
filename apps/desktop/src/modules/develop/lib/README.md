# modules/develop/lib

Phần không dùng React của module Develop. Chỉ `auto-edit.ts` dùng store.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `presets.ts` | Áp preset lên recipe, đổi độ đậm của preset, nhận ra preset đang dùng, phần recipe mà ô xem trước phụ thuộc |
| `xmp-report.ts` | Lời báo kết quả nhập preset Lightroom (`xmpReport`) và tên các phần app chưa làm được (`gapNames`) |
| `auto-edit.ts` | Nút Tự động (`applyAutoTone`) và Lấy màu trắng (`pickWhite`): đọc ảnh đang mở qua `readScene` của store, tính bằng `@photo-auto/gl-pipeline`, ghi vào recipe thành một bước hoàn tác |
| `crop-geometry.ts` | Hình học vùng cắt: `CropRect` (chuẩn hoá 0..1, cùng quy ước với `@photo-auto/gl-pipeline` `crop.ts` và `pa-render/src/crop.rs`) ↔ khung theo pixel trong hệ toạ độ ảnh đã xoay; ràng buộc khung nằm trong ảnh, resize theo tay nắm (khoá tỉ lệ, đối xứng), di chuyển, căn thẳng, xoay 90°, khung xem toàn ảnh xoay (`viewCrop`), danh sách tỉ lệ (`ASPECTS`) |
| `retouch-geometry.ts` | Hình học cọ xoá vật thể: cỡ cọ, làm gọn nét (Ramer–Douglas–Peucker), nhận ra nét khoanh kín, đường SVG, đổi giữa ảnh và khung đang hiện |
| `waist-geometry.ts` | Hình học đường eo của công cụ Bóp eo: đổi giữa recipe và ảnh, dời đường, vẽ vùng ảnh hưởng |
| `local-geometry.ts` | Vùng chỉnh của công cụ Chỉnh từng vùng: vùng mới (`newArea`), tay nắm (`handlesOf`, `dragShape`), tên gọi, dán sang ảnh khác (`pasteAreas`) |
| `skin-people.ts` | Mức da riêng từng người: đọc, đặt, bỏ, dán; thứ tự khuôn mặt từ trái sang và khung cắt ảnh đại diện |
| `temperature.ts` | Thang của thanh Nhiệt độ (log₂ Kelvin, 2000–25000 K): đổi giữa Kelvin và vị trí thanh trượt, làm tròn, kẹp biên |
| `photo-source.ts` | Đọc hai nguồn hình của một ảnh: JPEG xem trước và ảnh làm việc từ `FrameServer`; `loadSkin` tải bản đồ da, `loadPerson` tải mask người, `loadRetouch` tải các vùng đã xoá vật thể |
| `photo-images.ts` | `PhotoImages`: giữ hình trên GPU, tải theo thứ tự ưu tiên, giới hạn bộ nhớ; giữ bản đồ da kèm trạng thái (`SkinStatus`) và mask người (`PersonStatus`) của từng ảnh, và dán các vùng đã xoá vật thể (`RetouchStatus`): kết quả về trễ thì bỏ |
| `motion.ts` | Người dùng có bật giảm chuyển động hay không |
| `shortcuts.ts` | Lệnh và phím mặc định của Chỉnh màu và các công cụ Cắt, Xoá vật thể, Bóp eo, Chỉnh từng vùng; phím đóng công cụ luôn là phím mở nó |

## Phụ thuộc

- `@photo-auto/gl-pipeline` (`CropRect`, `FULL_CROP`, `GlColorPipeline`, `engineOf`, `autoTone`, `averageAt`, `neutralOffsets`, `gradeOf`, `withGrade`).

## Chạy

Không chạy riêng; kiểm kiểu bằng `pnpm check:types`.
