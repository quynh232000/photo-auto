# Làm mịn da (2026-12-24)

Phần đầu của Phase 6. Đặc tả: [05 §6.1](../design/05-pipeline-spec.md#61-làm-mịn-da).

**Quyết định:** tìm da bằng MediaPipe selfie multiclass (Apache-2.0, 16 MB), dựng một bản đồ da cho mỗi ảnh trên CPU, preview và bản xuất cùng nhân bản đồ đó.

## Chất lượng

Xem bằng mắt ở mức 50 và 100 trên sáu ảnh cưới (Sony ILCE-7M3), mặt rộng từ khoảng 500 tới 1.360 px, da sáng và da ngăm, có kính, có trang điểm, có người mất nét ở tiền cảnh:

- vết loang, bóng nhẹ, quầng thâm giảm rõ; lỗ chân lông vẫn thấy ở 100%;
- nốt ruồi đậm, nếp mí và đuôi mắt, gọng kính, lông mày, tóc con, má hồng còn nguyên;
- không thấy quầng sáng hay viền ở mép mặt, cổ áo.

Vùng da xem thêm trên 24 ảnh rải đều trong job (toàn thân, đông người, quay nghiêng, không người): bám sát mặt, cổ, tay; không nhầm hoa, gỗ, rèm hay áo màu da. Chỗ hụt: vài bàn tay nhỏ, và một ảnh chỉ có tay mà bộ tìm mặt nhận nhầm là có mặt nên tay chỉ được làm mịn một phần.

## Tốc độ

Bản release, i5-10300H + GTX 1650 Ti, RAW 24 MP:

| Việc | Thời gian |
| --- | --- |
| Dựng bản đồ da, ảnh có 1–4 mặt (một lần cho mỗi ảnh) | 0,68–0,99 s |
| Xuất một ảnh, không / có làm mịn da | 0,53–0,59 s / 0,65–0,82 s |
| Từ lúc rê chuột vào mục Da tới khi xong, lần đầu gồm cả khởi động AI | 2,1 s |
| Các ảnh sau, trên 23 ảnh chưa có bản đồ | 0,27–1,03 s, trung vị ~0,6 s |
| Kéo thanh trượt (WebView2, Intel UHD) | không khung hình nào quá 17 ms |

Áp hàng loạt (2026-12-26, bản release, 16 ảnh RAW 24 MP đã phân tích, ổ D:):

| Việc | Thời gian |
| --- | --- |
| Từ lúc bấm Áp tới khi mức mới có hiệu lực cho cả 16 ảnh | 0,05–0,09 s |
| Chuẩn bị vùng da ở nền, chưa ảnh nào có bản đồ, gồm khởi động AI | 8,0 s |
| Đổi mức lần nữa, 15 ảnh đã có bản đồ | 0,3 s |

Bản đồ lưu trong cache của dự án, 120–260 KB mỗi ảnh.

Đo lại: test `skin_report` trong `apps/desktop/src-tauri/src/skin.rs`.

## Preview so với bản xuất

Golden test 36 ca, có hai ca làm mịn da ở mỗi engine: ΔE2000 trung bình ≤ 0,004, lớn nhất khoảng 1,2 (Intel UHD). Ngưỡng ADR-03 là 0,5 và P99 1,5.

## Giới hạn

- Người quay lưng, hoặc mặt quá nhỏ (dưới 12 điểm trên lưới 2048), không được làm mịn.
- Mức riêng từng người chỉ có trong một ảnh, chưa mang theo người đó sang ảnh khác. Da thuộc về ai được suy từ vị trí so với các khuôn mặt, nên tay người này đặt lên người kia thì nhận mức của người kia.
- Nốt mụn to và đậm chỉ mờ đi chứ không biến mất, vì thuật toán không phân biệt được với nốt ruồi. Xoá hẳn là việc của công cụ xoá vật thể.
- Mới xem trên một job, một máy ảnh, và chưa có photographer đánh giá. Tiêu chí Phase 6 (≥ 4/5 về độ giữ kết cấu da) chưa kiểm.
