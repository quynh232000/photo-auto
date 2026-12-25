# Xoá vật thể (2026-12-25)

Phần hai của Phase 6. Đặc tả: [05 §6.2](../design/05-pipeline-spec.md#62-xoá-vật-thể).

**Quyết định:** dùng Big-LaMa (Apache-2.0, 209 MB) ở 512 điểm, cộng một bước tự viết lấy lại chi tiết và hạt nhiễu từ ảnh thật. Miếng vá ở cỡ gốc, preview và bản xuất dùng chung.

## Chọn model

| Model | Kết quả trên ảnh cưới thật |
| --- | --- |
| Big-LaMa | nền liền mạch, hiếm khi thêm vật lạ → **chọn** |
| MI-GAN (nhỏ hơn nhiều) | hay vẽ ra vật không có trong ảnh → loại |

Bản ONNX có sẵn không chạy được trên DirectML vì phép nhân ma trận 5 chiều. `tools/model-export/fix_lama.py` viết lại 360 phép tính về 4 chiều; kết quả lệch bản gốc 1,6e-3 trên thang 0..255.

## Chất lượng

Xem bằng mắt ở cỡ vừa khung và 100%, trên sáu ảnh cưới (Sony ILCE-7M3):

- tường, cửa gỗ, kệ: sạch, hạt nhiễu khớp xung quanh;
- khăn ren, cành cây: vân tự nhiên, không còn viền màu (trước khi có bước bỏ màu lạ thì có);
- chấm nhỏ trên da: liền mạch ở 200%;
- khoanh thiếu một phần vật thì phần sót để lại vệt mờ ở mép. Tô rộng hơn vật một chút thì hết.

## Tốc độ

Bản release, i5-10300H + GTX 1650 Ti, RAW 24 MP, đo từ lúc nhả chuột tới lúc vật biến mất:

| Việc | Thời gian |
| --- | --- |
| Xoá một vật, công cụ đã mở được 4 giây | 0,9–1,2 s |
| Xoá một chấm nhỏ trên da | ~0,5 s |
| Thử cách khác | ~0,9 s |
| Hoàn tác, làm lại | ~0,1 s |
| Vật đầu tiên khi chưa nạp sẵn gì | 5,6 s |

Mở công cụ là nạp sẵn ảnh cỡ gốc và model, nên thường chỉ gặp dòng đầu. Tiêu chí Phase 6 là dưới 3 giây cho vùng ≤ 5% diện tích trên máy tham chiếu; máy dev yếu hơn mà đã đạt. Không có GPU rời thì mỗi lần chạy model mất khoảng 3–4,5 s (đo bằng Python trên cùng CPU).

Đo lại phần dựng miếng vá: test `retouch_report` trong `apps/desktop/src-tauri/src/retouch.rs`.

## Preview so với bản xuất

Xuất hai ảnh đã xoá vật rồi so với hình trên màn hình ở cùng cỡ: trong vùng xoá lệch trung bình 1/255.

## Giới hạn

- Xoá người hay vật lớn trên nền phức tạp cho kết quả mềm hơn xung quanh, vì model chỉ nhìn ở 512 điểm.
- Ảnh cỡ gốc giữ trong RAM khoảng 290 MB trong một phút sau lần xoá cuối.
- Dải ảnh dưới, lưới Thư viện và lưới Cảnh vẫn hiện ảnh chưa xoá.
- Mới thử trên một job, một máy ảnh, một máy tính. Chưa có photographer đánh giá.
- Model huấn luyện trên bộ ảnh Places2; cần xem lại điều khoản của bộ ảnh trước bản thương mại.
