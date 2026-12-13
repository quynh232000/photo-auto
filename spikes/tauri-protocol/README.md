# Spike D2 — tauri-protocol

Kiểm chứng: đưa ảnh làm việc RGBA f16 (2560×1707, 35 MB) từ Rust core lên texture WebGL2 trong webview, **< 150 ms khi cache nóng** ([03-planning § Phase 0](../../docs/design/03-planning.md)).

Kết luận: **`pa://` không đạt trên WebView2, nên phải đổi cách truyền ảnh lớn** → sửa [ADR-09](../../docs/design/01-architecture.md#adr-09--truyền-ảnh-ui--core-pa-cho-ảnh-nhỏ-kênh-khung-ảnh-riêng-cho-ảnh-lớn).

## Cách chạy

```powershell
pnpm install
$env:CARGO_TARGET_DIR = 'D:\dev\target\tauri-protocol'
pnpm tauri build --no-bundle
# tự chạy benchmark, ghi results/tauri-protocol-<label>.{md,json} rồi thoát
& D:\dev\target\tauri-protocol\release\tauri-protocol.exe --auto --iterations 20 --label <ngày>-<máy> --out results
# tuỳ chọn: --gpu high-performance (powerPreference của WebGL)
# ép GPU rời trên laptop Optimus:
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--force_high_performance_gpu'
```

Không có `--auto` thì app mở ra với nút "Chạy benchmark". Ảnh thử là ảnh tổng hợp, sinh lúc khởi động (dải HDR 0..4, dải màu, ô bàn cờ), không dùng ảnh khách. Bản sao trên đĩa nằm trong `%TEMP%\pa-spike-d2` (đổi bằng `PA_D2_CACHE`).

## Đo gì

Mỗi lượt đo: gửi yêu cầu → nhận đủ `ArrayBuffer` → `texSubImage2D` vào texture `RGBA16F` dựng sẵn → vẽ một tam giác (tone map) → `readPixels` 1 px để buộc GPU chạy xong. Mỗi ô có 3 lượt khởi động và 20 lượt đo. Checksum FNV-1a được so ở lượt đầu, để bảo đảm dữ liệu tới nguyên vẹn.

| Cách | Mô tả |
|---|---|
| `pa-mem` | `pa://` async handler, ảnh trong RAM, trả `Cow::Borrowed` (Rust không copy) |
| `pa-disk` | `pa://`, mỗi lần đọc lại file cache (page cache của OS đang nóng) |
| `invoke-raw` | `invoke` trả `tauri::ipc::Response` (IPC nhị phân) |
| `http-local` | HTTP server loopback (tiny_http) `127.0.0.1:<port>/<token>/<key>` |
| `sb-cached` | WebView2 SharedBuffer tạo sẵn một lần cho mỗi ảnh, mỗi lần chỉ post |
| `sb-copy` | WebView2 SharedBuffer tạo mới và memcpy mỗi lần |

## Kết quả — Windows, i5-10300H, WebView2 158, Intel UHD (mặc định)

[Bảng đầy đủ](results/tauri-protocol-2026-12-13-win-i5-10300h.md). Thời gian tính bằng ms, tới lúc ảnh lên canvas.

| Cách | 2560 f16 (35 MB) trung vị / P95 | MB/s | 1280 f16 (8,7 MB) | tile 512² f16 (2 MB) |
|---|---|---:|---:|---:|
| `pa-mem` | 503 / 598 ❌ | 74 | 110 | 32 |
| `pa-disk` | 460 / 533 ❌ | 79 | 111 | 36 |
| `invoke-raw` | 449 / 486 ❌ | 81 | 122 | 34 |
| `http-local` | 91 / 126 ✅ | 474 | 30 | 11 |
| **`sb-cached`** | **25 / 30** ✅ | ~16 600 | 11 | 5 |
| `sb-copy` | 44 / 49 ✅ | 2 033 | 14 | 6 |

Upload + vẽ của khung 2560 f16 mất 16 ms trên Intel UHD (23 ms với SharedBuffer).

**Ép GPU rời** (`--force_high_performance_gpu`, GTX 1650 Ti, [bảng](results/tauri-protocol-2026-12-13-win-i5-10300h-gpu-forced.md)): `sb-cached` 38 / 46 ms ✅, `http-local` 160 / 214 ms ❌, `pa-mem` 553 ms ❌. Upload + vẽ tăng từ 16 lên 47 ms vì trên Optimus khung hình phải copy về iGPU để hiển thị. Chỉ xin `powerPreference: "high-performance"` thì WebView2 vẫn chọn Intel ([bảng](results/tauri-protocol-2026-12-13-win-i5-10300h-gpu-high.md)).

## Kết luận

1. **Mọi đường qua custom scheme của WebView2 kẹt ở ~80 MB/s.** Nguồn dữ liệu (RAM hay đĩa) không ảnh hưởng, và `invoke` cũng bị như vậy (IPC của Tauri v2 cũng là custom scheme). Nút thắt nằm ở WebView2 (`WebResourceRequested`), code Rust không gỡ được.
2. **WebView2 SharedBuffer gần như miễn phí:** 2 ms để JS có `ArrayBuffer`. Phần còn lại là upload lên GPU. Nếu decoder/render ghi thẳng vào buffer dùng chung (slot cache) thì cả đường đi chỉ ~25 ms.
3. **HTTP loopback đạt ngân sách nhưng sát:** P95 126 ms; khi ép GPU rời thì rớt. Dùng làm dự phòng (WebView2 cũ, nền tảng khác).
4. **`pa://` vẫn tốt cho ảnh nhỏ:** thumbnail ~50–100 KB chỉ mất khoảng 1 ms, lại dùng thẳng được trong `<img>`.
5. **Chọn GPU là việc của app:** WebView2 mặc định dùng iGPU. GPU rời làm upload chậm hơn, có thể bù lại khi shader nặng. Mặc định sẽ chốt sau D3, và để thành một cài đặt.

## Việc còn mở

- [ ] D5: đo lại trên macOS (WKWebView). SharedBuffer không có trên WKWebView: đo `pa://` (WKURLSchemeHandler) và `http-local`.
- [ ] D3: chi phí shader của pipeline thật trên Intel UHD so với GTX 1650 Ti, để chốt GPU mặc định.
- [ ] Phase 1: trait `FrameTransport` (Rust) + `loadFrame` (TS). Pool SharedBuffer gắn với cache slot: giới hạn bộ nhớ, thu hồi khi đổi ảnh, kiểm tra `ICoreWebView2_17` lúc khởi động rồi rơi về HTTP loopback.
- [ ] Đo lại sau khi cập nhật driver NVIDIA (A8; driver hiện tại 512.78).
