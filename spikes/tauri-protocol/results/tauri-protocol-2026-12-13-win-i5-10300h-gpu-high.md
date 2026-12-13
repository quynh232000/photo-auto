# Spike D2 — tauri-protocol · 2026-12-13-win-i5-10300h-gpu-high

Tiêu chí (03-planning): ảnh 2560 px RGBA f16 tới canvas < 150 ms khi cache nóng.

## Môi trường

- **Ngày:** 2026-12-13
- **WebView:** Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0
- **GPU (WebGL):** ANGLE (Intel, Intel(R) UHD Graphics (0x00009BC4) Direct3D11 vs_5_0 ps_5_0, D3D11) (Google Inc. (Intel)) · powerPreference=high-performance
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
| pa-mem | w2560_f16 | 35.0 | ✓ | 374.3 | 417.2 | 84 | 15.7 | **432.7** | 495.1 | 511.2 | ❌ |
| pa-disk | w2560_f16 | 35.0 | ✓ | 385.0 | 425.5 | 82 | 15.8 | **441.0** | 465.4 | 489.4 | ❌ |
| invoke-raw | w2560_f16 | 35.0 | ✓ | 433.2 | 433.2 | 81 | 16.2 | **449.9** | 505.5 | 555.6 | ❌ |
| http-local | w2560_f16 | 35.0 | ✓ | 4.7 | 78.2 | 447 | 15.9 | **94.5** | 113.2 | 116.8 | ✅ |
| sb-cached | w2560_f16 | 35.0 | ✓ | 2.0 | 2.0 | 17480 | 23.9 | **25.9** | 28.6 | 29.2 | ✅ |
| sb-copy | w2560_f16 | 35.0 | ✓ | 16.4 | 16.4 | 2132 | 24.2 | **40.9** | 44.6 | 45.8 | ✅ |
| pa-mem | w2560_u8 | 17.5 | ✓ | 184.1 | 205.4 | 85 | 10.2 | **215.8** | 231.1 | 235.4 |  |
| pa-disk | w2560_u8 | 17.5 | ✓ | 196.8 | 217.2 | 80 | 10.8 | **229.1** | 251.5 | 258.2 |  |
| invoke-raw | w2560_u8 | 17.5 | ✓ | 286.2 | 286.2 | 61 | 13.6 | **297.7** | 377.4 | 386.8 |  |
| http-local | w2560_u8 | 17.5 | ✓ | 6.9 | 47.6 | 367 | 12.8 | **59.3** | 73.0 | 83.8 |  |
| sb-cached | w2560_u8 | 17.5 | ✓ | 2.2 | 2.2 | 7945 | 17.9 | **19.8** | 24.2 | 26.5 |  |
| sb-copy | w2560_u8 | 17.5 | ✓ | 9.2 | 9.2 | 1900 | 15.5 | **24.7** | 28.8 | 30.9 |  |
| pa-mem | w1280_f16 | 8.7 | ✓ | 95.2 | 104.9 | 83 | 5.0 | **110.2** | 121.7 | 133.0 |  |
| pa-disk | w1280_f16 | 8.7 | ✓ | 100.4 | 111.2 | 79 | 5.3 | **116.0** | 123.9 | 129.3 |  |
| invoke-raw | w1280_f16 | 8.7 | ✓ | 111.9 | 111.9 | 78 | 5.0 | **116.7** | 124.9 | 134.3 |  |
| http-local | w1280_f16 | 8.7 | ✓ | 4.9 | 20.3 | 430 | 4.9 | **25.6** | 30.6 | 43.2 |  |
| sb-cached | w1280_f16 | 8.7 | ✓ | 2.3 | 2.3 | 3798 | 8.1 | **10.2** | 13.1 | 14.7 |  |
| sb-copy | w1280_f16 | 8.7 | ✓ | 6.0 | 6.0 | 1456 | 7.2 | **13.5** | 17.0 | 17.8 |  |
| pa-mem | tile512_f16 | 2.1 | ✓ | 23.8 | 26.2 | 80 | 2.6 | **28.9** | 33.7 | 33.7 |  |
| pa-disk | tile512_f16 | 2.1 | ✓ | 23.9 | 26.5 | 79 | 2.5 | **29.0** | 32.2 | 33.1 |  |
| invoke-raw | tile512_f16 | 2.1 | ✓ | 27.3 | 27.3 | 77 | 2.5 | **29.9** | 32.9 | 34.6 |  |
| http-local | tile512_f16 | 2.1 | ✓ | 4.4 | 7.9 | 265 | 2.5 | **10.4** | 11.9 | 19.9 |  |
| sb-cached | tile512_f16 | 2.1 | ✓ | 2.0 | 2.0 | 1049 | 2.8 | **4.8** | 5.9 | 7.8 |  |
| sb-copy | tile512_f16 | 2.1 | ✓ | 3.3 | 3.3 | 636 | 3.1 | **6.6** | 9.0 | 9.7 |  |

- TTFB: từ lúc gửi yêu cầu tới khi có header (với `invoke` = toàn bộ thời gian nhận).
- Upload+vẽ: `texSubImage2D` + vẽ 1 tam giác + `readPixels` 1 px để buộc GPU chạy xong.
- MB/s: kích thước ảnh / thời gian nhận xong (trung vị).
