# crates/pa-raw

Đọc file RAW theo [ADR-12](../../docs/design/01-architecture.md): LibRaw (build OpenMP, liên kết động `raw_r`, LGPL) **chỉ** `unpack`; black level, ảnh làm việc và demosaic viết bằng Rust. Không dùng `dcraw_process`.

## API

| Thứ | Việc |
|---|---|
| `RawFile::open(path)` | mở + nhận dạng file; Windows dùng API UTF-16 (đường dẫn có dấu) |
| `RawFile::metadata()` | máy, serial thân máy, ống kính, ISO/tốc/khẩu/tiêu cự, thời điểm chụp, kích thước, `Orientation` |
| `RawFile::camera_color()` | WB as-shot, WB ban ngày, ma trận camera → sRGB (cho `pa-color`) |
| `RawFile::previews()` / `preview(min_edge)` | danh sách ảnh nhúng; lấy JPEG nhỏ nhất đủ cạnh dài (05 §1) |
| `RawFile::unpack()` | `CfaImage`: CFA đã trừ black, chia white, f32 (Bayer hoặc X-Trans) |
| `RawFile::missing_bytes()` | số byte thiếu ở cuối file bị cụt (chép dở); khi khác 0, `unpack()` trả `RawError::Truncated` thay vì ảnh có sọc màu |
| `bin_cfa(&cfa)` | camera RGB ½ cạnh (Bayer 2×2) hoặc ⅓ cạnh (X-Trans 3×3): nguồn của `WorkingImage` |

Một `RawFile` dùng bởi một luồng tại một thời điểm (`Send`, không `Sync`); muốn song song thì mở nhiều file.

## File

| File | Vai trò |
|---|---|
| `build.rs` | tìm LibRaw (`LIBRAW_PREFIX` → vcpkg trên Windows → `pkg-config libraw_r`), sinh binding bindgen, chép DLL cạnh exe/test trên Windows |
| `src/lib.rs` | public API, tài liệu tổng quan |
| `src/ffi.rs` | binding C (sinh lúc build) |
| `src/file.rs` | `RawFile`, ảnh nhúng, `unpack`, black level |
| `src/integrity.rs` | phát hiện file bị cụt từ cấu trúc TIFF / ISO BMFF |
| `src/metadata.rs` | `RawMetadata`, `Orientation`, `CameraColor` |
| `src/cfa.rs` | `CfaImage`, `CfaPattern`, `Channel` |
| `src/binning.rs` | `bin_cfa`, `CameraRgb` |
| `src/error.rs` | `RawError` |
| `tests/samples.rs` | test trên RAW mẫu thật (`PA_RAW_SAMPLES`, tự bỏ qua nếu không có) |
| `examples/raw-info.rs` | in metadata, ảnh nhúng, WB as-shot, mức bão hoà từng kênh, thời gian unpack + gộp điểm |

## Build và test

Cần LibRaw ≥ 0.21 và libclang (bindgen):
- **Windows:** `VCPKG_ROOT` có `libraw[openmp]:x64-windows`, `LIBCLANG_PATH` (xem [dev-setup](../../docs/guides/dev-setup.md)).
- **macOS:** `brew install libraw llvm` (pkg-config tìm `libraw_r`).
- **Linux/CI:** `apt install libraw-dev libclang-dev`.

```powershell
cargo test -p pa-raw                       # unit test + test trên D:\dev\raw-samples (nếu có)
cargo run -p pa-raw --release --example raw-info -- D:\dev\raw-samples\fujifilm-raf
```

**Phụ thuộc:** LibRaw (hệ thống), `rayon`, `thiserror`. **Được dùng bởi:** (sắp tới) `pa-desktop` qua job nhập/develop, `pa-render`.

## Số đo

Máy dev i5-10300H (4C/8T), LibRaw 0.22.3 vcpkg OpenMP, bản release, 2026-12-13. `cargo test` đọc 59 file mẫu của 16+ dòng máy (gồm file trong thư mục có dấu tiếng Việt): đều mở, lấy được JPEG nhúng, unpack và gộp điểm.

| File | Cảm biến | unpack + chuẩn hoá | gộp điểm | ảnh làm việc |
|---|---|---:|---:|---|
| Sony A7 IV (ARW) | 7028×4688 | 186 ms | 26 ms | 3514×2344 |
| Canon R5 (CR3) | 8191×5463 | 279 ms | 45 ms | 4095×2731 |
| Sony A7R V (ARW) | 9564×6376 | 354 ms | 54 ms | 4782×3188 |
| Fujifilm X-T5 (RAF, X-Trans) | 7752×5178 | 788 ms | 31 ms | 2584×1726 |
| Nikon D850 (NEF nén) | 8288×5520 | 900 ms | 37 ms | 4144×2760 |

Mở file + đọc metadata ~1 ms. NEF/RAF chậm vì `unpack` của LibRaw đơn luồng với định dạng nén (đúng như D1b): chạy trong job nền, nhiều file song song.

## Chưa có (theo kế hoạch)

- Demosaic full-size: MHC, RCD/DHT (Bayer), Markesteijn (X-Trans): Phase 2, `pa-render`.
- File không phải CFA (sRAW, DNG tuyến tính): trả `RawError::NotCfa`, app lùi về ảnh nhúng (TBD).
- Giải mã JPEG nhúng thu nhỏ theo DCT cho file chỉ có ảnh nhúng rất lớn.
