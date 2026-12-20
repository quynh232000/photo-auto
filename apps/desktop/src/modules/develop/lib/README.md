# modules/develop/lib

Hàm thuần (không React, không store) dùng trong module Develop.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `crop-geometry.ts` | Hình học vùng cắt: `CropRect` (chuẩn hoá 0..1, cùng quy ước với `@photo-auto/gl-pipeline` `crop.ts` và `pa-render/src/crop.rs`) ↔ khung theo pixel trong hệ toạ độ ảnh đã xoay; ràng buộc khung nằm trong ảnh, resize theo tay nắm (khoá tỉ lệ, đối xứng), di chuyển, căn thẳng, xoay 90°, khung xem toàn ảnh xoay (`viewCrop`), danh sách tỉ lệ (`ASPECTS`) |

## Phụ thuộc

- `@photo-auto/gl-pipeline` (kiểu `CropRect`, `FULL_CROP`).

## Chạy

Không chạy riêng; kiểm kiểu bằng `pnpm check:types`.
