# crates/pa-retouch

**Làm mịn da** ([05 §6.1](../../docs/design/05-pipeline-spec.md)): từ ảnh làm việc, các khuôn mặt và vùng da do AI tìm, dựng một **bản đồ da** (`pa_color::SkinMap`) ở độ mạnh tối đa. Tính toán thuần và tất định: không gọi model, không đọc RAW, không đọc catalog.

Vì sao là bản đồ dựng sẵn chứ không phải shader: phép lọc cần bán kính theo cỡ từng khuôn mặt và chỉ nhìn các điểm là da. Dựng một lần trên CPU thì preview và bản xuất đọc **cùng một dữ liệu** (ADR-03), và kéo thanh trượt chỉ còn một phép nhân cho mỗi điểm ảnh.

## File

| File | Vai trò |
|---|---|
| `Cargo.toml` | khai báo crate |
| `src/lib.rs` | public API |
| `src/grid.rs` | `LinearGrid`: thu ảnh tuyến tính theo diện tích về lưới cạnh dài 2048 (`GRID_EDGE`) |
| `src/mask.rs` | xác suất da → mask 0..1; chừa mắt kèm lông mày và môi bằng elip dựng từ 5 điểm mốc |
| `src/blur.rs` | lọc trung bình có trọng số, song song, chi phí không phụ thuộc bán kính |
| `src/smooth.rs` | `build_skin_map`: tách lớp theo cỡ mặt, bỏ loang sáng tối, bớt vân da, san loang màu; `MAP_VERSION` |
| `src/file.rs` | `read_map` / `write_map`: bản đồ trong cache của dự án, dạng PNG, ghi `.tmp` rồi đổi tên |

## Lưu ý

- Mọi hằng số bán kính tính theo bề rộng khuôn mặt, nên ảnh cận mặt và ảnh toàn thân mịn như nhau.
- Đổi thuật toán hay hằng số thì tăng `MAP_VERSION`: tên file cache đổi theo và bản đồ cũ được dựng lại.
- Người quay lưng (không thấy mặt) không được làm mịn: không có mặt thì không biết cỡ, và model hay nhận nhầm gỗ, cát là da.

```powershell
cargo test -p pa-retouch
```

Đo và xuất thử trên ảnh thật: test `skin_report` trong `apps/desktop/src-tauri/src/skin.rs`.

**Phụ thuộc:** `pa-ai` (kiểu `Face`), `pa-color` (`SkinMap`), `rayon`, `image` (chỉ PNG). **Được dùng bởi:** `pa-desktop`.
