# Framory — Tài liệu tính năng

> Nguồn: canvas "Framory — Nghiên cứu UX & Kế hoạch thiết kế" (v0.2, 11/2026).
> Các giá trị trong `[ngoặc vuông]` là giữ chỗ, chưa chốt.

## 1. Tổng quan

Framory là nền tảng lưu trữ ảnh và website kể chuyện cho studio/photographer cưới. Studio lưu ảnh theo từng khách hàng, giao ảnh qua cloud mang thương hiệu riêng, rồi biến bộ ảnh thành website kể chuyện — tự dựng từ template hoặc để AI dựng (trả phí), sau đó vẫn tuỳ chỉnh được.

- Thị trường: Việt Nam + quốc tế song song (VI/EN, VND/USD).
- 1 project = 1 khách hàng (cặp đôi).
- Studio nhiều thành viên, phân quyền theo vai trò.
- Thu phí theo tháng dựa trên dung lượng + credit AI.

**Luồng giá trị chính:** Tạo project → Upload & sắp xếp album → Giao ảnh qua Web Cloud → Dựng web (template / AI) → Publish Web Front.

### Bốn hệ thống

| Hệ thống | Người dùng | Chức năng |
|---|---|---|
| **Studio** (web app) | Chủ studio, quản lý, photographer, editor, sale | Quản lý project & khách, lịch chụp, nhắc lịch, gửi link qua email, upload & sắp ảnh, editor web kéo thả block, publish, thành viên, gói & credit AI |
| **Web Cloud** (gallery giao ảnh) | Cặp đôi, người được chia sẻ link | Xem ảnh theo section, tải ảnh lẻ / section / tất cả; thương hiệu studio, mật khẩu, hạn link |
| **Web Front** (web kể chuyện) | Cặp đôi, gia đình, bạn bè | Câu chuyện cưới dạng cuộn theo chương; chỉ xem, không tương tác |
| **Admin** (nội bộ) | Quản trị, vận hành, CSKH | Studio & user, gói & thanh toán, credit AI, kiểm duyệt, giám sát storage/build/AI/email |

### Nguyên tắc kiến trúc

1. Mọi thứ của một khách nằm trong một project — không có thư viện ảnh rời ở cấp studio.
2. Website từ template và từ AI dùng chung một editor; AI chỉ là một cách khởi tạo khác.
3. Web Cloud và Web Front không có điều hướng chung với Studio; khách cuối không bao giờ thấy giao diện quản trị.

---

## 2. Studio

### 2.1 Tài khoản & onboarding
- Đăng nhập, đăng ký, quên mật khẩu.
- Onboarding: tạo studio, chọn slug studio, cài thương hiệu (logo, màu, font), mời team.

### 2.2 Dashboard
- Project gần đây, thanh dung lượng (kèm ước tính còn bao nhiêu đám cưới), credit AI, lịch chụp sắp tới, việc cần duyệt.
- Cảnh báo email gửi lỗi, dung lượng sắp hết.

### 2.3 Projects
- Danh sách project, lọc theo trạng thái, ngày cưới, người phụ trách.
- Trạng thái project: đang sửa → chờ duyệt → đã giao.
- Các tab của project: **Khách & lịch chụp · Ảnh & section · Web Cloud · Website · Email đã gửi · Hoạt động**.

### 2.4 Upload
- Upload hàng loạt, kéo cả thư mục, chạy nền.
- Mất mạng: tạm dừng, tự tiếp tục khi có mạng lại, báo số ảnh còn lại.
- Thư mục có tên trùng section mẫu → gợi ý đưa vào section đó (vd. "Gia tien" → Lễ gia tiên).
- Hiển thị rõ "đã lưu an toàn".

### 2.5 Ảnh & section
**Cấu trúc dữ liệu**
- Project (mật khẩu project, tuỳ chọn)
  - Section cấp 1 (cha), vd. *Nhà gái* — có link chia sẻ + mật khẩu riêng (tuỳ chọn)
    - Section cấp 2 (con), vd. *Lễ gia tiên nhà gái* — không có link/mật khẩu riêng
  - Ảnh — thuộc đúng 1 section
- Thuộc tính section: tên, thứ tự, ảnh bìa, mô tả ngắn, ngày, địa điểm, ẩn/hiện.

**Bộ section mẫu** (studio sửa & lưu thành bộ riêng)

| Section | Section con |
|---|---|
| Pre-wedding | Studio · Ngoại cảnh |
| Nhà gái | Lễ gia tiên · Vu quy · Tiệc nhà gái |
| Nhà trai | Rước dâu · Lễ gia tiên · Tiệc nhà trai |
| Lễ đường (tuỳ chọn) | Nhà thờ · Chùa |
| Nhà hàng | Đón khách · Nghi thức · Tiệc |
| Chân dung (gợi ý khoá riêng) | Cô dâu chú rể · Gia đình |
| Khoảnh khắc | Hậu trường · Chi tiết |
| Bộ quốc tế (EN) | Getting ready · Ceremony · Portraits · Family · Reception |

**Quy tắc**
- Lồng tối đa 2 cấp. Chuyển ảnh = di chuyển, không sao chép.
- Section cha vẫn chứa ảnh trực tiếp → hiện thành nhóm "Ảnh chung" trước các section con.
- Xoá section phải chọn: chuyển ảnh sang section khác hoặc xoá luôn ảnh.
- Ẩn section cha thì ẩn cả section con; ảnh trong section ẩn vẫn tính dung lượng.
- Không có ảnh bìa → lấy ảnh đầu tiên; section rỗng không hiện cho khách.
- Thứ tự section và ảnh kéo thả được; khách thấy đúng thứ tự studio sắp.

**Giao diện tab**
- Cây section bên trái: thêm, đổi tên, kéo để sắp xếp hoặc lồng vào cấp 2.
- Lưới ảnh bên phải: chọn nhiều, phím tắt, kéo sang section khác, đặt ảnh bìa.
- Bảng thuộc tính; mật khẩu và link chia sẻ chỉ hiện khi chọn section cha.
- "Xem như khách": preview Web Cloud đúng trạng thái khoá/ẩn.

### 2.6 Cài chia sẻ Web Cloud
- Mật khẩu project, mật khẩu section cha, ẩn/hiện, hạn link, quyền tải.
- Nút "Tạo ngẫu nhiên dễ đọc" và "Sao chép kèm link" (để gửi Zalo).
- Thu hồi / tạo lại link section.
- Sao chép link, mã QR.

### 2.7 Website (Web Front)
**Luồng B — từ template (miễn phí trong gói):** mở tab Website → chọn template → ảnh tự đổ theo section vào các chương → kéo thả block, chỉnh chữ/ảnh/kiểu chữ → preview desktop/mobile → lưu nháp → publish & chia sẻ.

**Luồng C — bằng AI (trả bằng credit):** chọn project & section → viết prompt (phong cách, cảm xúc, câu chuyện) → xem chi phí credit (thiếu → mua thêm / nâng gói không rời trang) → AI dựng, hiện tiến trình → so sánh 2–3 phương án → mở trong editor của luồng B → publish.

- Cây section (tên, mô tả, ngày, địa điểm, ảnh bìa) là context cho template và prompt AI; chương web không bắt buộc trùng section.
- Phân biệt bản nháp và bản đang hiển thị khi có thay đổi chưa publish.
- AI thất bại → hoàn credit tự động, nói rõ lý do, cho thử lại.

### 2.8 Khách hàng, lịch chụp & email
**Dữ liệu project**
- Thông tin khách: tên cô dâu, chú rể · email chính, email phụ · số điện thoại · ngôn ngữ email VI/EN · ghi chú nội bộ.
- Lịch chụp (nhiều lịch / project): tên, ngày giờ, địa điểm + link bản đồ, người phụ trách, lời dặn, trạng thái (sắp tới / đã chụp / huỷ), bật/tắt nhắc.
- Email đã gửi: loại, người nhận, thời điểm, trạng thái đã gửi / lỗi, nút gửi lại.

**Chỉ 2 loại email trong MVP**
1. **Nhắc lịch chụp (tự động):** mặc định trước `[3]` ngày lúc `[9:00]` giờ địa phương; đổi trong cài đặt chung hoặc từng lịch; tắt được. Nội dung: tên lịch, ngày giờ, địa điểm + bản đồ, lời dặn, liên hệ studio.
2. **Gửi ảnh (bấm gửi):** chỉ gửi link, không đính kèm. Chọn link: toàn bộ ảnh (Web Cloud), một section cha, hoặc web kể chuyện; tuỳ chọn kèm mật khẩu; thêm được người nhận khác.

**Mẫu email**
- 2 mẫu × 2 ngôn ngữ (VI/EN), viết sẵn.
- Chỉ sửa tiêu đề + nội dung; logo, màu lấy từ thương hiệu studio. Không có trình kéo thả email.
- Biến chèn: `{Tên khách}` `{Tên lịch}` `{Ngày giờ}` `{Địa điểm}` `{Link}` `{Mật khẩu}` `{Tên studio}`.
- Xem trước bằng dữ liệu thật · Gửi thử cho tôi · Khôi phục mặc định.

**Quy tắc gửi**
- Gửi từ địa chỉ no-reply của Framory, tên hiển thị là tên studio; reply về email studio.
- Đổi ngày giờ lịch → mốc nhắc tự tính lại; mốc đã qua thì hỏi "Gửi nhắc ngay?".
- Lịch đã chụp / đã huỷ → không nhắc.
- Khách chưa có email → cảnh báo trong project, không gửi.
- Email lỗi / bị trả về → báo trong project và Dashboard, gửi lại một chạm.
- Mọi email có nút "Sao chép nội dung + link" để dán Zalo.
- Giới hạn số email mỗi ngày theo gói (chống spam).

**Không làm trong MVP:** chuỗi email nhiều bước, Zalo ZNS/OA, SMS, theo dõi mở thư, gắn email riêng (Gmail/SMTP), email marketing, hợp đồng, thanh toán.

### 2.9 Thành viên & phân quyền
Mời thành viên, gán vai trò, thu hồi quyền một chạm (mất quyền ngay, project vẫn còn).

| Quyền | Chủ studio | Quản lý | Photographer | Editor | Sale |
|---|:-:|:-:|:-:|:-:|:-:|
| Tạo project, thông tin khách | ● | ● | ◐ được giao | ◐ được giao | ● |
| Lịch chụp, gửi email cho khách | ● | ● | ◐ được giao | ○ | ● |
| Upload, sắp album, dựng web nháp | ● | ● | ● | ● | ○ |
| Publish web, gửi link cho khách | ● | ● | ◐ cần duyệt | ◐ cần duyệt | ● |
| Dùng credit AI | ● | ● | ◐ trong hạn mức | ◐ trong hạn mức | ○ |
| Thành viên, thương hiệu, mẫu email | ● | ● | ○ | ○ | ○ |
| Gói, thanh toán, mua credit | ● | ○ | ○ | ○ | ○ |

● được · ◐ có điều kiện · ○ không

### 2.10 Thương hiệu, gói & cài đặt
- Thương hiệu: logo, màu, font, domain.
- Gói & thanh toán: dung lượng, credit AI, hoá đơn; VND (ví điện tử, chuyển khoản, hoá đơn VAT) và USD (thẻ quốc tế).
- Trình dọn dung lượng: sắp theo dung lượng, ngày giao; lưu trữ / xuất / xoá hàng loạt.
- Cài đặt cá nhân, thông báo, ngôn ngữ VI/EN.
- Xuất toàn bộ dữ liệu bất cứ lúc nào.

---

## 3. Web Cloud (phía khách, mobile-first)

**Màn hình**
1. Màn chào + mật khẩu project: ảnh bìa, tên cặp đôi, ngày cưới, thương hiệu studio.
2. Danh sách section: số phần, số ảnh; section khoá hiện ảnh bìa mờ + nhãn "Khoá riêng".
3. Section → chip section con (Tất cả · Ảnh chung · các section con) → lưới ảnh; nút tải cả phần.
4. Mở khoá section có mật khẩu riêng.
5. Xem toàn màn hình, vuốt ảnh.
6. Tải xuống: ảnh lẻ · section · tất cả (zip).
7. Trạng thái: link hết hạn, đang chuẩn bị file tải, lỗi, project đang lưu trữ.

**Quy tắc mật khẩu**
- Mật khẩu project chặn cửa vào cả gallery; thiết bị được ghi nhớ `[SỐ NGÀY]`.
- Mật khẩu section đặt ở section cấp 1; section con dùng chung khoá của cha.
- Bật cả hai mức: nhập mật khẩu project trước, mật khẩu section khi mở section đó.
- Link section cha mở đúng section đó (ảnh chung + section con), không thấy phần khác; hỏi mật khẩu section nếu có, không thì mật khẩu project (nếu bật).
- Studio đổi mật khẩu → mọi thiết bị phải nhập lại.
- Nhập sai `[5]` lần → tạm khoá `[15]` phút.
- Phiên mở khoá giới hạn theo đường dẫn của từng cặp đôi (cookie Path hoặc token), không dùng chung cả subdomain.

**Tải xuống**
- Khách tải **ảnh gốc** (đã chốt 08/11).
- "Tải tất cả" chỉ gồm section đã mở khoá; trước khi tải hiện bảng tóm tắt phần sẽ tải / phần đang khoá, có ô nhập mật khẩu tại chỗ để tải kèm hoặc bỏ qua.
- Zip lớn chuẩn bị nền, hiện link tải khi xong.

**Yêu cầu UX** (persona người thân lớn tuổi)
- Không bắt đăng ký tài khoản; link + mật khẩu là đủ.
- Chạy tốt trong trình duyệt của Zalo, Messenger.
- Chữ ≥ 16px, vùng bấm ≥ 44px, không popup; nút "Lưu ảnh này" lưu thẳng vào thư viện ảnh.
- Báo lỗi mật khẩu bằng lời rõ ràng.

---

## 4. Web Front (site tĩnh, chỉ xem)

- Hero: ảnh bìa, tên cặp đôi, ngày cưới.
- Các chương (scene) kể chuyện, cuộn dọc.
- Thư viện khối: full-bleed, đôi, lưới, ảnh + lời dẫn.
- Kết: lời cảm ơn, thương hiệu studio.
- Trang không tồn tại, web đã ẩn.
- Không form, không bình luận, không đăng nhập.
- MVP: 3–5 template responsive. Sau MVP: hiệu ứng cuộn nâng cao, nhạc nền.
- Mặc định `noindex`; studio bật index làm portfolio khi cặp đôi đồng ý.
- Không tính vào hạn mức ảnh gốc, không tự gỡ khi hạ gói.

---

## 5. Domain & địa chỉ

**Cấu trúc (đã chốt phương án B — 08/11):** mỗi studio một subdomain, mỗi cặp đôi một đường dẫn.

| Thành phần | Địa chỉ |
|---|---|
| Web Front (Free) | `minhanh-studio-k7q2x9.[domain]/ha-nam` |
| Web Front (gói trả phí) | `minhanh-studio.[domain]/ha-nam` |
| Web Front (domain riêng, gói Studio) | `gallery.minhanhstudio.vn/ha-nam` |
| Web Cloud | `…/ha-nam/anh` |
| Link section cha | `…/ha-nam/anh/s/k7Qx2p` (mã ngẫu nhiên) |
| Trang gốc studio | `minhanh-studio.[domain]` — web profile, sau MVP |

- Tách `[DOMAIN APP]` (Studio, Admin, đăng nhập, thanh toán) và `*.[DOMAIN NỘI DUNG]` (Web Front, Web Cloud); đăng ký domain nội dung vào Public Suffix List.
- **Hash (gói Free, đã chốt):** 6 ký tự chữ thường + số, bỏ ký tự dễ nhầm (0/o, 1/l), dạng `{tên-studio}-{hash}`; tạo một lần khi đăng ký, gắn với studio; là khoá tra cứu — đổi tên vẫn giữ hash.
- **Slug studio:** duy nhất toàn hệ thống, a–z 0–9 và `-`, 3–30 ký tự; cấm `www, app, admin, api, mail, login, support, framory…`.
- **Slug cặp đôi:** duy nhất trong studio; tự bỏ dấu ("Hà & Nam" → `ha-nam`), trùng thì gợi ý thêm năm; từ dành riêng: `anh, s, api, assets…`.
- Đổi slug → chuyển hướng 301 lâu dài; tên cũ không cấp lại trong `[N]` tháng. Đổi tên studio cho mọi gói, giới hạn `[1 lần / 30 ngày]`.
- Ô nhập slug hiện địa chỉ xem trước, báo trùng tức thì.
- Chống dò đường dẫn: giới hạn tần suất, mọi trang không tồn tại trả về giống nhau.
- **Hạ tầng:** DNS wildcard có proxy → Cloudflare Worker điều phối (hostname → studio, đoạn đường dẫn đầu → cặp đôi, tra KV ra site); Universal SSL; domain riêng qua Cloudflare for SaaS; HTTPS bắt buộc, HSTS.
- **Khi hạ gói:** domain riêng ngắt khi hết kỳ, giữ redirect `[30]` ngày; địa chỉ không hash 301 sang địa chỉ có hash; báo trước danh sách link thay đổi.

---

## 6. Gói, credit AI & dung lượng

### 6.1 Gói (giả thuyết, chờ kiểm chứng)

| | Free | Pro | Studio (trọng tâm) | Studio Plus |
|---|---|---|---|---|
| Giá | 0đ | ~$15 · `[199–299k]` | ~$39 · `[599–799k]` | ~$79 · `[1,2–1,6tr]` |
| Dung lượng | 5 GB | 200 GB (~30 đám) | 1 TB (~160 đám) | 3 TB |
| Thành viên | 1 | Chủ + 1 | 5 + phân quyền | 15 |
| Web publish | 1 | Không giới hạn | Không giới hạn | Không giới hạn |
| Hash / nhãn Framory | Có | Bỏ | Bỏ | Bỏ |
| Domain riêng | ○ | ○ | ● | ● |
| Tuỳ chỉnh mẫu email | ○ | ● | ● | ● |
| Credit AI / tháng | 1 lần thử | `[20]` | `[60]` | `[150]` |

- Mọi gói có: section, mật khẩu, link section, tải ảnh gốc, template + editor, lịch chụp, nhắc lịch, gửi link email.
- Nguyên tắc: không khoá sau paywall những gì ảnh hưởng tới khách cuối và quyền riêng tư; paywall ở thương hiệu, quy mô team và AI.
- Add-on: thêm dung lượng theo khối `[500 GB]`; "Lưu trữ dài hạn" cho project cũ; trả năm giảm ~20%.
- Giá VND đặt theo sức mua, không quy đổi tỷ giá.

### 6.2 Credit AI
- 1 lần dựng web = `[10]` credit, trả 2–3 phương án; dựng lại một chương = `[2]` credit.
- AI lỗi → hoàn credit tự động.
- Credit theo gói làm mới mỗi tháng; credit mua thêm dùng trong `[12]` tháng; gói mua thêm `[20 / 50 / 100]`.
- Luôn hiện số credit trước khi bấm dựng.

### 6.3 Vòng đời dung lượng (không bao giờ xoá âm thầm)
1. **Bình thường:** dưới 80%.
2. **Cảnh báo:** 80% và 95% — banner + email, gợi ý dọn hoặc nâng gói.
3. **Vượt hạn mức:** chặn upload mới; mọi link đang giao vẫn chạy; ân hạn `[30]` ngày.
4. **Lưu trữ:** project do studio chọn (mặc định cũ nhất) chuyển sang lưu trữ; Web Front vẫn online; Web Cloud hiện trang "Studio đang lưu trữ bộ ảnh này".
5. **Xoá ảnh gốc:** chỉ sau `[90]` ngày lưu trữ, ≥ 3 lần báo trước, đã mở xuất dữ liệu.

- Hạ gói có hiệu lực cuối kỳ; trước khi xác nhận mở Trình dọn dung lượng, hiện hậu quả cụ thể theo từng project.
- Thanh toán lỗi: thử thu lại trong `[7]` ngày, giữ nguyên dịch vụ; sau đó xử lý như vượt hạn mức với gói Free.
- Lưu trữ: Cloudflare R2 (~$0,015/GB-tháng, không phí băng thông ra); lớp Infrequent Access cho lưu trữ dài hạn.

---

## 7. Admin

- Tổng quan: user, storage, build, doanh thu, chi phí AI.
- Studios & users: tìm kiếm toàn cục (studio, email, domain, project), hồ sơ studio một màn (gói, dung lượng, credit, lịch sử), khoá, xem dưới quyền studio có ghi log.
- Gói & thanh toán VND/USD, giao dịch, hoàn tiền.
- Credit AI: cấp, hoàn, lịch sử dùng.
- Giám sát: hàng đợi upload, build, job AI, email gửi lỗi / bị trả về, hạn mức gửi; chặn studio spam.
- Danh sách studio vượt hạn mức, gia hạn ân hạn thủ công.
- Audit log, cài đặt hệ thống.
- Sau MVP: kiểm duyệt (báo cáo vi phạm, gỡ web), quản lý template hệ thống.

---

## 8. Phạm vi MVP

| Hệ thống | MVP | Sau MVP |
|---|---|---|
| Studio (~27 màn) | Đăng nhập/đăng ký, onboarding, dashboard, project, khách & lịch chụp, gửi link email, lịch sử email, mẫu email, ảnh & section, bộ section mẫu, cài chia sẻ, chọn template, editor web, AI, thành viên, gói & thanh toán | Luồng gửi duyệt / phê duyệt, thống kê xem/tải, domain riêng, template riêng của studio, nhiều thương hiệu |
| Web Cloud (~7 màn) | Toàn bộ | — |
| Web Front | 3–5 template, thư viện khối, trang lỗi | Hiệu ứng cuộn nâng cao, nhạc nền, trang profile studio |
| Admin (~10 màn) | Tổng quan, studios & users, gói/credit, giám sát job, audit log, email | Kiểm duyệt, template hệ thống |

Ngoài MVP: AI phía ảnh (culling, tìm ảnh), proofing (khách chọn ảnh/bình luận), website portfolio studio.

**Thứ tự thiết kế:** Web Cloud + upload → editor website + template → luồng AI → Admin.

Mỗi màn gồm các trạng thái: trống · đang tải · lỗi · desktop & mobile.

---

## 9. Chỉ số thành công

- < 15 phút từ tạo project đến gửi link Web Cloud (500 ảnh, không tính upload).
- ≥ 85% hoàn thành nhiệm vụ trong usability test; SUS ≥ 75 cho Studio ở vòng 2.
- ≥ 60% project có web được publish.
- `[MỤC TIÊU]` tỉ lệ studio dùng AI ít nhất 1 lần/tháng.
- ≥ 95% khách tải ảnh thành công trên mobile.

---

## 10. Quyết định

### Đã chốt
- Tên sản phẩm: Framory; editor kéo thả block.
- Khách tải ảnh gốc.
- Subdomain phương án B: `studio.[domain]/cap-doi`.
- Domain riêng chỉ khi mua gói; gói Free có hash `{tên-studio}-{hash}`.
- Trang gốc studio = web profile, sau MVP.
- Link chia sẻ chỉ ở section cha; "Tải tất cả" chỉ gồm section đã mở khoá; section cha chứa ảnh chung; cây section là context khi dựng web.
- Thu phí theo tháng dựa trên dung lượng + credit AI.

### Còn mở
- Số ngày ân hạn / lưu trữ trước khi xoá; có tính phí vượt thay vì chặn upload; lưu trữ có miễn phí; dung lượng tính cả bản tối ưu web?
- 3 hay 4 gói; Free giới hạn theo dung lượng hay số project; credit có cộng dồn; gói nào bỏ hash / gắn domain riêng.
- Đổi tên studio: miễn phí có giới hạn hay chỉ gói trả phí.
- Tên domain nội dung; Web Cloud đặt dưới `/ha-nam/anh` được không.
- Mốc nhắc thêm 1 ngày trước; email "Xác nhận lịch chụp"; vai trò nào được gửi email.
- Video (highlight film) có trong MVP không.
- Cổng thanh toán VN (MoMo, VNPay, chuyển khoản) và quốc tế; hoá đơn VAT.
- Studio chỉ cần web responsive hay app riêng.
- AI có viết lời dẫn không, ngôn ngữ nào.
- Khách cuối cần đăng nhập để xem lại sau nhiều năm không.
- Ngôn ngữ Web Front: chọn theo từng web hay một web nhiều ngôn ngữ.
