# modules/engine

Module Nền màu: cho dự án cũ chuyển sang engine màu mới ([05 §3](../../../../../docs/design/05-pipeline-spec.md#3-editrecipe--schema)). Trên giao diện, engine màu gọi là **nền màu**.

Recipe luôn vẽ bằng engine đã tạo ra nó, nên mở dự án cũ thì ảnh không đổi. Dải nhắc ở Chỉnh màu và Cảnh cho biết còn bao nhiêu ảnh dùng nền cũ và mời chuyển cả dự án một lần. Người dùng bấm "Để sau" thì dải nhắc ẩn trong phiên; nhãn "Nền màu cũ" ở Chỉnh màu mở lại nó. Trong lúc chuyển, một tấm phủ chặn chuột và phím để không có chỉnh sửa nào bị ghi đè.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `EngineBanner`, `engineKeys`, `useEngineStore` |
| `types/index.ts` | Kiểu khớp JSON từ Rust (`engine.rs`) |
| `api/engine.api.ts` | Lệnh `engine_status`, `engine_upgrade` |
| `api/engine.keys.ts` | Khoá React Query |
| `hooks/use-engine.ts` | Đọc tình trạng; chuyển dự án rồi làm mới mọi dữ liệu phụ thuộc recipe |
| `store/engine.store.ts` | Zustand: dự án nào đã trả lời lời mời trong phiên này |
| `components/engine-banner.tsx` | Dải nhắc, tấm phủ lúc đang chuyển, thông báo khi xong |

## Phụ thuộc

`@/core/ui`, `@/core/ipc`. Không import module khác; `develop` và `normalize` import module này.

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở một dự án có recipe `engine_version` 1.x.
