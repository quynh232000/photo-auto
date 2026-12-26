# Bộ cài Windows cho người dùng thử

Một lệnh tạo ra một file `…-setup.exe`. Người dùng chỉ cần file đó: bộ cài đã có DLL đọc RAW, thư viện Visual C++, DirectML, tiến trình AI và đủ model. Bộ cài **chưa ký số** (Phase 5).

## Build

Máy build cần chuẩn bị một lần theo [dev-setup.md](./dev-setup.md) (Node, Rust, Visual Studio Build Tools, `VCPKG_ROOT`, `LIBCLANG_PATH`) và có đủ model `.onnx` ở `PA_AI_MODELS` (mặc định `D:\dev\models`; cách tạo: [tools/model-export](../../tools/model-export/README.md)).

```powershell
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
mise exec -- pnpm install
mise exec -- pnpm --filter @photo-auto/desktop tauri:installer
```

Kết quả ở `<CARGO_TARGET_DIR>\release\bundle\nsis\`, lệnh in ra đường dẫn, dung lượng và SHA-256. Lần đầu Tauri tự tải công cụ NSIS nên cần mạng.

Script [build-installer.mjs](../../apps/desktop/scripts/build-installer.mjs) dừng với lỗi khi thiếu file, model sai SHA-256, hoặc một exe/DLL cần DLL không có trong bộ cài.

Trước mỗi bản gửi đi, tăng `version` trong `apps/desktop/src-tauri/tauri.conf.json` để biết người dùng đang chạy bản nào.

## Trên máy người dùng

- **Yêu cầu:** Windows 10 hoặc 11, 64-bit. Không cần quyền admin (cài cho người dùng hiện tại, vào `%LOCALAPPDATA%`).
- **WebView2:** đa số máy đã có. Máy thiếu thì bộ cài tự tải, lúc đó cần mạng.
- **SmartScreen:** vì chưa ký số, Windows hiện cảnh báo. Chọn **More info → Run anyway** (**Thông tin thêm → Vẫn chạy**).
- **Cập nhật:** chạy bộ cài mới đè lên bản cũ.

## Khi người dùng báo lỗi

Xin thư mục log: dán `%LOCALAPPDATA%\app.photoauto.desktop\logs` vào thanh địa chỉ của Explorer rồi gửi các file `app.<ngày>.log`. Log giữ 7 file gần nhất, không chứa ảnh nhưng có thể có đường dẫn thư mục ảnh.

Lỗi do driver hoặc thư viện native làm app tắt đột ngột không vào log. Khi đó xem thêm Event Viewer → Windows Logs → Application.

## Kiểm trước khi gửi

Thử trên một máy chưa cài công cụ lập trình:

1. Cài, mở app, tạo dự án trong thư mục có tên tiếng Việt.
2. Nhập ảnh RAW, xem và chỉnh màu.
3. Phân tích AI, làm mịn da, xoá vật thể (dùng hết các model).
4. Xuất ảnh, rồi gỡ cài đặt.
