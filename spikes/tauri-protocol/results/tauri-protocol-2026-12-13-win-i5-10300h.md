# Spike D2 — tauri-protocol · 2026-12-13-win-i5-10300h

Tiêu chí (03-planning): ảnh 2560 px RGBA f16 tới canvas < 150 ms khi cache nóng.

## Môi trường

- **Ngày:** 2026-12-13
- **WebView:** Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 Edg/158.0.0.0
- **GPU (WebGL):** ANGLE (Intel, Intel(R) UHD Graphics (0x00009BC4) Direct3D11 vs_5_0 ps_5_0, D3D11) (Google Inc. (Intel))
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
| pa-mem | w2560_f16 | 35.0 | ✓ | 426.4 | 475.6 | 74 | 20.2 | **502.5** | 597.9 | 656.9 | ❌ |
| pa-disk | w2560_f16 | 35.0 | ✓ | 402.9 | 443.7 | 79 | 15.8 | **459.5** | 532.9 | 629.1 | ❌ |
| invoke-raw | w2560_f16 | 35.0 | ✓ | 431.8 | 431.8 | 81 | 15.6 | **448.5** | 485.6 | 490.0 | ❌ |
| http-local | w2560_f16 | 35.0 | ✓ | 5.0 | 73.8 | 474 | 15.7 | **91.2** | 126.1 | 145.5 | ✅ |
| sb-cached | w2560_f16 | 35.0 | ✓ | 2.1 | 2.1 | 16647 | 23.4 | **25.4** | 30.2 | 30.3 | ✅ |
| sb-copy | w2560_f16 | 35.0 | ✓ | 17.2 | 17.2 | 2033 | 25.7 | **44.1** | 49.3 | 49.9 | ✅ |
| pa-mem | w2560_u8 | 17.5 | ✓ | 184.2 | 203.6 | 86 | 10.4 | **215.5** | 227.8 | 233.2 |  |
| pa-disk | w2560_u8 | 17.5 | ✓ | 193.0 | 212.4 | 82 | 10.4 | **222.8** | 241.4 | 245.2 |  |
| invoke-raw | w2560_u8 | 17.5 | ✓ | 215.2 | 215.2 | 81 | 10.5 | **225.4** | 239.8 | 242.4 |  |
| http-local | w2560_u8 | 17.5 | ✓ | 5.1 | 38.2 | 458 | 10.4 | **48.7** | 63.3 | 68.1 |  |
| sb-cached | w2560_u8 | 17.5 | ✓ | 2.1 | 2.1 | 8324 | 13.7 | **16.0** | 17.2 | 18.1 |  |
| sb-copy | w2560_u8 | 17.5 | ✓ | 9.2 | 9.2 | 1900 | 14.7 | **24.0** | 31.3 | 31.4 |  |
| pa-mem | w1280_f16 | 8.7 | ✓ | 94.9 | 105.0 | 83 | 5.2 | **109.9** | 149.3 | 152.1 |  |
| pa-disk | w1280_f16 | 8.7 | ✓ | 96.8 | 106.5 | 82 | 5.0 | **111.3** | 147.7 | 164.9 |  |
| invoke-raw | w1280_f16 | 8.7 | ✓ | 117.3 | 117.3 | 74 | 5.0 | **122.2** | 144.1 | 147.8 |  |
| http-local | w1280_f16 | 8.7 | ✓ | 5.8 | 23.5 | 372 | 5.2 | **29.9** | 40.4 | 46.3 |  |
| sb-cached | w1280_f16 | 8.7 | ✓ | 2.3 | 2.3 | 3798 | 8.0 | **10.6** | 11.8 | 11.8 |  |
| sb-copy | w1280_f16 | 8.7 | ✓ | 6.8 | 6.9 | 1266 | 7.3 | **14.1** | 15.8 | 16.9 |  |
| pa-mem | tile512_f16 | 2.1 | ✓ | 26.0 | 28.9 | 73 | 2.6 | **32.1** | 34.2 | 34.3 |  |
| pa-disk | tile512_f16 | 2.1 | ✓ | 29.9 | 33.6 | 62 | 2.7 | **36.2** | 42.3 | 43.7 |  |
| invoke-raw | tile512_f16 | 2.1 | ✓ | 31.0 | 31.0 | 68 | 2.7 | **34.0** | 42.2 | 42.8 |  |
| http-local | tile512_f16 | 2.1 | ✓ | 4.5 | 8.3 | 253 | 2.6 | **11.1** | 25.1 | 31.4 |  |
| sb-cached | tile512_f16 | 2.1 | ✓ | 2.0 | 2.0 | 1049 | 2.9 | **5.1** | 6.3 | 6.4 |  |
| sb-copy | tile512_f16 | 2.1 | ✓ | 3.0 | 3.0 | 699 | 3.0 | **6.1** | 7.2 | 8.0 |  |

- TTFB: từ lúc gửi yêu cầu tới khi có header (với `invoke` = toàn bộ thời gian nhận).
- Upload+vẽ: `texSubImage2D` + vẽ 1 tam giác + `readPixels` 1 px để buộc GPU chạy xong.
- MB/s: kích thước ảnh / thời gian nhận xong (trung vị).
