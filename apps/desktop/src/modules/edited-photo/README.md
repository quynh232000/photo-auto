# modules/edited-photo

Một ảnh theo đúng chỉnh sửa của nó, cho mọi chỗ ngoài vùng ảnh của Chỉnh màu: lưới và ảnh xem lớn của Thư viện, màn Soát lỗi, filmstrip. Module không có màn riêng. Phần đọc recipe và LUT mà nhiều màn cùng dùng cũng nằm ở đây.

## Cách dùng

Mỗi màn bọc **một** `EditedPhotoProvider` (mỗi cỡ hình có một bộ vẽ, tức một ngữ cảnh WebGL), rồi đặt `EditedPhoto` vào khung có cỡ xác định, mỗi ảnh một `key`:

```tsx
<EditedPhotoProvider>
  <span className="block h-40 w-60">
    <EditedPhoto key={photo.id} photo={photo} alt="DSC_0123.ARW" />
  </span>
</EditedPhotoProvider>
```

| Thuộc tính | Nghĩa |
| --- | --- |
| `size` | `thumbs` (mặc định): vẽ từ ảnh thu nhỏ 320 px. `previews`: từ ảnh xem trước 2048 px, cho ảnh xem lớn |
| `original` | hiện JPEG của máy để so; bật tắt nhiều lần không phải tải lại |
| `live` | recipe đang chỉnh dở ở màn đang mở, thắng bản đã lưu |
| `onShown` | báo hình vừa lên màn hình, kèm cỡ sau khi cắt |

Nơi nào ghi recipe của nhiều ảnh thì gọi `recipesChanged` (`core/lib/recipe-sync`). Các ô đang hiện tự đọc lại và vẽ lại.

## Cách vẽ

- **Recipe không làm đổi gì:** hiện thẳng JPEG của máy bằng `<img>`, không tốn GPU.
- **Có đổi**, kể cả mới chỉ được cân theo cảnh: `lookOf` lấy phần recipe vẽ được từ JPEG, `TileRenderer` (`core/gl`) vẽ rồi chép lên `<canvas>` của ô.
- **Không chớp hình sai:** chưa biết recipe thì để trống, và hình cũ ở lại tới khi hình mới vẽ xong.
- Các ô hỏi recipe cùng lúc thì gộp thành một lệnh `develop_get_recipes`.

## Giới hạn

- Nguồn là JPEG 8-bit của máy, không còn chi tiết ở vùng cháy như RAW, nên màu chỉ **gần đúng**. Cần đúng như bản xuất thì mở Chỉnh màu, hoặc dùng `PhotoTile` của [`normalize`](../normalize/README.md), vẽ từ ảnh đo.
- Làm mịn da, vật đã xoá, bóp eo, vùng Người và Nền không hiện ở đây; `undrawnParts` trả tên các phần đó để màn nói với người xem. Từng phần hiện ở cỡ nào: [05 §3.2](../../../../../docs/design/05-pipeline-spec.md#32-ảnh-đã-chỉnh-ở-ngoài-màn-chỉnh-màu).

## Số đo

Máy dev (i5-10300H, Intel UHD), bản dev chạy trong Chrome với dữ liệu giả; chưa đo trong app thật.

| Việc | Kết quả |
| --- | --- |
| Hiện đủ lưới 24 ảnh đã chỉnh | lần đầu 0,8–1,0 s vì phải dựng shader (lưới chưa chỉnh ảnh nào: 0,22 s), các lần sau khoảng 0,15 s |
| Cuộn lưới | 20 px mỗi khung hình: không ô nào trống; 80 px: khoảng 20% số ô trống trong chốc lát |
| Giữ phím xem ảnh gốc ở lưới | lần đầu 125 ms, thả ra 66 ms |
| Ảnh xem lớn | mở 96–169 ms, lật sang ảnh kề 40–55 ms, như ảnh chưa chỉnh |
| Màn Soát lỗi có 300 hình | đủ hình sau 0,5 s |

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API |
| `types/index.ts` | `StoredRecipe`, `LoadedCubeLut` (khớp JSON từ Rust), `CreativeLut`, `PhotoToDraw`, `PhotoSize`, `ShownPicture`, `LiveRecipes` |
| `api/recipe.api.ts` | Lệnh `develop_get_recipes` (gộp các ô hỏi cùng lúc), `develop_load_lut` |
| `api/recipe.keys.ts` | Khoá React Query của recipe và LUT |
| `hooks/use-photo-recipe.ts` | Recipe đã lưu của một ảnh |
| `hooks/use-lut-loader.ts` | Đọc LUT mà recipe tham chiếu, mỗi LUT một lần |
| `lib/look.ts` | Phần recipe vẽ được từ JPEG (`lookOf`), phần không vẽ được (`undrawnParts`), ảnh nào vẽ được từ JPEG (`drawsFromJpeg`) |
| `components/edited-photo-provider.tsx` | Bộ vẽ dùng chung của một màn, và số ảnh giữ trên GPU |
| `components/edited-photo.tsx` | `EditedPhoto`: một ảnh vừa khít khung chứa |

## Phụ thuộc

`@/core/gl`, `@/core/ipc`, `@/core/lib/deep-equal`, `@photo-auto/gl-pipeline`; không import module nào. Được dùng bởi `library`, `develop`, `delivery`, `normalize` (chỉ khoá React Query).

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở Thư viện của một dự án đã chỉnh vài ảnh.
