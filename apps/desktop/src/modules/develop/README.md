# modules/develop

Module Develop (chỉnh màu không phá huỷ real-time, Phase 1): tải ảnh làm việc `RGBA16F` từ `FrameServer` (ADR-09), render qua `@photo-auto/gl-pipeline` (WebGL2 + LUT 65³ nướng trên GPU), cung cấp thanh trượt Ánh sáng và Màu sắc, nút Tự động (`A`), lấy màu trắng (`I`), Đường cong sáng tối, Từng màu (HSL 8 kênh), màu riêng cho vùng tối và vùng sáng, bộ màu `.cube`, cắt & xoay (`R`), xoá vật thể (`Q`), bóp eo (`W`), chỉnh nhiều ảnh một lượt, so sánh Trước/Sau (`\`), hoàn tác (`Ctrl+Z`) và lưu lịch sử vào `pa-catalog`.

## Bố cục

Theo các app chỉnh ảnh chuyên nghiệp: Toolbar trên cùng; panel trái (Preset, Lịch sử, Sao chép/Dán); vùng ảnh ở giữa với thanh Trước/Sau và zoom; panel phải; filmstrip dưới cùng là nơi duy nhất để chuyển ảnh và chọn nhóm ảnh.

Panel phải xếp theo thứ tự hay dùng:

1. Luôn hiện ở trên: Histogram, thông số chụp và hàng nút **Cắt**, **Xoá vật**, **Bóp eo**, **Từng vùng**. Bấm nút nào thì mục của công cụ đó hiện ra ngay bên dưới, xong thì mất.
2. **Ánh sáng** (nút Tự động), **Màu sắc** (nút Lấy màu trắng), **Da**, **Hiệu ứng** (Độ trong, Khử nhiễu, Viền ảnh, Hạt phim), **Cân theo cảnh**.
3. Thu gọn sẵn: **Đường cong sáng tối** (Tone Curve: chung, đỏ, lục, lam, thanh trượt), **Từng màu** (HSL), **Màu vùng tối, vùng sáng** (Color Grading), **Bộ màu có sẵn** (LUT `.cube`).

Mục nào đang mở hay đóng được nhớ trên máy (localStorage `pa.develop.sections.v1`). Rê chuột vào tên thanh trượt để xem nó làm gì.

Phím tắt: `A` Tự động, `I` lấy màu trắng, `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` bật/tắt thanh quét Trước/Sau, `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`, `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+A` chọn mọi ảnh ở filmstrip, `Ctrl+Shift+S` áp cho nhóm, `Ctrl+Shift+A` Chỉnh cùng lúc, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` mở hộp thoại Xuất, `Tab` ẩn/hiện hai panel, `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` bỏ nhóm ảnh rồi về màn đã mở nó (Thư viện hoặc Cảnh), `R` mở công cụ Cắt & Xoay, `Q` mở công cụ Xoá vật thể. Zoom: `Ctrl` + lăn chuột quanh con trỏ (12,5–800%).

Công cụ Cắt & Xoay: kéo cạnh/góc để đổi khung (`Shift` giữ tỉ lệ đang có, `Alt` đối xứng quanh tâm), kéo trong khung để di chuyển, kéo ngoài khung để căn thẳng (`Shift` bắt theo độ nguyên), nhấp đúp trong khung hoặc `Enter`/`R` để xong, `Esc` huỷ, `X` đảo dọc/ngang, `O` đổi lưới (1/3, tỉ lệ vàng, lưới, đường chéo), mũi tên dịch khung (`Shift` ×10). Khung luôn nằm trong ảnh khi xoay; vùng cắt lưu trong `recipe.crop` và áp khi xuất (`pa-render/src/crop.rs`).

## Xem ảnh

- **Chuyển ảnh:** JPEG của máy lên trước sau vài chục ms và chỉnh được ngay, rồi đổi êm sang ảnh giải mã từ RAW. Ảnh kề được tải sẵn; lướt nhanh thì chưa giải mã RAW cho tới khi dừng.
- **Mức phóng và chỗ đang xem** giữ nguyên khi chuyển ảnh, để so độ nét của hai tấm liền nhau. "100%" tính theo ảnh làm việc (nửa cỡ RAW).
- **Nền phơi sáng** của ảnh hiện cạnh nhãn "Tông". Ảnh chỉ có JPEG ghi "Chỉnh trên JPEG"; ảnh của engine cũ ghi "Nền màu cũ" (xem [`engine`](../engine/README.md)). Dán chỉnh sửa giữ engine của ảnh đích.
- **Thanh trượt:** kéo, gõ số, hoặc nhấp đúp để đặt lại (`core/ui` `SliderRow`). Thả chuột là nhả focus, nên mũi tên sau đó chuyển ảnh.

Đo trên bản release, máy dev (i5-10300H, Intel UHD, cửa sổ 1400×844): RAW 24 MP mở lần đầu ~1 s; bấm qua 8 ảnh chưa có cache và kéo Phơi sáng đều không có khung hình nào quá 17 ms; giữ phím → lướt 51 ảnh trong 4 s, khung trễ nhất 50 ms.

## Chỉnh nhiều ảnh một lượt

- **Chọn nhóm** ở filmstrip: `Ctrl` + bấm để thêm hoặc bớt, `Shift` + bấm để chọn một dải, **Chọn cả cảnh** hoặc `Ctrl+A`. Nhóm luôn có ảnh đang mở; `←` `→` chỉ đi trong nhóm. Bấm ảnh ngoài nhóm hoặc `Esc` thì bỏ nhóm.
- **Áp cho n ảnh còn lại** mang chỉnh sửa của ảnh đang mở sang cả nhóm. **Mang theo n phần** mở bảng chọn phần (phơi sáng, màu, khung cắt…), dùng chung với nút Dán ở đây và ở Thư viện. Dán mà còn phần chưa được mang theo thì có báo.
- **Chỉnh cùng lúc:** kéo thanh trượt nào, chọn preset nào thì cả nhóm đổi theo. Phơi sáng, Nhiệt độ và Ngả màu đổi thêm cùng một lượng, các thanh khác về cùng một số. Đầu panel phải luôn nhắc đang chỉnh mấy ảnh. Cắt, Xoá vật, Bóp eo, Từng vùng và mức da từng người vẫn chỉ đổi ảnh đang mở.
- **Hoàn tác:** một lần `Ctrl+Z` trả lại mọi ảnh mà thao tác đó đã đổi, kể cả một lượt áp, và báo có mấy ảnh khác vừa đổi. Lượt áp còn hoàn tác được ở thẻ kết quả (module [`batch-edit`](../batch-edit/README.md)).
- Ô ở filmstrip hiện đúng chỉnh sửa của từng ảnh, kể cả chỉnh sửa chưa lưu (module [`edited-photo`](../edited-photo/README.md)).

Ảnh đi cùng ảnh đang mở nằm trong store (`companions`): chúng chung dòng Hoàn tác và được tự lưu cùng lúc. Quy tắc mang chỉnh sửa và số đo ở [05 §3.1](../../../../../docs/design/05-pipeline-spec.md#31-mang-chỉnh-sửa-sang-ảnh-khác).

## Preset

- Mỗi preset là một ô ảnh nhỏ của **chính ảnh đang mở**, cắt cho vừa ô. **Rê chuột** để xem thử trên ảnh lớn, **bấm** để áp; hoàn tác được. Ô có viền sáng là preset đang dùng, kể cả sau khi chuyển ảnh, hoàn tác, giảm độ đậm hay chỉnh thêm vài thanh; bấm lại ô đó thì về đúng preset.
- **Độ đậm** (0–100%) ở đầu mục giảm bớt preset đang dùng khi màu hơi gắt: mọi số của preset nhân với mức đó, 0% là như ô Gốc. Thanh nào người dùng đã tự chỉnh sau khi áp thì giữ nguyên. Tên preset và độ đậm nằm ở `recipe.preset_ref`, nên đi theo ảnh và theo sao chép/dán ([05 §3](../../../../../docs/design/05-pipeline-spec.md#3-editrecipe--schema)).
- Thanh Độ đậm dính lại khi cuộn. Chưa có preset nào để giảm thì nó mờ đi chứ không biến mất, để lúc áp các ô không xê dịch dưới con trỏ.
- Chỉ xem thử khi con trỏ đã chậm lại trên ô, và bỏ qua ô mà tay lệch xuống lúc thả thanh Độ đậm: đưa chuột từ ô vừa bấm lên thanh thì ảnh lớn không nháy.
- Preset của người dùng đứng trước, dưới là preset **có sẵn** (`builtin_looks` ở `crates/pa-color/src/looks.rs`, Thư viện cũng áp được hàng loạt). Ô **Gốc** bỏ màu của preset. Preset có sẵn không đụng tới phơi sáng và cân bằng trắng.
- Các ô vẽ trên GPU của vùng xem (`GlColorPipeline.renderThumbnail`), từng ô một, chỉ những ô đang nhìn thấy. Ảnh đứng yên 200 ms mới vẽ lại; kéo thanh trượt mà preset quản thì không phải vẽ lại.
- Nút xoá (chỉ ở preset của người dùng) phải bấm hai lần, vì xoá không hoàn tác được.
- **Nhập `.xmp` của Lightroom:** báo số preset mới, số preset cũ được cập nhật, file không phải preset, và những phần app chưa làm được kèm số preset có phần đó. Preset đọc thiếu cũng ghi tên phần thiếu ở lời giải thích khi rê chuột. Nhập lại một thư mục thì preset cũ được thay số tại chỗ ([05 §3](../../../../../docs/design/05-pipeline-spec.md#3-editrecipe--schema)).

## Màu vùng tối, vùng sáng

- Bốn vòng màu: **Tối**, **Giữa**, **Sáng**, **Cả ảnh**. Kéo trong vòng để chọn màu: hướng là màu, càng xa tâm càng đậm; nhấp đúp để bỏ màu. Khoảng cách tỉ lệ với căn bậc hai của độ đậm, vì mức hay dùng là 5–30.
- Ba thanh bên dưới (Màu, Đậm nhạt, Độ sáng) chỉnh tiếp vòng đang chọn. **Pha trộn** và **Cân bằng** mờ đi khi chưa vùng nào đổi màu, vì lúc đó chúng không có tác dụng.
- Các số cùng nghĩa với Color Grading của Lightroom. Công thức và sai số ở [05 §2.3](../../../../../docs/design/05-pipeline-spec.md#23-màu-theo-vùng-sáng-tối). Mọi số ở mặc định thì recipe không có trường `grade`.

## Tự động và Lấy màu trắng

- **Tự động** (`A`) đặt Phơi sáng, Vùng sáng, Vùng tối, Điểm trắng, Điểm đen theo độ sáng của ảnh; không đụng tới Tương phản và màu. Ảnh đã ổn thì gần như giữ nguyên, ảnh tối được nâng tối đa 1,75 EV, ảnh sáng hạ tối đa 0,7 EV. Hoàn tác được như mọi chỉnh sửa.
- **Lấy màu trắng** (`I`): bấm vào chỗ phải là trắng hoặc xám (váy cưới, áo sơ mi). Nhiệt độ và Ngả màu được đặt để chỗ đó hết ám màu. Chỗ quá tối hoặc cháy sáng thì báo lý do và không đổi gì. `Esc` hoặc `I` để thôi.
- Cả hai chỉ tính ra giá trị cho các thanh trượt có sẵn, pipeline màu không đổi nên ảnh cũ giữ nguyên màu. Cách tính ở `packages/gl-pipeline/src/auto.ts` và `neutralOffsets` trong `math.ts`.

## Làm mịn da

- Mục **Da** có hai thanh: **Làm mịn** (vết thâm, loang sáng tối, bớt lỗ chân lông) và **Đều màu** (mảng đỏ, vàng). Chỉ đổi da của người có khuôn mặt trong ảnh; mắt, lông mày, môi, tóc, áo giữ nguyên.
- Vùng da tính một lần cho mỗi ảnh ở Rust (`develop_skin_map`), kết quả nằm trong cache của dự án và bản xuất dùng lại đúng file đó. Rê chuột vào mục là bắt đầu tính, nên khi kéo thường đã xong. Kéo thanh trượt chỉ vẽ lại trên GPU.
- Nút **Áp cho nhiều ảnh…** mở hộp thoại của [`skin-batch`](../skin-batch/README.md): đưa mức của ảnh này sang ảnh cùng cảnh, ảnh đã Giữ hoặc cả dự án. Khi đang chọn một người, nút là **Áp cho người này ở mọi ảnh…**: tìm người đó trong cả dự án, xem lại rồi áp cùng mức.
- **Từng người:** nút trên thanh tiêu đề của mục. Chọn người bằng ảnh đại diện hoặc bấm vào khuôn mặt trên ảnh, rồi hai thanh trượt chỉnh riêng người đó; ai chưa có mức riêng thì theo mức chung. `Esc` để thôi. Tự tắt khi sang ảnh khác.
- Lưu trong `recipe.skin`, mức riêng ở `recipe.skin.people` theo vị trí khuôn mặt. Áp preset không đụng tới; sao chép/dán chỉ mang mức chung khi người dùng chọn phần Mức da, ảnh nhận giữ mức riêng của nó.

## Xoá vật thể

- **Tô** lên vật, hoặc **khoanh** một vòng kín quanh nó; nhả chuột là xoá. Giữ `Shift` để gom nhiều nét, nhả `Shift` mới xoá. Tô tiếp vật khác được ngay trong lúc chờ.
- Lăn chuột hoặc `[` `]` đổi cỡ cọ; `Ctrl` + lăn chuột phóng to, giữ phím cách để kéo ảnh.
- Mỗi vùng có một **ghim**: bấm để chọn, rồi "Cách khác" (dựng lại kiểu khác) hoặc "Khôi phục" (`Delete`). `H` ẩn ghim; rời chuột khỏi ảnh thì ghim tự ẩn để xem kết quả.
- Rust dựng miếng vá (`develop_retouch`) và chỉ gửi các vùng thay đổi; pipeline dán chúng lên ảnh có sẵn trên GPU. Mở công cụ là nạp sẵn ảnh cỡ gốc và model (`develop_retouch_prepare`).
- Lưu trong `recipe.retouch_ops`, theo tỉ lệ ảnh chưa cắt. Là của riêng từng ảnh: preset và sao chép/dán không mang theo. "Đặt lại tất cả" thì bỏ, và hoàn tác được.

## Bóp eo

- `W`, rồi **kéo một đường** từ mép eo này sang mép eo kia; nhả chuột là thấy kết quả. Kéo hai đầu để chỉnh mép, kéo thân đường để dời. Ảnh nhiều người thì kẻ cho từng người.
- **Mức bóp** 0–100 (100 = hẹp đi 12%), ảnh đổi theo ngay khi kéo. **Tầm ảnh hưởng**: phần thân phía trên và dưới thon theo tới đâu, áp khi thả tay vì phải dựng lại nền.
- Hậu cảnh không cong: chỉ lớp người co lại, phần nền lộ ra được AI dựng. Mép áo khó phân biệt với nền thì có lời nhắc xem kỹ; không thấy người ở đường vừa kẻ thì báo và không sửa gì.
- Cùng đường đi với Xoá vật thể: `develop_retouch`, `recipe.retouch_ops` (`kind: "waist"`), không theo preset hay sao chép/dán. Đang kéo mức bóp thì mỗi lúc chỉ có một lượt tính, xong mới gửi mức mới nhất.

## Chỉnh từng vùng

- `M`, rồi thêm vùng: **Người** hoặc **Nền** (AI tìm, khoảng một giây lần đầu), **Cọ** (tự tô), **Dải chuyển** (trời, nền đất), **Vùng tròn**. Mỗi ảnh tối đa 8 vùng.
- Vùng chưa chỉnh gì được **tô đỏ** để biết nó phủ tới đâu; kéo thanh trượt đầu tiên là hết đỏ. `H` để xem lại.
- **Tô thêm / Bớt đi** sửa mọi loại vùng; giữ `Alt` để tạm đổi chiều. Lăn chuột hoặc `[` `]` đổi cỡ cọ. Dải chuyển và vùng tròn kéo bằng tay nắm, `Shift` giữ đều hoặc thẳng.
- Lưu trong `recipe.local`, theo tỉ lệ ảnh chưa cắt. Preset không mang theo; sao chép/dán chỉ mang vùng Người, Nền chưa tô cọ, khi người dùng chọn mang theo phần đó.
- Mask người tải một lần cho mỗi ảnh (`develop_person_mask`) khi recipe cần, tính lại sau khi xoá vật hay bóp eo.

## Kết quả cân theo cảnh

Ảnh đã cân ở màn Cảnh có thêm lớp `recipe.normalize`, cộng vào phần chỉnh tay `basic`:

- mục **Cân theo cảnh** cho biết ảnh đang được bù bao nhiêu, đặt được độ mạnh riêng cho ảnh này; nút "Áp phơi sáng và màu cho cả cảnh" đưa Phơi sáng, Nhiệt độ và Ngả màu chỉnh tay thành chỉnh chung của cảnh (`normalize_apply_from_photo`);
- thanh **Nhiệt độ** hiện Kelvin cuối cùng: kết quả cân cộng phần chỉnh tay. Mốc 6500 K là cân bằng trắng lúc chụp. Đặt lại thì về kết quả cân, không phải về 6500 K;
- "Đặt lại tất cả", áp preset và dán chỉnh sửa đều giữ nguyên `normalize` của ảnh đang mở.

Module này import `engine` (dải nhắc chuyển nền màu), `skin-batch` (hộp thoại áp mức da), `batch-edit` (áp cho nhiều ảnh, phần mang theo) và `edited-photo` (đọc recipe và LUT, ô của filmstrip), không import `normalize`: sau mỗi lần lưu nó làm mới khoá `["normalize","results"]` để lưới bên Cảnh vẽ lại, và dấu "đã chỉnh" ở Thư viện.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: xuất `DevelopWorkspace`, `DEVELOP_SHORTCUTS`, `CROP_SHORTCUTS`, `RETOUCH_SHORTCUTS`, `WAIST_SHORTCUTS`, `LOCAL_SHORTCUTS`, `developKeys` |
| `types/index.ts` | Kiểu DTO từ Rust (`FrameDescriptor`, `RetouchReply`, `HistoryEntry`, `PresetItem`, `XmpImport`) |
| `api/develop.keys.ts` | Khoá React Query của module `develop` |
| `api/develop.api.ts` | Hàm gọi lệnh Tauri (`develop_*`, gồm `prepareSkinMap`, `preparePersonMask`, `retouch`) qua `@/core/ipc` |
| `store/develop.store.ts` | State UI cục bộ (Zustand): `recipe` đang chỉnh, recipe của các ảnh đi cùng (`companions`) và bản đã lưu của chúng, `beforeMode`, LUT đang nạp (+ lỗi nạp LUT), ngăn xếp Undo/Redo, trạng thái bản đồ da của ảnh đang mở, trạng thái công cụ Cắt (`cropMode`, tỉ lệ khoá, lưới, vùng cắt lúc mở để Huỷ), công cụ Xoá vật thể (`retouchMode`, cỡ cọ, vùng đang chọn), Chỉnh từng vùng (`localMode`, vùng đang chọn, cọ đang cầm) và Lấy màu trắng (`whiteMode`, `readScene` do canvas cung cấp) |
| `lib/parts.ts` | Mang chỉnh sửa sang ảnh khác theo từng phần, cùng quy tắc với Rust |
| `lib/live-edit.ts` | Các ảnh đi cùng ảnh đang mở: chung dòng Hoàn tác, đổi theo khi bật Chỉnh cùng lúc |
| `lib/basename.ts` | Tên file trong một đường dẫn |
| `lib/presets.ts` | Áp preset lên recipe (cùng quy tắc với Rust), đổi độ đậm, nhận ra preset đang dùng |
| `lib/xmp-report.ts` | Lời báo kết quả nhập preset Lightroom, tên các phần app chưa làm được |
| `lib/auto-edit.ts` | Nút Tự động và Lấy màu trắng: đọc ảnh đang mở, tính giá trị, ghi vào recipe |
| `lib/retouch-geometry.ts` | Hình học cọ xoá: cỡ cọ, làm gọn nét, nhận ra nét khoanh kín, đổi giữa ảnh và khung đang hiện |
| `lib/waist-geometry.ts` | Hình học đường eo: đổi giữa recipe và ảnh, dời đường, vẽ vùng ảnh hưởng |
| `lib/local-geometry.ts` | Vùng chỉnh: vùng mới đặt ở đâu, kéo tay nắm, tên gọi |
| `lib/crop-geometry.ts` | Hình học vùng cắt thuần (không React): đổi `CropRect` ↔ khung theo pixel, ràng buộc khung trong ảnh xoay, resize/di chuyển/xoay, tỉ lệ khung, nhãn kích thước |
| `lib/temperature.ts` | Thang của thanh Nhiệt độ: chạy theo log₂ Kelvin, 2000–25000 K, làm tròn 10 K; đổi theo mired để nhiều ảnh ấm lên như nhau |
| `lib/shortcuts.ts` | Lệnh và phím mặc định của Chỉnh màu và các công cụ |
| `lib/photo-source.ts` | Hai nguồn hình của một ảnh: bản nháp từ JPEG xem trước, bản đầy đủ từ `FrameServer` |
| `lib/photo-images.ts` | Kho hình trên GPU của ảnh đang mở và ảnh kề: thứ tự tải, bỏ ảnh lâu không xem |
| `lib/motion.ts` | Đọc cài đặt giảm chuyển động của hệ điều hành |
| `hooks/use-recipe-sync.ts` | Nạp recipe khi mở ảnh; tự lưu sau 800 ms, và ngay khi chuyển ảnh, rời màn hoặc khi nơi khác sắp ghi nhiều ảnh. Mỗi lần lưu gồm cả các ảnh đi cùng; các lần lưu chạy lần lượt, chỉnh tiếp khi đang ghi thì gom vào lần sau |
| `hooks/use-photo-group.ts` | Nhóm ảnh đang chọn ở filmstrip |
| `hooks/use-companions.ts` | Nạp recipe của các ảnh đi cùng, bật Chỉnh cùng lúc khi đã đủ, nhận bản mới khi chúng bị đổi ở nơi khác |
| `hooks/use-group-apply.ts` | Áp chỉnh sửa của ảnh đang mở cho nhóm, ghi thành một bước Hoàn tác |
| `hooks/use-gpu.ts` | Pipeline màu và kho hình của canvas, dựng lại khi driver khởi động lại |
| `hooks/use-photo-sources.ts` | Nguồn hình của ảnh đang mở và ảnh kề, theo engine của từng recipe |
| `hooks/use-painter.ts` | Vẽ ảnh, chuyển êm từ nháp sang đầy đủ, chụp ảnh "Trước", đếm histogram |
| `hooks/use-zoom.ts` | Phóng to và di chuyển, giữ chỗ đang xem khi chuyển ảnh |
| `hooks/use-crop-keys.ts` | Phím của công cụ Cắt |
| `hooks/use-retouch-brush.ts` | Cọ xoá vật thể: vẽ nét theo con trỏ, gom nét khi giữ `Shift`, thêm vùng xoá vào recipe |
| `hooks/use-retouch-keys.ts` | Phím của công cụ Xoá vật thể, Bóp eo và Chỉnh từng vùng |
| `hooks/use-waist-line.ts` | Kẻ, kéo đầu và dời đường eo; chỉ ghi vào recipe khi nhả chuột |
| `hooks/use-local-tool.ts` | Con trỏ của công cụ Chỉnh từng vùng: tô cọ, kéo tay nắm |
| `hooks/use-preset-thumbs.ts` | Ảnh nhỏ của ảnh đang mở dưới từng preset: lúc nào vẽ lại, vẽ lần lượt từng ô |
| `hooks/use-creative-lut-sync.ts` | Giữ LUT trên GPU khớp `recipe.lut_ref.hash` (mở ảnh, áp preset, hoàn tác, dán): đọc LUT từ kho của dự án qua `lutQuery` của `edited-photo`, cache React Query theo hash |
| `components/develop-workspace.tsx` | Component gốc của route `/develop/:photoId`: ghép bố cục, tải dữ liệu, phím tắt, chuyển ảnh, sao chép và dán, nhóm ảnh, quay về màn đã mở nó (`core/lib/back-target`) |
| `components/develop-toolbar.tsx` | Thanh trên: quay lại, tên ảnh + vị trí, Undo/Redo, ẩn/hiện panel, sidecar, trạng thái lưu, nút "Xuất…" (mở hộp thoại Xuất qua prop `onExport`) |
| `components/develop-left-panel.tsx` | Panel trái: ghép mục Preset, Lịch sử, nút Sao chép/Dán và bảng chọn phần mang theo |
| `components/preset-section.tsx` | Mục "Preset": ô ảnh xem trước, xem thử khi rê chuột, áp, thanh Độ đậm, tạo, nhập `.xmp`, tìm, xoá |
| `components/develop-canvas.tsx` | Vùng ảnh WebGL2: ghép hình, khung, zoom, Trước/Sau, công cụ Cắt và Xoá vật thể; canvas lớn bằng chỗ ảnh chiếm trên màn hình |
| `components/view-bar.tsx` | Thanh dưới vùng ảnh: Trước/Sau, thanh quét, mức phóng, kích thước file xuất; gợi ý phím khi đang mở một công cụ |
| `components/base-info.tsx` | Nền phơi sáng của ảnh, hoặc lý do không có |
| `components/crop-overlay.tsx` | Lớp SVG của công cụ Cắt chồng lên canvas: phủ tối ngoài khung, 8 tay nắm, lưới hướng dẫn, kéo để resize/di chuyển/xoay, nhãn kích thước/góc |
| `components/crop-panel.tsx` | Mục "Cắt & Xoay" ở panel phải, chỉ hiện khi công cụ đang mở: tỉ lệ khung, đảo hướng, thanh Căn thẳng ±45°, xoay 90°, lưới, Đặt lại/Huỷ/Xong |
| `components/retouch-overlay.tsx` | Lớp phủ của công cụ Xoá vật thể: đầu cọ, nét đang tô, vùng đang dựng, ghim; các nút của vùng đang chọn |
| `components/retouch-panel.tsx` | Mục "Xoá vật thể" ở panel phải, chỉ hiện khi công cụ đang mở: cỡ cọ, số vùng đã xoá |
| `components/waist-overlay.tsx` | Lớp phủ của công cụ Bóp eo: đường eo, ghim, báo đang tính; nút của đường đang chọn |
| `components/waist-panel.tsx` | Mục "Bóp eo" ở panel phải, chỉ hiện khi công cụ đang mở: mức bóp, tầm ảnh hưởng |
| `components/local-overlay.tsx` | Lớp phủ của công cụ Chỉnh từng vùng: đầu cọ, nét đang tô, viền và tay nắm của hình |
| `components/local-panel.tsx` | Mục "Chỉnh từng vùng" ở panel phải, chỉ hiện khi công cụ đang mở: thêm vùng, danh sách, thanh trượt, cọ |
| `components/develop-controls.tsx` | Panel phải: ghép các mục theo thứ tự ở phần Bố cục, và nút Đặt lại tất cả |
| `components/tool-strip.tsx` | Hàng nút Cắt, Xoá vật, Bóp eo, Từng vùng |
| `components/white-picker.tsx` | Lớp phủ khi đang lấy màu trắng: lời nhắc, nhận cú bấm trên ảnh |
| `components/compare-split.tsx` | Thanh quét Trước/Sau chồng lên ảnh: kéo tay hoặc tự động quét qua lại, ảnh "Trước" chụp sẵn một lần mỗi ảnh |
| `components/curve-section.tsx` | Mục "Đường cong sáng tối": đường chung, đường riêng của đỏ, lục, lam, bốn thanh trượt; đặt lại riêng từng đường |
| `components/tone-curve-editor.tsx` | Trình sửa một đường cong dạng điểm (SVG): thêm/kéo/xoá điểm, vẽ đường cong bằng `sampleToneCurve1024` |
| `components/grade-section.tsx` | Mục "Màu vùng tối, vùng sáng": bốn vòng màu và các thanh trượt của vùng đang chọn |
| `components/color-wheel.tsx` | Vòng màu kéo được: hướng là màu, khoảng cách tới tâm là độ đậm |
| `components/segmented-tabs.tsx` | Hàng nút chọn một (Đường cong sáng tối, Từng màu) |
| `components/scene-section.tsx` | Mục "Cân theo cảnh": mức đang bù, độ mạnh riêng, áp cho cả cảnh; ẩn khi ảnh không thuộc cảnh nào |
| `components/skin-people-picker.tsx` | Hàng ảnh đại diện để chọn người cần chỉnh da |
| `components/skin-overlay.tsx` | Vòng quanh từng khuôn mặt trên ảnh, bấm để chọn người |
| `components/effects-section.tsx` | Mục "Hiệu ứng": Độ trong, Khử nhiễu, Viền ảnh, Hạt phim; nhắc phóng ảnh tới 100% khi đang khử nhiễu |
| `components/skin-section.tsx` | Mục "Da": hai thanh Làm mịn và Đều màu; tìm vùng da khi rê chuột vào mục hoặc khi recipe cần, báo đang tìm / không có mặt / lỗi kèm nút thử lại; chỉnh chung hoặc từng người; nút áp cho nhiều ảnh |
| `components/collapsible-section.tsx` | Mục thu gọn dùng chung cho hai panel, có nút đặt lại mục; có `id` thì nhớ đang mở hay đóng |
| `components/section-header.tsx` | Nút chỉnh nhanh (cũng dùng ở thanh nhóm ảnh) và dòng báo đang làm việc ở bên phải thanh tiêu đề của mục |
| `components/histogram-chart.tsx` | Biểu đồ Histogram RGB + Luma (SVG) cập nhật trực tiếp từ WebGL2 |
| `components/develop-filmstrip.tsx` | Filmstrip dưới, ảo hoá nên giữ được cả dự án, lăn chuột để cuộn: ← →, thanh nhóm ảnh, lọc Tất cả / Giữ / Có sao |
| `components/filmstrip-thumb.tsx` | Một ô của filmstrip: `EditedPhoto` theo recipe đang chỉnh, số thứ tự, cờ, sao, nhãn màu, viền của nhóm |
| `components/group-bar.tsx` | Thanh nhóm ảnh trên filmstrip (chọn cả cảnh, áp, phần mang theo, Chỉnh cùng lúc) và dòng nhắc ở đầu panel phải |
