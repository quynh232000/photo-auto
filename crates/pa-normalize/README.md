# crates/pa-normalize

**Smart Normalize** ([05 §5](../../docs/design/05-pipeline-spec.md), [ADR-07](../../docs/design/01-architecture.md), [02-domain W3](../../docs/design/02-domain.md)): chia job thành cảnh, rồi cho cả cảnh cùng một độ sáng da và một màu ánh sáng. Tính toán thuần và tất định: không đọc file, không đọc catalog, không gọi model.

Hai bước tách rời:

1. **Đo** mỗi ảnh một lần trên bản thu nhỏ 512 px (`measure_color`, `measure_skin`). Tầng app lưu số đo vào bảng `analysis`.
2. **Giải** cả dự án từ số đo (`Normalizer`). Đổi mục tiêu, tách hay gộp cảnh chỉ chạy lại bước này: 10 ms cho 349 ảnh (i5-10300H).

## File

| File | Vai trò |
|---|---|
| `Cargo.toml` | khai báo crate |
| `src/lib.rs` | public API: kiểu đầu vào / kết quả, `Normalizer` (`segment`, `solve`), `Issue`, phiên bản phép đo và bộ giải |
| `src/light.rs` | `LightSource` (mired, tint) tuyệt đối; `CameraWhite` quy màu của mọi ảnh về cùng một mốc dù WB lúc chụp khác nhau |
| `src/target.rs` | `NormalizeTarget`: độ sáng da (L*), độ ấm, độ hồng; đổi ngược tone map của engine 2 ra phơi sáng cần có |
| `src/measure.rs` | số đo của một ảnh: độ sáng giữa khung, phân vị, phần cháy sáng, màu xám của khung hình, da ở hai má và trán |
| `src/cues.rs` | từ số đo ra bằng chứng về nguồn sáng và lượng sáng cần bù, kèm trọng số |
| `src/segment.rs` | chia dãy ảnh của một máy thành cảnh bằng quy hoạch động |
| `src/solve.rs` | giải một cảnh: nguồn sáng, mức sáng, phần chỉnh nhỏ của từng ảnh, độ tin và lý do |
| `src/reference.rs` | màu da chuẩn theo dự án: `SkinLook` đo da đang hiện ra ở một ảnh, `match_skin` tìm mục tiêu để cả job giống nó |
| `src/stats.rs` | phân vị, trung vị có trọng số |

## Cách làm, tóm tắt

- **Màu ánh sáng** là trung bình có trọng số của ba ước lượng độc lập: da (so với màu da chuẩn), màu xám của khung hình, và WB lúc chụp. Bằng chứng nào yếu thì ít tiếng nói. Không có mặt lẫn vùng xám thì gần như giữ WB lúc chụp.
- **Độ sáng** nhắm vào da người. Ảnh không có mặt suy từ độ sáng giữa khung, chỉnh theo các ảnh có mặt trong cùng job; job gần như không có mặt nào thì theo độ sáng JPEG của máy.
- **EV trả về** tính từ nền phơi sáng của ảnh (`PhotoInput::baseline_ev`), vì pipeline đã cộng sẵn nền đó. `normalize-stat@1` là bản cũ cho engine màu 1; `solver_engine` cho biết giá trị của một cảnh thuộc engine nào.
- **Cảnh** là cách cắt có tổng chi phí nhỏ nhất: độ lệch bên trong mỗi đoạn cộng giá cố định cho mỗi nhát cắt (rẻ hơn khi có khoảng nghỉ dài).
- **Từng ảnh** = giá trị cảnh + phần lệch nhỏ đã làm mượt theo các ảnh giống nó và chụp gần nó, kẹp ±0,5 EV, ±10 mired (~±300 K), ±8 tint.
- **Màu da chuẩn theo dự án:** người dùng chỉ một ảnh ưng ý. `match_skin` cân thử, so trung vị da của job với ảnh đó, bù phần lệch, lặp 4 lượt. So trung vị thay vì lấy thẳng số đo làm mục tiêu, vì độ lệch so với màu da có sẵn gồm cả nước da của người trong job.
- **Độ tin** là tích các hệ số phạt; mỗi lý do là một `Issue`. Dưới 0,5 thì UI đưa vào danh sách "Cần duyệt".

## Giới hạn hiện tại

- Hằng số hiệu chỉnh trên **một** job cưới (349 ảnh Sony A7 III, da châu Á, chụp WB cố định). Đã nhìn thử 24 ảnh của 16 dòng máy khác, chưa có bộ đánh giá nhiều job.
- Màu da có sẵn là một màu duy nhất, và cả job chung một mục tiêu. Da rất sẫm hoặc rất sáng bị kéo về cùng độ sáng đó: chọn ảnh màu da chuẩn, kéo thanh "Độ sáng da", hoặc chỉnh theo cảnh.
- Ảnh chuẩn chỉ dùng một khuôn mặt và không nhận ra ai với ai: ảnh của người trắng hơn hẳn mọi người khác làm cả job sáng lên.
- `temp` của recipe neo ở 6500 = WB lúc chụp và chỉ chạy trong 2000–24000 K, nên ảnh chụp ngoài trời mà máy để WB đèn vàng chỉ kéo ấm lại được chừng 110 mired. Trường hợp này báo `OutOfRange`.
- Ảnh trong một cảnh dưới hai loại đèn (cửa sổ + đèn vàng) chỉ có một WB; báo `MixedLight`.

```powershell
cargo test -p pa-normalize
```

Đo trên dự án thật: xem `apps/desktop/src-tauri/src/normalize_report.rs`.

**Phụ thuộc:** `pa-ai` (kiểu `Face`, hàm `cosine`), `pa-color` (ma trận WB, tone map), `serde`. **Được dùng bởi:** `pa-desktop`.
