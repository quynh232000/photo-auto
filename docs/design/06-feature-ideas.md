# Moc Studio — Ý tưởng tính năng khác biệt

> Các tính năng giúp sản phẩm khác với ứng dụng cùng loại. Chỉ là đề xuất, chưa có code.
> Tạo: 2026-12-22 · Trạng thái: **để dành**, chưa xếp vào [kế hoạch](./03-planning.md). Khi quay lại làm, bắt đầu từ [§7](#7-khi-quay-lại-làm).

## 1. Vì sao cần

Hai hướng khác biệt ghi ở [04 §6](./04-analysis.md#6-bối-cảnh-thị-trường-ngắn) không còn riêng nữa: Aftershoot đã gộp lọc, chỉnh RAW, retouch và giao ảnh vào một chỗ, còn Lightroom Classic đã có lọc ảnh AI. Vì vậy các ý dưới đây nhắm vào việc đối thủ chưa làm: **quy trình chốt ảnh với khách và đám cưới Việt**.

Hiện trạng đối thủ tại 2026-12-22. Thông tin lấy từ changelog, trang trợ giúp và bài viết, **chưa dùng thử app nào**:

| Sản phẩm | Đã có | Nguồn |
|---|---|---|
| Aftershoot | Lọc, RAW editor, retouch, gallery giao ảnh; lọc về đúng số ảnh định trước; lọc theo từng người sau khi AI chọn xong | [changelog](https://aftershoot.com/changelog/), [SLR Lounge](https://www.slrlounge.com/aftershoot-complete-photographer-workflow-platform-from-culling-to-client-galleries/) |
| Lightroom Classic | Assisted Culling: nét chủ thể, nét mắt, mắt mở; tự xếp chồng ảnh giống nhau | [Julieanne Kost](https://jkost.com/blog/2025/10/assisted-culling-early-access-auto-stacking-in-lightroom-classic.html) (10/2025, lúc đó còn Early Access) |
| FilterPixel | Chế độ cưới; lọc về đúng số ảnh định trước | [SLR Lounge](https://www.slrlounge.com/filterpixel-ai-photo-culling-deep-cull/) |
| Narrative | Gửi ảnh đã chọn kèm sao sang Lightroom | [trợ giúp](https://help.narrative.so/en/articles/7337386-send-images-from-narrative-to-lightroom-on-mac) |
| Evoto Instant | Giao ảnh ngay tại sự kiện, mã QR, khách quét mặt để tìm ảnh của mình | [trang tính năng](https://www.evoto.ai/features/photo-delivery) |

## 2. Tóm tắt

| # | Tính năng | Công sức | Đề xuất làm lúc | Phụ thuộc chính |
|---|---|---|---|---|
| 1 | [Tìm ảnh gốc từ ảnh khách gửi](#3-tìm-ảnh-gốc-từ-ảnh-khách-gửi) | Nhỏ | Ngay sau Phase 3 | Embedding ảnh (đã có) |
| 2 | [Ghép nhiều máy chụp](#4-ghép-nhiều-máy-chụp) | Vừa | Trong Phase 4 | Job thật chụp bằng ≥ 2 máy |
| 3 | [Soát lỗi trước khi giao](#5-soát-lỗi-trước-khi-giao) | Vừa | Trong Phase 4 | Cụm cảnh (`SceneCluster`, Phase 4) |
| 4 | [Bảng nghi lễ Việt](#6-bảng-nghi-lễ-việt) | Lớn | Sau closed beta | Cụm cảnh, ảnh cưới Việt có gắn nhãn |

Công sức là đánh giá tương đối, chưa ước lượng theo tuần. Các tiêu chí xong bên dưới là giá trị khởi đầu, chưa có số đo làm căn cứ.

## 3. Tìm ảnh gốc từ ảnh khách gửi

**Vấn đề:** khách chốt ảnh qua Zalo bằng danh sách mã số, ảnh đã nén hoặc ảnh chụp màn hình. Studio phải dò lại từng file RAW.

**Trạng thái:** bước 1 (dán danh sách mã) đã làm 2026-12-27, kết quả lưu thành bộ sưu tập ([02 W6b](./02-domain.md#w6b-khách-chốt-ảnh)). Bước 2 (thả ảnh khách gửi) đã viết vào app 2027-01-01 (`pa-match`, `find_by_image.rs`), **mới thử bằng ảnh giả lập** ([kết quả](../../spikes/find-by-image/results/find-by-image-2027-01-01-i5-10300H.md)).

**App làm gì:**
1. *Dán danh sách mã* (vd. `0123, 456, DSC_0789`): app so với phần số trong tên file. Hai máy có thể trùng số, khi đó hiện cả hai để người dùng chọn.
2. *Thả ảnh khách gửi vào*: app tìm ảnh gốc theo nội dung, kể cả khi ảnh đã nén, đổi màu, bị cắt hoặc là ảnh chụp màn hình.
3. Kết quả chia ba nhóm: chắc chắn, cần xem lại, không thấy. Người dùng xác nhận rồi mới gom thành một tập để chỉnh.

**Đối thủ và công cụ hiện có:** studio Việt đang dùng công cụ rời, chỉ so theo tên file ([Hoàng Phúc Photo](https://hoangphucphoto.com/tools/loc-anh-theo-danh-sach/), [AlbumSE](https://albumse.online/phanmem/locanhtheoten.html)). Excire [tìm được theo ảnh ngoài catalog](https://excire.com/en/tutorials/excire-search-2024/beispielsuche/), nhưng trang hướng dẫn chỉ nói tới một ảnh mỗi lần. Changelog của Aftershoot không nhắc tới việc này.

**Đã có:** embedding từng ảnh trong bảng `analysis`, preview 2048 px, tên file trong `source_path`.
**Còn thiếu:** thử với ảnh Zalo thật và job khoảng 3.000 ảnh để chỉnh ngưỡng; đọc ảnh HEIC của iPhone.

### Đo lại bằng MobileNetV3 (2027-01-01)

Một đám cưới 349 ảnh, ảnh khách gửi giả lập bằng cách dựng lại từ RAW với màu khác ([spike](../../spikes/find-by-image/)). Máy dev, Python:

- Ảnh đúng nằm trong 16 ứng viên đầu ở 9/11 kiểu; ảnh cắt mạnh cần tới 64.
- Căn khớp bằng **dò lưới + ECC** (không cần SIFT, dễ viết bằng Rust) chọn đúng 874/880, SIFT 878/880.
- Với ngưỡng 0,86, 96,1% vào nhóm "chắc chắn", không tấm gần giống nào bị nhận bừa khi ảnh đúng không có trong thư viện. Chỉ từ 88 ảnh gốc của một đám cưới, nên chưa chứng minh được tỉ lệ nhầm thật.
- Bản Rust trong app dùng ngưỡng **0,90**, vì ở 0,86 một cặp tấm gần y hệt bị nhận nhầm khi ảnh đúng không có trong dự án. Ở 0,90: 84/88 chắc chắn, không nhầm.
- Ảnh chụp lại màn hình bằng máy khác xếp đúng 87/88 nhưng điểm thấp, nên vào nhóm "cần xem lại".

### Phép thử khả thi (2026-12-22)

Máy dev (i5-10300H, chỉ CPU), bản thử bằng Python. Thư viện 89 ảnh: 65 ảnh từ một buổi chụp Sony và 24 ảnh mẫu nhiều hãng; 20 ảnh có tấm khác gần giống hệt (cosine ≥ 0,95).

| Ảnh khách gửi (giả lập) | Chỉ dùng embedding, đúng ở hạng 1 | Ảnh đúng nằm trong 8 hạng đầu | Sau bước căn khớp |
|---|---|---|---|
| Nén 1280 px, chất lượng 60 | 87/89 | 89/89 | **89/89** |
| Nén 720 px, chất lượng 40 | 85/89 | 89/89 | **89/89** |
| Đổi màu, nén 1280 px | 85/89 | 89/89 | **89/89** |
| Đổi màu, cắt còn 80% mỗi cạnh, nén 960 px | 73/89 | 89/89 | **89/89** |
| Đổi màu, chụp màn hình điện thoại | 82/89 | 89/89 | **89/89** |

Thời gian trung vị 0,75–0,97 giây mỗi ảnh khi chạy 4 ảnh cùng lúc.

**Cách làm đã thử:** cắt bỏ viền phẳng → lấy 8 ảnh có embedding gần nhất → tìm điểm đặc trưng SIFT (800 điểm, cạnh dài 720 px) và căn khớp bằng phép dời, xoay, co giãn (RANSAC, 3 px) → chuẩn hoá tương phản cục bộ (σ 5 px) rồi so tương quan → lấy ảnh cao nhất.

**Kết luận:** riêng embedding không đủ, vì hay nhầm giữa các ảnh gần giống nhau. Bước căn khớp là bắt buộc.

**Phép thử này dễ hơn thực tế:**
- Ảnh giả lập tạo từ chính preview trong thư viện, và chỉ đổi màu đồng đều trên cả ảnh. File studio gửi khách được render từ RAW bằng phần mềm khác.
- Thư viện chỉ có 89 ảnh. Job 3.000 ảnh sẽ cần lấy nhiều hơn 8 ứng viên.
- Chưa thử trường hợp ảnh **không** có trong thư viện, nên chưa có ngưỡng cho nhóm "không thấy".
- Đo bằng CLIP, model đã được thay bằng MobileNetV3 (2026-12-24); số đo mới ở mục trên.

**Rủi ro:** app không dùng OpenCV ([ADR-06](./01-architecture.md#adr-06--vai-trò-của-libraw-libvips-opencv)), nên bước căn khớp phải viết bằng Rust. Phần lớn ảnh khách gửi chỉ bị co giãn và cắt, có thể đủ với cách đơn giản hơn SIFT.

**Tiêu chí xong:** trên ít nhất một job ≥ 3.000 ảnh với ≥ 100 ảnh Zalo thật: đúng ≥ 98%, không có ảnh sai nào nằm trong nhóm "chắc chắn".

## 4. Ghép nhiều máy chụp

**Vấn đề:** đám cưới thường có 2–3 người chụp, đồng hồ các máy lệch nhau và màu mỗi hãng một khác. Lệch giờ làm ảnh và cảnh của các máy xếp sai thứ tự. Nó không trộn cảnh, vì Smart Normalize chia cảnh riêng từng máy ([05 §5.1](./05-pipeline-spec.md#5-smart-normalize)); đổi lại, cùng một khoảnh khắc thành hai cảnh ở hai máy, nên kéo màu cần ghép cảnh theo giờ đã khớp.

**App làm gì:**
1. *Chỉnh lệch giờ:* tìm các cặp ảnh từ hai máy chụp cùng một khoảnh khắc, suy ra độ lệch đồng hồ và hỏi người dùng xác nhận. Độ lệch lưu trong catalog theo từng thân máy, không sửa EXIF của file gốc.
2. *Kéo màu về gần nhau:* trong cùng một cụm cảnh, so tông da và vùng trung tính giữa các máy, rồi cộng phần bù EV/WB theo từng máy vào `NormalizeAdjust`.

**Đối thủ:** các trang đã đọc không nhắc tới tự chỉnh lệch giờ hay khớp màu giữa các hãng. [Hướng dẫn của Fotoowl](https://fotoowl.ai/blogs/cull-wedding-ceremony-photos-ritual-coverage) khuyên tự so bằng một khoảnh khắc chung.

**Trạng thái:** đã lưu serial thân máy (2026-12-28), gom burst, chia cảnh và tìm ảnh trùng đều tách theo thân máy. Chỉnh lệch giờ bằng tay hoặc từ hai ảnh chụp cùng lúc cũng đã có (2026-12-29, [02 W1b](./02-domain.md#w1b-khớp-giờ-các-máy)). App tự tìm cặp ảnh và kéo màu thì chưa làm.

**Đã có:** giờ chụp, hãng, dòng máy và serial, embedding.
Bộ RAW mẫu (Canon, Nikon, Sony, Fujifilm, Panasonic, OM, Pentax, Leica) đều có serial. Ảnh chỉ có JPEG thì app chưa đọc serial.
**Còn thiếu:** cách tự tìm cặp ảnh cùng khoảnh khắc, ghép cảnh giữa các máy, job thật để đo.

**Tiêu chí xong:** trên ≥ 3 job nhiều máy, độ lệch giờ còn lại ≤ 5 giây. Tiêu chí về màu đặt sau khi có số đo của Phase 4.

## 5. Soát lỗi trước khi giao

**Vấn đề:** lỗi lọt tới tay khách thường nằm ở bộ ảnh cuối, sau khi đã chỉnh màu. Kiểm lại từng ảnh trong 800 ảnh thì lâu và dễ sót.

**Trạng thái:** bản đầu đã làm 2026-12-27 với ba phép kiểm (màn Soát lỗi, [02 W6c](./02-domain.md#w6c-soát-lỗi-trước-khi-giao)); số đo ở cuối mục.

**App làm gì:** quét bộ ảnh đã chỉnh, chỉ đưa ra ảnh đáng nghi kèm lý do. Bấm vào thì mở đúng ảnh để sửa. Người dùng có thể đánh dấu "cố ý", app nhớ và không báo lại.

| Kiểm tra | Dựa vào | Đã có? |
|---|---|---|
| Nhảy sáng hoặc nhảy màu so với ảnh cùng cảnh | Dựng cùng một ảnh theo recipe của nó và theo cách chỉnh chung của cảnh | **Đã làm** |
| Nhắm mắt | Điểm mắt trong burst | Có, nhưng chỉ tin được với ảnh thuộc burst ([05 §4.3](./05-pipeline-spec.md#4-ai-culling)) |
| Hai ảnh gần trùng cùng được giao | Embedding (cosine ≥ 0,97, cách nhau ≤ 15 giây) | **Đã làm** |
| Cháy sáng trên mặt | Khung mặt, ảnh đã render | Có một phần |
| Nghiêng đường chân trời | Phát hiện đường thẳng | Chưa |
| Ảnh khách chọn bị bỏ quên | Bộ sưu tập so với bộ giao | **Đã làm** |
| Ảnh Pick thêm sau khi đã xuất | Lô xuất | Chưa làm |

**Đối thủ:** Aftershoot có cảnh báo cháy sáng trên từng ảnh khi đang chỉnh, còn nhắm mắt và trùng ảnh được kiểm ở bước lọc. Chưa thấy app nào soát bộ ảnh cuối.

**Lợi thêm cho dự án:** phép đo nhảy sáng trong cụm cũng chính là tiêu chí xong của Phase 4 (lệch EV trong cụm ≤ 0,15).

**Rủi ro:** báo sai nhiều thì người dùng sẽ bỏ qua hết. Nên bắt đầu với ít loại lỗi nhưng chắc chắn.

**Tiêu chí xong:** với lỗi cố tình cài vào bộ ảnh thật, bắt được ≥ 90% và báo sai ≤ 3% số ảnh.

**Số đo 2026-12-27** (test `planted_faults_on_project`, một job cưới thật 314 ảnh, so được 301; mỗi kiểu lỗi cài vào 108 ảnh; ngưỡng cũng được chỉnh trên chính job này nên cần đo lại trên job khác):

| Lỗi cài | Bắt được | Lỗi cài | Bắt được |
|---|---|---|---|
| sáng +0,4 EV | 87% | ấm +1500 K | 97% |
| tối −0,4 EV | 92% | lạnh −1000 K | 97% |
| sáng +0,7 EV | 88% | hồng +25 | 85% |
| tối −0,7 EV | 94% | lục −25 | 87% |
| ±0,2 EV | 0% (dưới ngưỡng) | rực +40 | 71% |
| | | tắt phần cân của ảnh | 77% |

- Báo sai: không ảnh nào chưa chỉnh riêng bị báo. 16 ảnh bị báo khi chưa cài lỗi đều có chỉnh riêng khác cảnh; có phải cố ý hay không thì chỉ người chụp biết.
- **Chưa đạt 90% ở mọi kiểu.** Phần sót của lỗi sáng tối chủ yếu là ảnh có da vốn lệch cảnh, mà lỗi cài lại làm da khớp cảnh, nên app coi là sửa đúng. "Rực" và "tắt phần cân" sót ở ảnh mà thay đổi đó gần như không thấy được.
- Không bắt được ảnh mà chính bộ cân tính sai; màn Cảnh báo việc đó bằng độ tin.
- Trên máy dev (i5-10300H), soát cả job mất dưới 1 giây.

## 6. Bảng nghi lễ Việt

**Vấn đề:** sau khi lọc còn vài trăm ảnh, khó biết phần nào đang thiếu cho tới khi khách hỏi.

**App làm gì:** mỗi cụm cảnh được gợi ý một phần của đám cưới, người dùng sửa lại nếu sai. App đếm số ảnh Pick theo phần và báo phần còn ít ảnh, vd. "Lễ gia tiên nhà trai: 3 ảnh".

**Tên phần lấy theo bộ section mẫu của [Framory §2.5](../references/framory-design.md#25-ảnh--section)** (Nhà gái: Lễ gia tiên, Vu quy, Tiệc; Nhà trai: Rước dâu, Lễ gia tiên, Tiệc…). Theo thiết kế, Framory gợi ý section theo tên thư mục khi upload (§2.4), nên chỉ cần xuất ảnh vào thư mục đặt tên theo phần là hai sản phẩm nối được với nhau, chưa cần API. Danh sách phần phải sửa được, vì phong tục mỗi miền một khác.

**Đối thủ:** FilterPixel có chế độ cưới, nhưng bài giới thiệu không nhắc tới nghi thức Việt hay châu Á. Fotoowl có bài về đám cưới Ấn Độ, trong đó việc kiểm đủ nghi lễ vẫn làm bằng tay. Aftershoot lọc được theo từng người, nên "người này có bao nhiêu ảnh" không phải điểm khác biệt.

**Trạng thái:** bước 1 đã làm 2026-12-29 ([02 W3b](./02-domain.md#w3b-đặt-tên-cảnh-theo-phần-lễ)); mức tối thiểu mặc định 5 ảnh là giá trị khởi đầu, chưa có số đo. Xuất ra thư mục theo phần đã làm 2027-01-01 ([02 W6](./02-domain.md#w6-xuất-hàng-loạt)). Chưa thử đưa thư mục xuất vào Framory. Bước 2 chưa làm.

**Làm theo hai bước:**
1. *Không cần AI:* người dùng tự đặt tên cho từng cụm cảnh từ danh sách có sẵn, app đếm và cảnh báo. Bước này đã có ích ngay và tạo ra dữ liệu gắn nhãn.
2. *Có AI:* huấn luyện bộ phân loại nhỏ trên embedding và thứ tự thời gian. Chỉ dùng ảnh của người thử nghiệm đã đồng ý bằng văn bản.

**Tiêu chí xong:** bước 2 gợi ý đúng phần cho ≥ 85% cụm cảnh trên job chưa từng thấy.

## 7. Khi quay lại làm

1. **Kiểm lại đối thủ.** Aftershoot ra bản mới liên tục, bảng ở §1 có thể đã cũ.
2. **Bắt đầu với tính năng 1.** Cần một job thật ≥ 3.000 ảnh kèm ảnh khách gửi qua Zalo, để đo lại các ngưỡng ở §3 (đã đo với ảnh giả lập 2027-01-01).
3. ~~Lưu serial thân máy sớm (tính năng 2).~~ → đã làm 2026-12-28; dự án cũ tự đọc bổ sung khi mở.
4. **Đưa vào [kế hoạch](./03-planning.md)** sau khi chốt thứ tự. Kế hoạch có nguyên tắc không thêm tính năng giữa phase.

**Cần chủ dự án quyết:**
- ~~Ảnh khách chọn lưu thành gì?~~ → **bộ sưu tập** (2026-12-27).
- Có job nào chụp bằng 2 máy trở lên để thử tính năng 2 không?
- Điều khoản dùng ảnh của người thử nghiệm để huấn luyện (tính năng 4).

## 8. Đã cân nhắc

### Cầu nối với Lightroom

Giúp người dùng lọc ảnh trong app rồi quay về Lightroom chỉnh màu. Đây là cách giảm rào cản cho người chưa muốn đổi phần mềm, không phải điểm khác biệt.

- **Làm trước: ghi sao, nhãn màu và cờ ra file XMP.** Đủ cho ảnh chưa import vào Lightroom. Lightroom Classic đọc và ghi cờ qua XMP [từ bản 13.2](https://www.lightroomqueen.com/whats-new-in-lightroom-2024-02/).
- **Làm sau, nếu cần: plugin Lua.** Chỉ cần cho ảnh đã nằm trong Lightroom, vì lệnh "Read Metadata from File" [thay luôn chỉnh sửa đang có](https://help.narrative.so/en/articles/7337388-sync-metadata-safely-between-lightroom-classic-and-narrative).
- **Quyết định dựa vào closed beta:** hỏi người dùng thử "Lọc xong, bạn muốn chỉnh màu ở đâu?".
- **Lưu ý khi làm:** ghi XMP cạnh file RAW trái với bất biến 1 ở [02](./02-domain.md#domain-rules--invariants) (chỉ cho phép `.pa.json`), nên phải sửa bất biến và để người dùng tự bật. File XMP có sẵn phải được gộp thêm, không ghi đè, vì có thể chứa chỉnh sửa của Lightroom.

### Không lấy làm điểm khác biệt

| Ý tưởng | Lý do |
|---|---|
| Giao ảnh tại tiệc qua mã QR, khách quét mặt tìm ảnh | Evoto Instant đã có |
| Lọc về đúng số ảnh định trước | Aftershoot và FilterPixel đã có |
| Đếm ảnh theo từng người | Aftershoot đã có |
| Học phong cách chỉnh màu cá nhân | Aftershoot và Imagen đã làm từ lâu. Vẫn có thể cần để theo kịp ([05 §5.3](./05-pipeline-spec.md#5-smart-normalize)) |
