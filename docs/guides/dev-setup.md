# Moc Studio — Cài đặt môi trường phát triển

> Hướng dẫn thao tác: chuẩn bị máy, dữ liệu mẫu và repo trước khi bắt đầu [Phase 0](../design/03-planning.md#phase-0--spike-kỹ-thuật-23-tuần).
> Tạo: 2026-12-12. Các phiên bản ghi ở đây là tối thiểu; phiên bản cụ thể sẽ được khoá trong `mise.toml` và `rust-toolchain.toml` khi scaffold repo.

## Tổng quan

| Giai đoạn | Nội dung | Thời gian |
|---|---|---|
| A | Cài công cụ trên máy (Windows; macOS ở cuối) | ~nửa ngày |
| B | Chuẩn bị RAW và LUT mẫu | làm song song với A |
| C | Khởi tạo repo git và GitHub | ~1 giờ |

Sau giai đoạn C, chuyển sang các bước D1–D6 trong [03-planning.md](../design/03-planning.md#phase-0--spike-kỹ-thuật-23-tuần).

**Nguyên tắc dung lượng:** chỉ những gì bắt buộc mới cài lên ổ C (VS Build Tools, LLVM, CMake). Rust toolchain, vcpkg, libvips, RAW mẫu, cache và thư mục build đặt trong `D:\dev\`.

## A. Cài công cụ (Windows)

Chạy các lệnh trong PowerShell. Sau mỗi bước có đặt biến môi trường, **mở terminal mới** rồi mới kiểm tra.

### A1. Dọn ổ C
- Cần trống **≥ 30 GB** trước khi cài.
- Cách làm: Disk Cleanup → *Clean up system files*, bật Storage Sense, xoá `%TEMP%`, chuyển Downloads/Videos sang ổ D.
- **Kiểm tra:** `Get-PSDrive C` cho thấy Free ≥ 30 GB.

### A2. Thư mục và biến môi trường
```powershell
New-Item -ItemType Directory -Force D:\dev | Out-Null
[Environment]::SetEnvironmentVariable('RUSTUP_HOME', 'D:\dev\rustup', 'User')
[Environment]::SetEnvironmentVariable('CARGO_HOME',  'D:\dev\cargo',  'User')
```
- Phải làm **trước** khi cài rustup, nếu không toolchain sẽ nằm trên ổ C.
- **Kiểm tra:** `echo $env:CARGO_HOME` → `D:\dev\cargo`.

### A3. Visual Studio Build Tools (C++ + Windows SDK)
```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```
- Cần quyền admin. Chiếm khoảng 6–8 GB trên ổ C.
- Dùng bản **2022** (không phải `Microsoft.VisualStudio.BuildTools` bản 2026): Rust, vcpkg, CMake và Tauri đã hỗ trợ ổn định.
- **Kiểm tra:** `& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property displayName` in ra tên Build Tools.

### A4. Rust
```powershell
winget install Rustlang.Rustup
rustup default stable-x86_64-pc-windows-msvc
```
- **Kiểm tra:** `rustc --version`, `cargo --version`; `rustup show home` → `D:\dev\rustup`.

### A5. LLVM và CMake
```powershell
winget install LLVM.LLVM
winget install Kitware.CMake
[Environment]::SetEnvironmentVariable('LIBCLANG_PATH', 'C:\Program Files\LLVM\bin', 'User')
$p = [Environment]::GetEnvironmentVariable('Path', 'User')
[Environment]::SetEnvironmentVariable('Path', "$p;C:\Program Files\LLVM\bin", 'User')
```
- LLVM cần cho `bindgen` (sinh binding Rust cho LibRaw). Bộ cài LLVM **không** tự thêm vào PATH nên phải thêm tay; CMake thì tự thêm.
- **Kiểm tra:** `clang --version`, `cmake --version`.

### A6. vcpkg + LibRaw
```powershell
git clone https://github.com/microsoft/vcpkg D:\dev\vcpkg
D:\dev\vcpkg\bootstrap-vcpkg.bat -disableMetrics
D:\dev\vcpkg\vcpkg install "libraw[openmp]:x64-windows"
[Environment]::SetEnvironmentVariable('VCPKG_ROOT', 'D:\dev\vcpkg', 'User')
```
- LibRaw được link **động** (LGPL/CDDL, xem [04 §3](../design/04-analysis.md#3-rủi-ro-giấy-phép-license-model--thư-viện)).
- Mất khoảng 5 phút (biên dịch LibRaw và zlib, libjpeg, lcms2, jasper).
- Bản **OpenMP** (ADR-12) làm `unpack` Fujifilm/Canon CR3 nhanh 3–4×. `raw_r.dll` khi đó cần `VCOMP140.DLL` (có sẵn khi đã cài VS Build Tools; bộ cài app phải kèm VC++ runtime).
- **Kiểm tra:** có `raw_r.dll` trong `D:\dev\vcpkg\installed\x64-windows\bin\` và `raw_r.lib` trong `...\lib\`. Dùng bản `raw_r` (an toàn đa luồng) để giải mã song song.
- **Lưu ý Windows:** mở file bằng `libraw_open_wfile` (UTF-16). `libraw_open_file` (ANSI) lỗi với đường dẫn có dấu tiếng Việt.

### A7. libvips
- Tải bản build sẵn **`vips-dev-x64-web-<phiên bản>.zip`** (bản link động, không có hậu tố `-static`) từ trang releases của `libvips/build-win64-mxe` trên GitHub. Đang dùng: 8.19.0.
- Chọn bản `web`, **không** chọn bản `all`: `web` đủ JPEG/TIFF/WebP/PNG/HEIF + ICC; `all` kèm thêm thư viện PDF giấy phép GPL, không hợp với sản phẩm đóng nguồn.
- Giải nén vào `D:\dev\vips` (để `bin\` nằm ngay dưới thư mục này), rồi thêm vào PATH:
```powershell
$p = [Environment]::GetEnvironmentVariable('Path', 'User')
[Environment]::SetEnvironmentVariable('Path', "$p;D:\dev\vips\bin", 'User')
```
- **Kiểm tra:** `vips --version`.

### A8. Driver GPU
- Cập nhật driver NVIDIA bản mới nhất (qua GeForce Experience / NVIDIA App hoặc trang NVIDIA). Driver cũ có thể làm DirectML lỗi và không chạy được CUDA EP.
- **Kiểm tra:** `nvidia-smi` hiện phiên bản driver mới.

### A9. Công cụ phụ trợ
```powershell
winget install jdx.mise
winget install GitHub.cli
winget install astral-sh.uv
[Environment]::SetEnvironmentVariable('MISE_DATA_DIR', 'D:\dev\mise', 'User')
[Environment]::SetEnvironmentVariable('UV_CACHE_DIR',  'D:\dev\uv-cache', 'User')
gh auth login
```
- `MISE_DATA_DIR` và `UV_CACHE_DIR` đưa Node/Python và cache Python sang ổ D.
- `gh auth login`: chọn `GitHub.com` → `HTTPS` → dùng thông tin đăng nhập cho git → `Login with a web browser`.
- `mise`: khoá phiên bản Node, pnpm, Python cho dự án.
- `gh`: làm việc với GitHub (repo, PR, Actions).
- `uv`: môi trường Python cho `tools/model-export` (chỉ dùng offline).
- **Kiểm tra:** `mise --version`, `uv --version`, `gh auth status`.

### A10. Kiểm tra tổng
- Build và chạy một project Rust nhỏ gọi LibRaw (đọc EXIF của 1 file RAW mẫu).
- Đạt khi build không lỗi, chương trình in ra tên máy ảnh và kích thước ảnh.
- Khi chạy, thư mục `D:\dev\vcpkg\installed\x64-windows\bin` phải có trong PATH (hoặc copy các DLL cạnh file `.exe`).

## Trạng thái máy dev Windows (2026-12-13)

| Bước | Trạng thái | Phiên bản |
|---|---|---|
| A1 Ổ C | ✅ | còn 30,9 GB sau khi cài |
| A2 Biến môi trường | ✅ | `RUSTUP_HOME`, `CARGO_HOME` → `D:\dev` |
| A3 VS Build Tools | ✅ | 2022 17.14.46 · MSVC 14.44 · Windows SDK 10.0.26100 |
| A4 Rust | ✅ | 1.100.1 stable MSVC |
| A5 LLVM, CMake | ✅ | LLVM 23.1.7 · CMake 4.4.4 |
| A6 vcpkg + LibRaw | ✅ | LibRaw 0.22.3 (1.258 dòng máy) |
| A7 libvips | ✅ | 8.19.0 (x64-web) |
| A8 Driver NVIDIA | ⏳ | đang 512.78, cần cập nhật |
| A9 mise, gh, uv | ✅ | mise 2026.12.6 · gh 2.106.1 · uv 0.13.15 · đã đăng nhập GitHub |
| C1–C2 Repo | ✅ | GitHub private `photo-auto`, nhánh mặc định `main` |
| A10 Kiểm tra tổng | ✅ | đọc được Sony ILCE-7M3 `.ARW` (đường dẫn có dấu, qua `open_wfile`) |

### Không cần cài tay
| Thành phần | Lý do |
|---|---|
| ONNX Runtime | crate `ort` tự tải binary khi build |
| Tauri CLI | cài qua pnpm/cargo trong repo |
| WebView2 | đã có sẵn trên Windows 10/11 |
| PostgreSQL, Docker | chỉ cần từ Phase 5 (Cloud API) |

## A′. macOS (Apple Silicon)

```bash
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install rustup libraw vips llvm cmake mise gh uv
rustup-init -y
```
- Node và pnpm cài qua `mise` khi đã có repo.
- **Kiểm tra:** `rustc --version`, `vips --version`, `pkg-config --modversion libraw`.

## B. Dữ liệu mẫu

### B1. RAW mẫu
- Đặt ở `D:\dev\raw-samples\<hãng>-<dòng máy>\`. **Không đưa vào git** (dung lượng lớn, ảnh của khách).
- Tối thiểu **10 dòng máy**, mỗi dòng 3–5 ảnh, có cả ISO cao và ảnh ngược sáng.
- Ưu tiên: Canon CR3 và CR2 · Sony ARW · Nikon NEF · Fujifilm RAF (X-Trans) · DNG · các dòng máy photographer Việt hay dùng.
- Chỉ dùng ảnh có quyền sử dụng cho kiểm thử nội bộ.

### B2. LUT mẫu
- 3–5 file `.cube` thường dùng, đặt ở `D:\dev\lut-samples\`. Nên có cả LUT 33³ và 65³.

## C. Khởi tạo repo

### C1. Git cục bộ
- `git init` tại thư mục gốc `photo_auto/` (docs và code chung một repo).
- `.gitignore` tối thiểu: `target/`, `node_modules/`, `dist/`, `*.CR2 *.CR3 *.ARW *.NEF *.RAF *.DNG`, thư mục cache, `.env*`.
- Commit đầu tiên: bộ docs hiện có.

### C2. GitHub
- Tạo repo **private** bằng `gh repo create`, tên repo là định danh kỹ thuật (không cần trùng tên thương mại, xem ADR-11).
- Push nhánh `main`. CI (GitHub Actions) được thêm khi scaffold ở Phase 1.

## Xử lý sự cố thường gặp

| Triệu chứng | Nguyên nhân thường gặp | Cách xử lý |
|---|---|---|
| `link.exe not found` khi `cargo build` | thiếu VS Build Tools hoặc chưa mở terminal mới | làm lại A3, mở terminal mới |
| `Unable to find libclang` | thiếu `LIBCLANG_PATH` | làm lại A5 |
| Không tìm thấy LibRaw khi build | thiếu `VCPKG_ROOT` hoặc chưa cài `libraw:x64-windows` | làm lại A6 |
| `vips` không chạy được | `D:\dev\vips\bin` chưa có trong PATH | làm lại A7, mở terminal mới |
| Toolchain Rust nằm trên ổ C | cài rustup trước khi đặt `RUSTUP_HOME`/`CARGO_HOME` | gỡ rustup, làm lại A2 rồi A4 |
