# Thứ tự build bản dùng thử để chạy trên máy Windows khác

Tài liệu ghi lại quy trình build bản release (dạng portable, không qua bộ cài vì `bundle.active` đang tắt) để mang sang máy Windows khác chạy thử.

---

## 1. Chuẩn bị môi trường trên máy build (làm 1 lần)

1. **Toolchain JS & Rust:**
   - Cài `Node 26` và `pnpm 12` (theo `.mise.toml`):
     ```powershell
     mise install
     ```
   - Cài Rust `1.100.1` (theo `rust-toolchain.toml`, `rustup` tự nhận khi chạy `cargo`).
   - Cài **Visual Studio Build Tools** với workload **Desktop development with C++** (MSVC).
2. **Thư viện native cho `pa-raw`** (xem `crates/pa-raw/build.rs`):
   - **LibRaw (`raw_r`, liên kết động):** cài qua vcpkg (`libraw[openmp]:x64-windows`) và đặt biến môi trường `VCPKG_ROOT` (hoặc đặt `LIBRAW_PREFIX` trỏ tới thư mục chứa `include/libraw/libraw.h`, `lib/`, `bin/`).
   - **LLVM / `libclang`:** cài LLVM và đặt biến môi trường `LIBCLANG_PATH` (phục vụ `bindgen`).
3. **Cài dependencies của workspace:**
   ```powershell
   mise exec -- pnpm install
   ```

---

## 2. Kiểm tra nhanh trước khi build (khuyến nghị)

Chạy tại thư mục gốc repo để đảm bảo code không lỗi trước khi mất thời gian build release:

```powershell
mise exec -- pnpm check:types
mise exec -- pnpm lint
mise exec -- pnpm check:rust
```

---

## 3. Build bản Release

Chạy tại thư mục gốc repo:

```powershell
# Tùy chọn: trỏ thư mục build Rust ra ổ D để tránh đầy ổ C
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'

# Build bản release (không đóng gói bộ cài)
mise exec -- pnpm --filter @photo-auto/desktop tauri:build --no-bundle
```

**Thứ tự diễn ra tự động trong lệnh trên:**
1. `apps/desktop/scripts/brand-config.mjs` sinh `src-tauri/tauri.brand.conf.json` từ `config/brand.json`.
2. Tauri chạy `beforeBuildCommand` (`pnpm build`) để build giao diện React ra `apps/desktop/dist`.
3. Cargo biên dịch `pa-desktop` ở chế độ `--release`, nhúng toàn bộ UI vào file `.exe`.
4. `crates/pa-raw/build.rs` tự động chép 5 file DLL của LibRaw vào cùng thư mục `<CARGO_TARGET_DIR>\release\`.

> Nếu không đặt `$env:CARGO_TARGET_DIR`, sản phẩm build sẽ nằm tại `target\release\` ở gốc repo.

---

## 4. Gom file để mang sang máy khác

Trong thư mục `<CARGO_TARGET_DIR>\release\`, bắt buộc phải copy **đủ 8 file sau** vào cùng một thư mục (giữ ngang hàng với nhau):

- `pa-desktop.exe`
- `raw_r.dll`
- `jpeg62.dll`
- `lcms2-2.dll`
- `libz.dll`
- `jasper.dll`
- `pa-ai-worker.exe` (tiến trình AI)
- `DirectML.dll`

Muốn dùng **Phân tích AI** thì thêm thư mục `models\` cạnh `pa-desktop.exe`, chứa 4 file (~19 MB, lấy từ `D:\dev\models`): `face_detection_yunet_2023mar.onnx`, `face_landmarker_v2.onnx`, `face_blendshapes_v2.onnx`, `mobilenetv3_large_embed.onnx`. Thiếu model thì app vẫn chạy, chỉ nút này báo lỗi.

Có thể dùng đoạn PowerShell sau để gom nhanh và nén `.zip`:

```powershell
$releaseDir = 'D:\dev\target\photo-auto\release'
$outDir = 'D:\dev\dist-portable\photo-auto'

New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$files = @(
  'pa-desktop.exe',
  'raw_r.dll',
  'jpeg62.dll',
  'lcms2-2.dll',
  'libz.dll',
  'jasper.dll',
  'pa-ai-worker.exe',
  'DirectML.dll'
)

foreach ($f in $files) {
  Copy-Item -Path (Join-Path $releaseDir $f) -Destination $outDir -Force
}

New-Item -ItemType Directory -Force -Path "$outDir\models" | Out-Null
$models = 'face_detection_yunet_2023mar.onnx', 'face_landmarker_v2.onnx', 'face_blendshapes_v2.onnx', 'mobilenetv3_large_embed.onnx'
foreach ($m in $models) { Copy-Item "D:\dev\models\$m" "$outDir\models" -Force }

Compress-Archive -Path "$outDir\*" -DestinationPath 'D:\dev\dist-portable\photo-auto-win-x64.zip' -Force
```

---

## 5. Chạy thử trên máy Windows khác

### Yêu cầu trên máy đích
- **Hệ điều hành:** Windows 10 hoặc Windows 11 (64-bit / `x64`).
- **Microsoft Edge WebView2 Runtime:** Windows 11 và Windows 10 bản mới thường có sẵn; nếu chưa có thì tải bản *Evergreen Standalone Installer* từ Microsoft.
- **Microsoft Visual C++ Redistributable (x64):** cần có để chạy binary MSVC và các DLL của LibRaw (OpenMP).

### Cách chạy
1. Giải nén file `photo-auto-win-x64.zip` ra một thư mục bất kỳ.
2. Đảm bảo `pa-desktop.exe`, `pa-ai-worker.exe` và 6 file `.dll` nằm cùng thư mục.
3. Chạy trực tiếp `pa-desktop.exe`.

---

## 6. Lỗi thường gặp khi chạy trên máy khác

| Hiện tượng | Nguyên nhân | Cách khắc phục |
| --- | --- | --- |
| Báo thiếu `raw_r.dll`, `jpeg62.dll`, `lcms2-2.dll`, `libz.dll` hoặc `jasper.dll` | Copy thiếu DLL đi kèm `.exe` | Copy đủ cả 5 DLL vào cùng thư mục với `pa-desktop.exe` |
| Báo thiếu `VCRUNTIME140.dll`, `MSVCP140.dll` hoặc `vcomp140.dll` | Máy đích thiếu thư viện runtime MSVC / OpenMP | Cài **Visual C++ Redistributable (x64)** |
| Không mở được cửa sổ hoặc báo lỗi WebView2 | Máy đích chưa có WebView2 Runtime | Cài **Microsoft Edge WebView2 Runtime** |
| Windows SmartScreen cảnh báo khi mở lần đầu | Bản build thử chưa ký số (sẽ bật ở Phase 5) | Chọn **More info → Run anyway** |
