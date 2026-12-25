# modules/develop/lib

Phần không dùng React hay store của module Develop.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `crop-geometry.ts` | Hình học vùng cắt: `CropRect` (chuẩn hoá 0..1, cùng quy ước với `@photo-auto/gl-pipeline` `crop.ts` và `pa-render/src/crop.rs`) ↔ khung theo pixel trong hệ toạ độ ảnh đã xoay; ràng buộc khung nằm trong ảnh, resize theo tay nắm (khoá tỉ lệ, đối xứng), di chuyển, căn thẳng, xoay 90°, khung xem toàn ảnh xoay (`viewCrop`), danh sách tỉ lệ (`ASPECTS`) |
| `temperature.ts` | Thang của thanh Nhiệt độ (log₂ Kelvin, 2000–25000 K): đổi giữa Kelvin và vị trí thanh trượt, làm tròn, kẹp biên |
| `photo-source.ts` | Đọc hai nguồn hình của một ảnh: JPEG xem trước và ảnh làm việc từ `FrameServer`; `loadSkin` tải bản đồ da |
| `photo-images.ts` | `PhotoImages`: giữ hình trên GPU, tải theo thứ tự ưu tiên, giới hạn bộ nhớ; giữ bản đồ da kèm trạng thái (`SkinStatus`) của từng ảnh |
| `motion.ts` | Người dùng có bật giảm chuyển động hay không |
| `shortcuts.ts` | Mô tả phím tắt của Chỉnh màu và công cụ Cắt cho bảng phím tắt |

## Phụ thuộc

- `@photo-auto/gl-pipeline` (`CropRect`, `FULL_CROP`, `GlColorPipeline`, `engineOf`).

## Chạy

Không chạy riêng; kiểm kiểu bằng `pnpm check:types`.
