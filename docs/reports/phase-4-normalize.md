# Phase 4: chất lượng và tốc độ Smart Normalize

Ngày đo: 2026-12-22. Máy: dev box (laptop i5-10300H 4 nhân / 8 luồng, 16 GB, GTX 1650 Ti + Intel UHD, Windows). Máy tham chiếu chưa đo.

## Kết luận

| Tiêu chí xong của Phase 4 | Kết quả |
| --- | --- |
| Độ lệch EV trong cùng cụm sau chuẩn hoá ≤ 0,15 EV (trung vị) | **đạt: 0,13 EV** trên một job cưới (trước khi cân 0,27) |
| ≥ 70% ảnh không cần chỉnh lại EV/WB theo người dùng beta | **chưa đo được**, cần photographer dùng thử |

Mọi hằng số hiệu chỉnh trên đúng một job, một máy ảnh. Trước khi mở beta cần thêm ít nhất vài job khác (tiệc tối, ngoài trời, máy khác hãng, da khác tông).

## Dữ liệu và cách đo

- Job cưới 349 ảnh Sony A7 III, 4,6 giờ, WB cố định lúc chụp, ánh sáng nhà, hành lang, sảnh khách sạn, phòng ngủ, ngoài trời. 35 ảnh gắn cờ Loại, 1 file RAW bị cụt; còn 313 ảnh được cân thành **31 cảnh**, cảnh lớn nhất 60 ảnh.
- 24 ảnh của 16 dòng máy khác (bộ CC0 của pixls, không có mặt người) chỉ xem bằng mắt: màu trắng trung tính, EV hợp lý (+1,4 tới +3,5).
- Độ lệch tính trên 279 ảnh có mặt, trong các cảnh có từ 3 ảnh có mặt: khoảng cách từ da của từng ảnh tới trung vị của cảnh. Lệnh chạy lại: xem [README của `pa-desktop`](../../apps/desktop/src-tauri/README.md).
- Đo ở hai chỗ. **Má và trán** là vùng thuật toán dùng để cân, nên có phần tự chấm điểm. **Đầu mũi** thì thuật toán không dùng, nhưng mũi bóng và nhỏ nên tự nó dao động so với má: hàng cuối bảng dưới là mức dao động đó, và số đo ở mũi không thể xuống thấp hơn dù cân hoàn hảo.

## Độ đều trong cảnh

Trung vị / P80:

| | Sáng, má và trán (EV) | Sáng, đầu mũi (EV) | Màu, má và trán (ΔE ab) | Màu, đầu mũi (ΔE ab) |
| --- | --- | --- | --- | --- |
| Chưa cân | 0,27 / 0,58 | 0,24 / 0,57 | 0,93 / 1,87 | 1,37 / 2,86 |
| Chỉ cân sáng | 0,13 / 0,30 | 0,17 / 0,40 | 1,30 / 2,69 | 1,73 / 3,48 |
| Màu chung cho cả cảnh | 0,13 / 0,30 | 0,17 / 0,40 | 1,30 / 2,66 | 1,68 / 3,40 |
| **Cân đầy đủ** | **0,13 / 0,30** | **0,17 / 0,40** | **1,13 / 2,12** | **1,61 / 3,29** |
| Dao động của chính phép đo ở mũi | | 0,14 / 0,32 | | 1,30 / 2,91 |

- Sáng: độ lệch giảm một nửa. Số đo độc lập ở mũi (0,17) chỉ cao hơn mức dao động của phép đo (0,14) một chút, nên khớp với kết luận từ má và trán.
- Màu: hàng "Chưa cân" thấp vì ảnh tối hơn gần 2,5 EV (màu của ảnh tối luôn nhạt hơn), chỉ nên so ba hàng đã cân. Job này chụp WB cố định nên trong cảnh vốn đã đều; phần chỉnh màu riêng từng ảnh bớt thêm được 13%.
- Đuôi vẫn còn: 5% ảnh lệch quá 0,6 EV ở má và trán. Phần chỉnh riêng bị kẹp ±0,5 EV theo ADR-07, để ảnh cố ý tối không bị kéo lên.
- L\* của da sau khi cân: P10 63, trung vị 67 (đúng mục tiêu), P90 70.

## Nguồn sáng ước lượng được

Không có thước màu trong ảnh nên chỉ kiểm được tính hợp lý: sảnh khách sạn 4050 K, hành lang 4170–4700 K, phòng khách ban ngày 5250–5450 K, lễ gia tiên 4900–5100 K, phòng ngủ có cửa sổ 5650 K, ngoài trời 5750–6100 K. Tint của mọi cảnh nằm trong ±6,5. 11 trong 31 cảnh có ít nhất một lý do bị hạ độ tin. Ba cảnh xuống dưới 0,5 và vào danh sách "cần duyệt", đều chỉ 2–5 ảnh, hai trong số đó gần như không có người.

## Tốc độ

| Việc | Số đo |
| --- | --- |
| Cân lần đầu 314 ảnh, từ lúc bấm tới khi có cảnh (đọc RAW, 3 ảnh cùng lúc) | 40 s (~7,8 ảnh/s) |
| Cân lại, đổi mục tiêu (gồm cả ghi catalog) | 0,10–0,12 s |
| Kéo thanh trượt ở cảnh 60 ảnh, 22 ô đang vẽ, Intel UHD | trung vị 16,6 ms, P95 20 ms mỗi khung hình |
| Ảnh đo trên đĩa | 0,69 MB mỗi ảnh (~2 GB cho 3.000 ảnh) |

Các số trên là bản release. Bản dev (`tauri:dev`) đo 149 ms mỗi ảnh (60 ảnh, 3 ảnh cùng lúc) nhờ bật tối ưu riêng cho `pa-raw`, `pa-color`, `pa-render` và `pa-normalize` trong `Cargo.toml` gốc; không bật thì khoảng 0,9 s mỗi ảnh.

## Khác bản thiết kế ban đầu

| Bản thiết kế | Bản đang chạy | Lý do |
| --- | --- | --- |
| Cắt cảnh khi nghỉ > 3 phút hoặc EV100 đổi > 1,5 | chọn cách cắt có tổng chi phí nhỏ nhất | lượng sáng cần bù trong cảnh lệch nhau P80 0,62 → 0,48 EV |
| Gray-world + white-patch | tìm cụm màu xám dày nhất | mảng màu lớn trong khung ít kéo lệch hơn |
| Kẹp phần lệch của từng ảnh | làm mượt theo ảnh giống và gần, rồi mới kẹp | hai tấm gần trùng nhau: lệch P80 0,34 → 0,145 EV |
| Không nói tới thông số chụp | bù theo EV100, tự bỏ khi máy đo sáng bám theo ánh sáng | cảnh người chụp đổi khẩu, tốc, ISO: 0,27 → 0,18 EV |
| Kẹp WB ±300 K | kẹp ±10 mired | cùng một độ lệch màu nhìn thấy ở mọi nhiệt độ |

## Việc cần quyết định

1. **Ảnh mặc định của app tối hơn JPEG của máy khoảng 1,8 EV** (P10 1,3, P90 2,3), nên lớp `normalize` phải gánh trung vị +2,4 EV. Nên cân nhắc một mức phơi sáng nền theo máy ảnh ở bước 0. Việc này đổi hình của mọi ảnh chưa cân nên là quyết định về `engine_version`, chưa làm.
2. **Màu da chuẩn** đang là một giá trị cho da châu Á. Khi có người dùng ở thị trường khác thì cần chọn được theo dự án.
3. **Dải WB của recipe** (2000–24000 K, neo ở WB lúc chụp) không đủ cho ảnh ngoài trời chụp nhầm WB đèn vàng. Muốn sửa triệt để phải đổi cách lưu `normalize.temp`.
