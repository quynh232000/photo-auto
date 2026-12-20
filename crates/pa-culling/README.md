# crates/pa-culling

Từ số đo AI thô (bảng `analysis`) ra **nhóm burst, điểm chất lượng và đề xuất Pick/Reject** ([02-domain W2](../../docs/design/02-domain.md), [05 §4.2–4.3](../../docs/design/05-pipeline-spec.md)). Tính toán thuần và tất định: không đọc catalog, không gọi model. Đổi ngưỡng hay độ nghiêm thì chạy lại trong vài ms, không phải phân tích lại ảnh.

## File

| File | Vai trò |
|---|---|
| `Cargo.toml` | khai báo crate |
| `src/lib.rs` | public API, `PhotoSignals` (đầu vào), `SCORER_REF` (phiên bản thuật toán) |
| `src/policy.rs` | `CullingPolicy`: độ nghiêm 0..1 và các ngưỡng suy ra |
| `src/burst.rs` | `group_bursts`: gom ảnh liền kề theo thời gian + cosine embedding, cắt chuỗi dài |
| `src/score.rs` | `score`: điểm tổng và các thành phần; chọn mặt chủ thể |
| `src/eyes.rs` | điểm mở mắt trong burst: ghép cùng người giữa các tấm, so mức khép mắt với tấm mở nhất của chính họ |
| `src/suggest.rs` | `cull`: ảnh tốt nhất mỗi nhóm, đề xuất và lý do |

## Giới hạn hiện tại

- Mắt chỉ chấm **trong burst** (so với chính người đó ở tấm khác) và chỉ ảnh hưởng chọn ảnh tốt nhất, không bao giờ tự loại ảnh. Lý do: trên ảnh tĩnh, mắt nhắm, nhìn xuống và cười híp cho hệ số `eyeBlink` gần như nhau (đo 2026-12-20, xem đầu `src/eyes.rs`). Ngưỡng (`EXCESS_OK` 0,15, `EXCESS_CLOSED` 0,5) chưa hiệu chỉnh trên burst có chớp mắt thật.
- Chưa chuẩn hoá độ nét theo ISO: ảnh ISO cao có nhiễu nên điểm nét hơi cao hơn thực tế.
- Ngưỡng hiệu chỉnh trên **một** bộ ảnh cưới (349 ảnh đã chọn sẵn), chưa có bộ đánh giá nhiều job.

```powershell
cargo test -p pa-culling
```

**Phụ thuộc:** `pa-ai` (kiểu `Face`, `GlobalQuality`, hàm `cosine`), `serde`. **Được dùng bởi:** `pa-desktop`.
