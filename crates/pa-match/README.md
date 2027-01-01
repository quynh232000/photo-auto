# crates/pa-match

So **ảnh khách gửi** (đã nén, đổi màu, cắt, chụp màn hình) với ảnh trong dự án để tìm đúng ảnh gốc ([02-domain W6b](../../docs/design/02-domain.md), [06 §3](../../docs/design/06-feature-ideas.md)). Tính toán thuần và tất định: không đọc file, không gọi model.

Embedding hay nhầm giữa các tấm gần giống nên chỉ dùng để lấy danh sách ứng viên (ở `pa-desktop`). Crate này căn khớp từng ứng viên rồi chấm điểm giống từng chi tiết, không phụ thuộc màu.

## File

| File | Vai trò |
|---|---|
| `Cargo.toml` | khai báo crate |
| `src/lib.rs` | public API và các bước theo thứ tự |
| `src/affine.rs` | `Affine`: phép biến đổi 2×3 |
| `src/plane.rs` | ảnh xám `f32`, làm mờ, chuẩn hoá tương phản cục bộ |
| `src/trim.rs` | `trim_border`: cắt viền phẳng của ảnh chụp màn hình |
| `src/coarse.rs` | dò thô: ảnh khách nằm ở đâu, cỡ nào trong ảnh gốc (80 px rồi 160 px) |
| `src/refine.rs` | chỉnh tinh phép biến đổi bằng ECC |
| `src/score.rs` | điểm giống sau khi căn khớp |
| `src/query.rs` | `Query`: ghép các bước cho một ảnh khách gửi |
| `src/decide.rs` | `decide`: chắc chắn (≥ 0,90 và hơn tấm thứ hai ≥ 0,05), cần xem lại (≥ 0,3, tối đa 4 ảnh), không thấy |

## Giới hạn hiện tại

- Ngưỡng lấy từ [spike](../../spikes/find-by-image/) trên **một** đám cưới, ảnh khách gửi **giả lập**. Chưa thử với ảnh Zalo thật.
- Ảnh gốc chỉ tìm được khi còn ít nhất khoảng 40% mỗi cạnh. Chụp lại màn hình bằng máy khác bị méo phối cảnh nên điểm thấp, thường vào nhóm cần xem lại.

```powershell
cargo test -p pa-match
```

**Phụ thuộc:** `image`, `fast_image_resize`, `rayon`. **Được dùng bởi:** `pa-desktop`.
