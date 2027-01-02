# modules/develop/lib

Phần không dùng React của module Develop. Chỉ `auto-edit.ts` dùng store.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `parts.ts` | Mang chỉnh sửa sang ảnh khác theo từng phần (`takeParts`, `setParts`), những phần đã chỉnh (`editedParts`), hai ảnh có chung được khung cắt không (`sharesCrop`); khớp `pa-color/src/parts.rs` |
| `live-edit.ts` | Các ảnh đi cùng ảnh đang mở: chung dòng Hoàn tác, và đổi theo khi bật Chỉnh cùng lúc |
| `strip-thumb.ts` | Recipe để vẽ một ô của filmstrip: bỏ những gì không thấy được ở cỡ đó (`thumbRecipe`) |
| `basename.ts` | Tên file trong một đường dẫn |
| `presets.ts` | Áp preset lên recipe, đổi độ đậm của preset, nhận ra preset đang dùng, phần recipe mà ô xem trước phụ thuộc |
| `xmp-report.ts` | Lời báo kết quả nhập preset Lightroom (`xmpReport`) và tên các phần app chưa làm được (`gapNames`) |
| `auto-edit.ts` | Nút Tự động (`applyAutoTone`) và Lấy màu trắng (`pickWhite`): đọc ảnh đang mở qua `readScene` của store, tính bằng `@photo-auto/gl-pipeline`, ghi vào recipe thành một bước hoàn tác |
| `crop-geometry.ts` | Hình học vùng cắt: `CropRect` (chuẩn hoá 0..1, cùng quy ước với `@photo-auto/gl-pipeline` `crop.ts` và `pa-render/src/crop.rs`) ↔ khung theo pixel trong hệ toạ độ ảnh đã xoay; ràng buộc khung nằm trong ảnh, resize theo tay nắm (khoá tỉ lệ, đối xứng), di chuyển, căn thẳng, xoay 90°, khung xem toàn ảnh xoay (`viewCrop`), danh sách tỉ lệ (`ASPECTS`) |
| `retouch-geometry.ts` | Hình học cọ xoá vật thể: cỡ cọ, làm gọn nét (Ramer–Douglas–Peucker), nhận ra nét khoanh kín, đường SVG, đổi giữa ảnh và khung đang hiện |
| `waist-geometry.ts` | Hình học đường eo của công cụ Bóp eo: đổi giữa recipe và ảnh, dời đường, vẽ vùng ảnh hưởng |
| `local-geometry.ts` | Vùng chỉnh của công cụ Chỉnh từng vùng: vùng mới (`newArea`), tay nắm (`handlesOf`, `dragShape`), tên gọi |
| `skin-people.ts` | Mức da riêng từng người: đọc, đặt, bỏ; thứ tự khuôn mặt từ trái sang và khung cắt ảnh đại diện |
| `temperature.ts` | Thang của thanh Nhiệt độ (log₂ Kelvin, 2000–25000 K): đổi giữa Kelvin và vị trí thanh trượt, làm tròn, kẹp biên; đổi theo mired để nhiều ảnh ấm lên như nhau |
| `photo-source.ts` | Đọc hai nguồn hình của một ảnh: JPEG xem trước và ảnh làm việc từ `FrameServer`; ảnh nào vẽ được từ JPEG (`drawsFromJpeg`), tỉ lệ khung hình (`aspectOf`); `loadSkin` tải bản đồ da, `loadPerson` tải mask người, `loadRetouch` tải các vùng đã xoá vật thể |
| `photo-images.ts` | `PhotoImages`: giữ hình trên GPU, tải theo thứ tự ưu tiên, giới hạn bộ nhớ; giữ bản đồ da kèm trạng thái (`SkinStatus`) và mask người (`PersonStatus`) của từng ảnh, và dán các vùng đã xoá vật thể (`RetouchStatus`): kết quả về trễ thì bỏ |
| `motion.ts` | Người dùng có bật giảm chuyển động hay không |
| `shortcuts.ts` | Lệnh và phím mặc định của Chỉnh màu và các công cụ Cắt, Xoá vật thể, Bóp eo, Chỉnh từng vùng; phím đóng công cụ luôn là phím mở nó |

## Phụ thuộc

- `@/modules/batch-edit`: kiểu `EditPart`, danh sách `PARTS`.
- `@photo-auto/gl-pipeline` (`CropRect`, `FULL_CROP`, `GlColorPipeline`, `engineOf`, `autoTone`, `averageAt`, `neutralOffsets`, `gradeOf`, `withGrade`).

## Chạy

Không chạy riêng; kiểm kiểu bằng `pnpm check:types`.
