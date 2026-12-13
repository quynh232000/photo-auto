# Spike D2 — tauri-protocol · 2026-12-13-win-i5-10300h-gpu-forced

Tiêu chí (03-planning): ảnh 2560 px RGBA f16 tới canvas < 150 ms khi cache nóng.

## Môi trường

- **Ngày:** 2026-12-13
- **WebView:** Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0
- **GPU (WebGL):** ANGLE (NVIDIA, NVIDIA GeForce GTX 1650 Ti (0x00001F95) Direct3D11 vs_5_0 ps_5_0, D3D11) (Google Inc. (NVIDIA)) · powerPreference=high-performance
- **MAX_TEXTURE_SIZE:** 16384
- **Cores (hardwareConcurrency):** 8
- **Lặp:** 20 lần đo / ô (sau 3 lần khởi động)

## Cách truyền

- `pa-mem`: `pa://` handler async, ảnh nằm sẵn trong RAM (cache nóng)
- `pa-disk`: `pa://` handler async, mỗi lần đọc lại file cache trên đĩa (page cache của OS nóng)
- `invoke-raw`: `invoke` trả `tauri::ipc::Response` (IPC nhị phân)
- `http-local`: HTTP server loopback `127.0.0.1:<port>/<token>/<key>` (tiny_http, ảnh trong RAM)
- `sb-cached`: WebView2 SharedBuffer tạo sẵn 1 lần/ảnh (như slot cache mà decoder ghi thẳng vào), mỗi lần chỉ post
- `sb-copy`: WebView2 SharedBuffer tạo mới + memcpy mỗi lần (trường hợp xấu nhất)

## Kết quả (ms, trung vị trừ khi ghi khác)

| Cách | Ảnh | MB | Checksum | TTFB | Nhận xong | MB/s | Upload+vẽ | **Tổng** | Tổng P95 | Tổng max | < 150 ms |
|---|---|---:|:-:|---:|---:|---:|---:|---:|---:|---:|:-:|
| pa-mem | w2560_f16 | 35.0 | ✓ | 449.5 | 501.2 | 70 | 46.7 | **552.8** | 783.9 | 945.9 | ❌ |
| pa-disk | w2560_f16 | 35.0 | ✓ | 452.7 | 496.1 | 70 | 44.4 | **523.4** | 576.2 | 584.0 | ❌ |
| invoke-raw | w2560_f16 | 35.0 | ✓ | 555.0 | 555.0 | 63 | 46.9 | **594.5** | 1131.5 | 1197.5 | ❌ |
| http-local | w2560_f16 | 35.0 | ✓ | 6.4 | 128.8 | 271 | 26.9 | **160.1** | 214.2 | 356.3 | ❌ |
| sb-cached | w2560_f16 | 35.0 | ✓ | 2.8 | 2.8 | 12485 | 34.4 | **37.6** | 45.6 | 50.6 | ✅ |
| sb-copy | w2560_f16 | 35.0 | ✓ | 25.7 | 25.7 | 1360 | 27.0 | **51.7** | 56.5 | 59.0 | ✅ |
| pa-mem | w2560_u8 | 17.5 | ✓ | 256.3 | 279.1 | 63 | 19.0 | **298.0** | 383.2 | 405.8 |  |
| pa-disk | w2560_u8 | 17.5 | ✓ | 299.4 | 329.4 | 53 | 23.2 | **351.1** | 493.3 | 599.2 |  |
| invoke-raw | w2560_u8 | 17.5 | ✓ | 238.8 | 238.8 | 73 | 18.7 | **256.9** | 337.4 | 367.3 |  |
| http-local | w2560_u8 | 17.5 | ✓ | 5.1 | 45.3 | 386 | 18.5 | **64.0** | 83.0 | 87.2 |  |
| sb-cached | w2560_u8 | 17.5 | ✓ | 2.2 | 2.2 | 7945 | 24.2 | **26.2** | 30.3 | 31.3 |  |
| sb-copy | w2560_u8 | 17.5 | ✓ | 10.6 | 10.6 | 1649 | 12.9 | **23.3** | 26.3 | 30.1 |  |
| pa-mem | w1280_f16 | 8.7 | ✓ | 109.6 | 120.0 | 73 | 6.2 | **127.3** | 152.1 | 158.8 |  |
| pa-disk | w1280_f16 | 8.7 | ✓ | 101.1 | 111.5 | 78 | 9.7 | **121.9** | 144.6 | 146.4 |  |
| invoke-raw | w1280_f16 | 8.7 | ✓ | 125.5 | 125.5 | 70 | 10.1 | **135.7** | 158.1 | 158.8 |  |
| http-local | w1280_f16 | 8.7 | ✓ | 5.7 | 25.6 | 341 | 10.3 | **36.0** | 50.8 | 51.0 |  |
| sb-cached | w1280_f16 | 8.7 | ✓ | 2.6 | 2.6 | 3360 | 8.9 | **11.4** | 13.6 | 14.8 |  |
| sb-copy | w1280_f16 | 8.7 | ✓ | 6.0 | 6.0 | 1456 | 9.2 | **15.2** | 17.0 | 19.6 |  |
| pa-mem | tile512_f16 | 2.1 | ✓ | 27.4 | 30.9 | 68 | 2.6 | **33.2** | 42.4 | 42.8 |  |
| pa-disk | tile512_f16 | 2.1 | ✓ | 26.3 | 29.3 | 72 | 2.5 | **31.8** | 38.6 | 39.5 |  |
| invoke-raw | tile512_f16 | 2.1 | ✓ | 33.0 | 33.0 | 64 | 3.7 | **36.5** | 54.1 | 57.2 |  |
| http-local | tile512_f16 | 2.1 | ✓ | 5.3 | 10.1 | 208 | 2.7 | **13.1** | 24.2 | 31.1 |  |
| sb-cached | tile512_f16 | 2.1 | ✓ | 2.6 | 2.6 | 807 | 3.6 | **6.6** | 10.2 | 13.3 |  |
| sb-copy | tile512_f16 | 2.1 | ✓ | 4.7 | 4.7 | 446 | 3.5 | **8.3** | 15.3 | 19.0 |  |

- TTFB: từ lúc gửi yêu cầu tới khi có header (với `invoke` = toàn bộ thời gian nhận).
- Upload+vẽ: `texSubImage2D` + vẽ 1 tam giác + `readPixels` 1 px để buộc GPU chạy xong.
- MB/s: kích thước ảnh / thời gian nhận xong (trung vị).
