# crates/pa-retouch

Ba phép sửa ảnh cục bộ. Tính toán thuần và tất định: không tự nạp model, không đọc RAW, không đọc catalog.

**Xoá vật thể** ([05 §6.2](../../docs/design/05-pipeline-spec.md)): từ nét cọ, dựng các **miếng vá** (`pa_color::Patch`) ở cỡ gốc. Bên gọi đưa vào hàm đọc điểm ảnh và hàm chạy model; crate lo phần chọn khung, đổi không gian màu, bỏ màu lạ và trả lại chi tiết thật.

**Bóp eo** ([05 §7](../../docs/design/05-pipeline-spec.md)): từ đường ngang eo người dùng kéo, tách người khỏi nền, dựng nền sau lưng, rồi co riêng lớp người. Kết quả cũng là một miếng vá.

**Làm mịn da** ([05 §6.1](../../docs/design/05-pipeline-spec.md)): từ ảnh làm việc, các khuôn mặt và vùng da do AI tìm, dựng một **bản đồ da** (`pa_color::SkinMap`) ở độ mạnh tối đa.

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
| `src/brush.rs` | nét cọ → các vùng xoá: gộp nét gần nhau, nới vùng, tô thành độ che phủ có viền mềm |
| `src/inpaint.rs` | `build_patches`: khung quanh vùng, chạy model, ghép chi tiết, đổi về tuyến tính; `affects` cho biết hai lần xoá có ảnh hưởng nhau không; `PATCH_VERSION` |
| `src/detail.rs` | tìm mảng ảnh thật giống nhất cho từng điểm (PatchMatch), thay màu lạ của model |
| `src/waist.rs` | bóp eo: `build_waist_base` (tìm người, làm sắc mép theo ảnh, dựng nền; cần AI) và `reshape` (co lớp người ở một mức; không cần AI); `edge_is_unclear` báo mép không rõ; `WAIST_VERSION` |
| `src/person.rs` | `build_person_mask`: mask mọi người trong ảnh cho phần chỉnh riêng Người và Nền, nhiều lượt model rồi ghép; `person_share`; `PERSON_VERSION` |
| `src/patch_file.rs` | `read_patches` / `write_patches`: miếng vá trong cache của dự án, ghi `.tmp` rồi đổi tên |
| `src/file.rs` | `read_map` / `write_map`: bản đồ trong cache của dự án, dạng PNG kèm vị trí các khuôn mặt; `read_person` / `write_person`: mask người, PNG xám; ghi `.tmp` rồi đổi tên |

## Lưu ý

- Mọi hằng số bán kính tính theo bề rộng khuôn mặt, nên ảnh cận mặt và ảnh toàn thân mịn như nhau.
- Đổi thuật toán hay hằng số thì tăng `MAP_VERSION` (da), `PATCH_VERSION` (xoá vật thể) hoặc `WAIST_VERSION` (bóp eo): tên file cache đổi theo và kết quả cũ được dựng lại.
- Người quay lưng (không thấy mặt) không được làm mịn: không có mặt thì không biết cỡ, và model hay nhận nhầm gỗ, cát là da.

```powershell
cargo test -p pa-retouch
```

Đo và xuất thử trên ảnh thật: test `skin_report` trong `apps/desktop/src-tauri/src/skin.rs` `retouch_report` trong `retouch.rs` và `person_report` trong `person.rs` cạnh đó.

**Phụ thuộc:** `pa-ai` (kiểu `Face`, `INPAINT_EDGE`, `PERSON_EDGE`), `pa-color` (`SkinMap`, `Patch`, `ToneMap`), `half`, `rayon`, `png`. **Được dùng bởi:** `pa-desktop`.
