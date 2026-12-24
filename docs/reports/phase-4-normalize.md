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

1. ~~Ảnh mặc định của app tối hơn JPEG của máy khoảng 1,8 EV.~~ **Đã làm 2026-12-24** bằng nền phơi sáng đo theo từng ảnh (engine màu 2, [05 §2](../design/05-pipeline-spec.md#2-pipeline-màu-color-pipeline)); xem mục dưới.
2. ~~Màu da chuẩn đang là một giá trị cho da châu Á.~~ **Đã làm 2026-12-24:** chọn được một ảnh màu da chuẩn cho từng dự án; xem mục cuối.
3. **Dải WB của recipe** (2000–24000 K, neo ở WB lúc chụp) không đủ cho ảnh ngoài trời chụp nhầm WB đèn vàng. Muốn sửa triệt để phải đổi cách lưu `normalize.temp`.

## Bổ sung 2026-12-24: đo lại với engine màu 2

Các bảng ở trên đo với engine màu 1 và bộ giải `normalize-stat@1`. Bộ giải `@2` tính cho engine 2, đo trên cùng job, cùng máy (một ảnh bị thay bằng JPEG để thử, vài cảnh người dùng đã khoá giữ nguyên):

| Trung vị / P80 | Sáng, má và trán (EV) | Sáng, đầu mũi (EV) | Màu, má và trán (ΔE ab) |
| --- | --- | --- | --- |
| Chưa cân | 0,26 / 0,56 | 0,24 / 0,57 | 2,21 / 4,33 |
| Chỉ cân sáng | 0,12 / 0,30 | 0,16 / 0,39 | 2,30 / 4,30 |
| **Cân đầy đủ** | **0,12 / 0,30** | **0,16 / 0,39** | **1,93 / 3,47** |

- Tiêu chí ≤ 0,15 EV vẫn đạt.
- Số ΔE màu không so được với bảng cũ: đường cong mới cho màu đậm và tương phản hơn nên cùng một độ lệch hiện ra số lớn hơn. So trong cùng engine, phần chỉnh màu bớt được 16% (trước: 13%).
- So bản **cân lại** với bản **chuyển từ engine cũ**: `normalize.ev` lệch trung vị 0,02 EV, P95 0,06 EV. Lệch nhiều nhất là 5 ảnh không có mặt người ở đầu buổi (+0,4 tới +0,65 EV), nay được gom chung cảnh với các ảnh có mặt chụp ngay sau.
- Phép đo này bắt được một lỗi khi chuyển công thức: ảnh không có mặt người mà có cửa sổ cháy sáng bị kéo xuống −2,8 EV. Đã sửa, có test `a_blown_window_does_not_darken_the_room`.

## Bổ sung 2026-12-24: ảnh màu da chuẩn theo dự án

Lấy lần lượt 8 ảnh rải đều trong job (cùng job, cùng máy) làm màu da chuẩn, rồi so da của ảnh đó với trung vị da của 27 cảnh còn lại chưa khoá. Đo ở má và trán, mỗi ảnh một mặt nổi bật nhất trong vùng nét:

| Khoảng cách từ da của job tới ảnh chuẩn (trung vị / xa nhất của 8 lần) | Trước | Sau |
| --- | --- | --- |
| Độ sáng, L\* | 3,3 / 11,2 | 0,1 / 0,3 |
| Màu, ΔE ab | 2,3 / 5,9 | 0,9 / 2,0 |

- Chọn một ảnh mất 0,25–0,3 s (bản debug). Bỏ ảnh chuẩn thì phơi sáng của mọi cảnh trở về đúng như trước.
- Đo ở mũi, vùng thuật toán không dùng, thì da của job dịch cùng chiều và cùng cỡ, nhưng không so thẳng với mũi của ảnh chuẩn được: một chiếc mũi bóng lệch tới 10 đơn vị so với má của chính nó.
- Bản đầu lấy mặt to và rõ nhất, và chọn nhầm người quay phim mờ ở tiền cảnh thay cho cô dâu, kéo cả buổi lạnh tới kịch thanh trượt. Nay dùng chung luật chọn mặt chủ thể với phần lọc ảnh.
- Chưa đo: người dùng có hài lòng với kết quả không, và job có nhiều nước da khác hẳn nhau.

Đo lại: test `reference_on_project` trong `normalize_report.rs`.
