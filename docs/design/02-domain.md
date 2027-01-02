# Moc Studio — Domain

> Domain bài toán bằng ngôn ngữ của team. Chỉ thiết kế, chưa có code.

## Ubiquitous language / glossary

> Dùng đúng các thuật ngữ này trong docs, code và commit (tên code để trong ngoặc).

| Thuật ngữ | Nghĩa |
|---|---|
| **Dự án** (`Project`) | Một job chụp (vd. "Cưới Hà & Nam 12/2026"). Mỗi dự án có một catalog. |
| **Nguồn** (`Source`) | Thư mục gốc chứa file RAW/JPEG, được dự án tham chiếu ở chế độ chỉ đọc. |
| **Ảnh** (`Photo`) | Một file gốc trong dự án cùng metadata và trạng thái của nó. RAW+JPEG cùng tên gộp thành một Ảnh. |
| **Thân máy** (`CameraBody`) | Một chiếc máy ảnh trong dự án, nhận ra bằng hãng + dòng máy + serial. Mang **độ lệch giờ** (`offset_s`) người dùng đặt để đồng hồ các máy khớp nhau. |
| **Embedded preview** | JPEG do máy ảnh nhúng sẵn trong file RAW, dùng cho lưới và culling. |
| **Ảnh làm việc** (`WorkingImage`) | Bản giải mã half-size, tuyến tính, f16 của RAW, dùng cho Develop. |
| **Cụm burst** (`BurstGroup`) | Nhóm ảnh chụp liên tiếp gần như giống nhau, tối đa một tấm được tự động Pick. |
| **Cụm cảnh** (`SceneCluster`) | Nhóm ảnh cùng điều kiện ánh sáng/địa điểm, đơn vị của Smart Normalize. Một cụm cảnh chứa nhiều cụm burst. |
| **Điểm chất lượng** (`QualityScore`) | Các chỉ số AI của một ảnh: nét, mắt nhắm, mặt, phơi sáng, điểm tổng. |
| **Bộ sưu tập** (`Collection`) | Nhóm ảnh có tên do người dùng lập, vd. "Khách chọn". Độc lập với cờ, sao, nhãn; một ảnh thuộc nhiều bộ được. |
| **Ngoại lệ soát lỗi** (`DeliveryException`) | Mục soát lỗi trước khi giao mà người dùng đã đánh dấu "cố ý", để không báo lại. |
| **Phần lễ** (`Ceremony`) | Một phần của đám cưới (Lễ gia tiên, Vu quy, Rước dâu…) mà người dùng đặt cho cảnh. Danh sách phần sửa được theo dự án. |
| **Cờ** (`Flag`) | `Pick` / `Reject` / `Unflagged`. Do người dùng đặt hoặc AI đề xuất (`source = ai \| user`). |
| **Sao** (`Rating`) | 0–5, chỉ người dùng đặt. |
| **Công thức chỉnh** (`EditRecipe`) | Danh sách tham số chỉnh có version, gắn với một Ảnh. Không phá huỷ ảnh gốc. |
| **Đã chỉnh** (`edited`) | Ảnh có chỉnh sửa của người dùng đang làm đổi hình: thanh trượt, preset, khung cắt, da, vùng chỉnh, xoá vật, bóp eo. Mới chỉ có lớp chuẩn hoá thì là **chưa chỉnh**. Thư viện đánh dấu và lọc theo trạng thái này. |
| **Lớp chuẩn hoá** (`NormalizeAdjust`) | Phần EditRecipe do Smart Normalize sinh ra (ΔEV, Temp, Tint). Tách riêng khỏi chỉnh tay. |
| **Màu theo vùng** (`ColorGrade`) | Phần EditRecipe thêm màu và độ sáng riêng cho vùng tối, vùng giữa, vùng sáng và cả ảnh, như Color Grading của Lightroom ([05 §2.3](./05-pipeline-spec.md#23-màu-theo-vùng-sáng-tối)). |
| **Preset** | Gói tham số màu tái sử dụng: thông số cơ bản + curve + HSL + màu theo vùng + LUT tuỳ chọn. Không chứa phơi sáng/WB tuyệt đối. |
| **Preset đang dùng** (`PresetRef`) | Ghi chú trong EditRecipe: ảnh đang dùng Preset nào, ở **độ đậm** nào (0–100%). Các số của Preset trong recipe đã nhân sẵn với độ đậm. |
| **LUT** | Bảng tra màu 3D `.cube`, là một phần của Preset. |
| **Thao tác retouch** (`RetouchOp`) | Thao tác cục bộ dựa trên AI/mask: `Inpaint` và `Waist` (đã có); kéo chân để sau. Nằm trong EditRecipe. |
| **Xoá vật thể** (`InpaintOp`) | Một lần xoá: các nét cọ (`BrushStroke`) và lần thử (`variant`). Kết quả là **miếng vá** (`Patch`) ở cỡ gốc, cache dựng lại được ([05 §6.2](./05-pipeline-spec.md#62-xoá-vật-thể)). |
| **Bóp eo** (`WaistOp`) | Một lần bóp cho một người: đường ngang eo người dùng kéo, tầm ảnh hưởng, mức 0–100 (100 = hẹp đi 12%). Kết quả là miếng vá như Xoá vật thể ([05 §7](./05-pipeline-spec.md)). |
| **Làm mịn da** (`SkinRetouch`) | Hai mức 0–100 trong EditRecipe: làm mịn và đều màu. Áp qua **bản đồ da** (`SkinMap`) của ảnh, là cache dựng lại được ([05 §6.1](./05-pipeline-spec.md#61-làm-mịn-da)). |
| **Vùng chỉnh** (`LocalArea`) | Một phần ảnh được chỉnh riêng, nằm trong EditRecipe: hình (người, dải chuyển, tròn, hoặc chỉ tô cọ), có thể đảo, các nét cọ thêm bớt, và bốn mức chỉnh ([05 §2.1](./05-pipeline-spec.md#21-chỉnh-từng-vùng)). |
| **Mask người** (`PersonMask`) | Ảnh xám cho biết chỗ nào là người, do AI tìm, dùng cho vùng Người và Nền. Là cache dựng lại được. |
| **Mask** | Ảnh 8-bit xác định vùng tác động, do AI sinh hoặc người dùng vẽ. Tham chiếu theo hash. |
| **Phân tích** (`Analysis`) | Kết quả AI chưa phải chỉnh sửa (embedding, bbox mặt, landmark, pose, mask matting). Lưu để dùng lại. |
| **Profile xuất** (`ExportProfile`) | Định dạng (JPEG, TIFF 16-bit, hoặc **file gốc**: chép nguyên RAW, không áp EditRecipe), kích thước, chất lượng, không gian màu, mẫu tên file, thư mục đích. |
| **Lô xuất** (`ExportBatch`) | Một lần xuất N ảnh theo một Profile. Gồm nhiều job. |
| **Job** | Đơn vị công việc nền (nhập, phân tích, render, xuất) có trạng thái và tiến độ. |
| **Model pack** | Bộ model ONNX có version, tải theo tính năng. |
| **License / Thiết bị** (`License`, `Device`) | Quyền dùng sản phẩm và các máy đã kích hoạt. |
| **Engine version** | Phiên bản thuật toán render. Cùng `EditRecipe` + cùng `engine_version` thì ra cùng pixel. Trên giao diện gọi là **nền màu** ("nền màu cũ" = engine 1). |
| **Nền phơi sáng** (`Baseline`) | Số EV cộng sẵn cho một Ảnh để Phơi sáng = 0 sáng bằng JPEG của máy. Đo một lần từ embedded preview, không phải chỉnh sửa nên không nằm trong EditRecipe. |

## Bounded contexts

### 1. Library (Thư viện)
- **Mục đích:** quản lý dự án, nguồn, ảnh, metadata, cờ, sao, bộ lọc; sinh thumbnail/preview.
- **Khái niệm cốt lõi:** Project, Source, Photo, Flag, Rating, ExifData.
- **Quan hệ:** upstream của mọi context khác (cung cấp `PhotoId` và đường dẫn). Nhận cờ đề xuất từ Culling.

### 2. Analysis (Phân tích AI)
- **Mục đích:** chạy model và lưu kết quả thô, dùng lại được: embedding, khuôn mặt, landmark, pose, mask.
- **Khái niệm cốt lõi:** Analysis, ModelRef (tên + version), FaceDetection, Embedding.
- **Quan hệ:** downstream của Library. Upstream của Culling, Normalize, Retouch. Là "dịch vụ dùng chung" (shared kernel ở mức kết quả). Không chứa quyết định nghiệp vụ.

### 3. Culling (Lọc ảnh)
- **Mục đích:** gom burst, chấm điểm, đề xuất Pick/Reject.
- **Khái niệm cốt lõi:** BurstGroup, QualityScore, CullingPolicy (ngưỡng, độ nghiêm).
- **Quan hệ:** dùng Analysis, ghi đề xuất cờ về Library. Quyết định của người dùng luôn thắng.

### 4. Develop (Chỉnh màu)
- **Mục đích:** sở hữu EditRecipe và toán màu, preview real-time, sao chép/đồng bộ cài đặt.
- **Khái niệm cốt lõi:** EditRecipe, BasicAdjust, ToneCurve, HSL, ColorGrade, LUTRef, Preset.
- **Quan hệ:** nhận NormalizeAdjust từ Normalize, RetouchOp từ Retouch. Cung cấp recipe cho Render.

### 5. Normalize (Chuẩn hoá thích ứng)
- **Mục đích:** gom cụm cảnh, ước lượng EV/WB, sinh NormalizeAdjust.
- **Khái niệm cốt lõi:** SceneCluster, NormalizeTarget (mục tiêu sáng, tông da; đặt bằng thanh trượt hoặc suy từ một ảnh màu da chuẩn), NormalizeStrength.
- **Quan hệ:** dùng Analysis (mặt, vùng da) và Library (EXIF). Ghi vào Develop.

### 6. Retouch *(sau MVP)*
- **Mục đích:** thao tác cục bộ dựa trên AI: da, hình thể, xoá vật thể.
- **Khái niệm cốt lõi:** RetouchOp, Mask, PersonTarget (người được chọn), WarpField.
- **Quan hệ:** dùng Analysis (pose, matting, parsing). Ghi RetouchOp vào EditRecipe.

### 7. Render & Export
- **Mục đích:** biến (ảnh gốc + EditRecipe) thành pixel, tất định. Quản lý lô xuất.
- **Khái niệm cốt lõi:** RenderRequest, ExportProfile, ExportBatch, FileNamingTemplate.
- **Quan hệ:** downstream của Develop/Retouch. Dùng engine `pa-color`.

### 8. Jobs (Hạ tầng tác vụ)
- **Mục đích:** hàng đợi, ưu tiên, tài nguyên, tiến độ, phục hồi.
- **Khái niệm cốt lõi:** Job, JobKind, ResourceClass, Priority.
- **Quan hệ:** generic subdomain, mọi context gửi job vào đây.

### 9. Licensing & Distribution (cloud + client)
- **Mục đích:** license, thiết bị, feature flag, cập nhật, model pack, preset của studio.
- **Khái niệm cốt lõi:** License, Device, Activation, Entitlement, Release, ModelPack.
- **Quan hệ:** độc lập với domain ảnh. Chỉ cung cấp `Entitlement` (tính năng nào được bật).

```text
Library ──► Analysis ──► Culling ──(cờ đề xuất)──► Library
   │            │
   │            ├──► Normalize ──(NormalizeAdjust)──► Develop ──► Render & Export
   │            └──► Retouch ───(RetouchOp)────────────┘
   └───────────────────────────────────────────────────────────────▲
Jobs: dùng chung cho mọi context      Licensing: cấp Entitlement cho UI/Jobs
```

## Core entities & aggregates

| Entity / aggregate | Thuộc tính chính | Thuộc context | Ghi chú |
|---|---|---|---|
| **Project** (aggregate root) | id, name, created_at, sources[], default_export_profile_id | Library | một catalog = một Project |
| **Photo** (aggregate root) | id, project_id, source_path, sidecar_jpeg_path?, file_hash (xxh3 của phần đầu file + size + mtime), camera, body_serial?, lens, capture_time, iso, shutter, aperture, width, height, orientation, flag, flag_source, rating, color_label, decode_support | Library | `source_path` bất biến sau khi nhập. Chuyển file thì phải relink |
| **Collection** | id, name (duy nhất trong dự án), created_at, photo_ids | Library | xoá bộ sưu tập không xoá ảnh |
| **DeliveryException** | check_kind, photo_id, other_id, created_at | Library | gắn với ảnh hoặc cặp ảnh, không gắn với giá trị chỉnh |
| **Ceremony** | id, group, name, min (số ảnh tối thiểu); nhãn: photo_id → ceremony_id | Library | danh sách nằm trong thiết lập dự án; nhãn gắn với ảnh, không gắn với cảnh, nên còn nguyên khi cân lại, tách hay gộp cảnh |
| **Analysis** | photo_id, kind (`embedding`, `faces`, `pose`, `matting`, `skin_mask`…), model_ref, input_hash, payload / mask_ref, created_at | Analysis | khoá duy nhất (photo_id, kind, model_ref) |
| **QualityScore** | photo_id, sharpness, subject_sharpness, eyes_closed_ratio, face_count, exposure_clip, blur_motion, overall, version | Culling | có thể tính lại khi đổi model |
| **BurstGroup** | id, project_id, photo_ids (theo thứ tự thời gian), best_photo_id, similarity_threshold | Culling | một Photo thuộc tối đa 1 BurstGroup |
| **SceneCluster** | id (nhỏ nhất trong các photo_id), photo_ids kèm EV/Temp/Tint máy tính cho từng ảnh, nguồn sáng (mired, tint), ev, confidence + lý do, user_ev / user_warmth / user_tint (phần người dùng chỉnh cho cả cụm), locked | Normalize | người dùng tách/gộp cụm, chỉnh và khoá; id đổi khi cụm bị chia lại |
| **EditRecipe** (value object, gắn Photo) | schema_version, engine_version, normalize{}, basic{}, tone_curve{}, hsl{}, grade?, lut_ref?, preset_ref?, skin{}, retouch_ops[], crop?, history_ptr | Develop | chi tiết JSON ở [05 §3](./05-pipeline-spec.md#3-editrecipe--schema) |
| **EditHistory** | photo_id, seq, recipe_snapshot / diff, label, created_at | Develop | undo/redo, snapshot đặt tên |
| **Preset** | id, name, version, params (tập con của EditRecipe), lut_file_hash?, source (`local` \| `studio` \| `store`) | Develop | áp preset = merge lên recipe, không đè `normalize` |
| **RetouchOp** | kind; `inpaint`: id, strokes[], variant; `waist`: id, from, to, reach, amount | Retouch | áp theo thứ tự trong danh sách |
| **ExportProfile** | id, format, quality, bit_depth, color_space, resize, sharpen_output, naming_template, dest_dir, conflict_policy, metadata_policy | Render & Export | |
| **ExportBatch** | id, profile_snapshot, photo_ids, status, started_at, finished_at, errors[] | Render & Export | lưu bản chụp profile lúc chạy |
| **Job** | id, kind, payload, resource_class, priority, status, attempts, progress, error, idempotency_key, group_id?, result? | Jobs | `queued → running → done \| failed \| cancelled` |
| **JobGroup** | id, kind, meta, paused | Jobs | gom nhiều Job thành một việc người dùng thấy (vd. một lô xuất); tạm dừng/huỷ/thử lại cả nhóm |
| **License** (cloud) | id, key, plan, entitlements[], max_devices, status, expires_at | Licensing | |
| **Device / Activation** (cloud) | id, license_id, device_hash, os, app_version, activated_at, last_seen_at | Licensing | |
| **ModelPack** | name, version, files[{path, sha256, size}], min_app_version, license_notice | Licensing & Distribution | |

## Key domain workflows

### W1. Nhập dự án
1. Người dùng tạo dự án và chọn một hoặc nhiều thư mục nguồn.
2. Quét file theo phần mở rộng hỗ trợ. Ghép cặp RAW+JPEG cùng tên.
3. Với mỗi file: đọc EXIF, lấy embedded preview, sinh thumbnail/preview, ghi Photo.
4. Nếu có `.pa.json` cạnh ảnh thì đề xuất khôi phục recipe.
5. Tự xếp hàng job Phân tích (nếu bật "tự phân tích khi nhập").
- **Kích hoạt:** người dùng nhập thư mục / kéo thả.
- **Kết quả:** lưới ảnh dùng được sau vài giây (hiện dần), job phân tích chạy nền.

### W1b. Khớp giờ các máy
1. Dự án có từ hai thân máy: người dùng chọn hai ảnh chụp cùng một lúc bằng hai máy, chỉ ra máy đúng giờ, app tính độ lệch của máy kia. Hoặc gõ thẳng độ lệch.
2. Lưu thì `capture_time` của mọi ảnh máy đó đổi theo, ảnh nhập thêm sau này cũng vậy. Ảnh xuất JPEG/TIFF từ RAW ghi giờ đã chỉnh vào EXIF. File gốc, kể cả khi xuất dạng **file gốc**, giữ nguyên.
- **Kết quả:** ảnh và cảnh của các máy xếp đúng thứ tự thời gian. Burst và cảnh không phải tính lại, vì chúng không bao giờ trộn hai máy.

### W2. AI Culling
1. Phân tích: embedding, phát hiện mặt + landmark, độ nét toàn cục và trên mặt.
2. Gom burst theo khoảng thời gian chụp + độ tương đồng embedding.
3. Chấm điểm. Trong mỗi cụm, chọn `best` theo điểm tổng.
4. Đề xuất: `Pick` cho best (nếu vượt ngưỡng tối thiểu), `Reject` cho ảnh hỏng rõ ràng (mờ nặng, đen/cháy hoàn toàn). Mắt nhắm chỉ làm tấm đó thua tấm khác cùng burst, không tự loại (ảnh tĩnh không phân biệt được nhắm mắt với nhìn xuống hay cười híp). Phần còn lại giữ `Unflagged` và thu gọn dưới best.
5. Người dùng duyệt ở màn so sánh, đổi cờ bằng phím tắt.
- **Kích hoạt:** phân tích xong / người dùng bấm "Lọc tự động".
- **Kết quả:** tập Pick để đưa vào Develop.

### W3. Áp màu thích ứng (Normalize + Preset)
1. Người dùng mở màn Cảnh và bấm Cân. Tập ảnh là mọi ảnh trừ `Reject`.
2. Gom cụm cảnh. Ước lượng EV/WB mục tiêu cho từng cụm (dựa trên vùng da nếu có mặt, nếu không thì theo thống kê toàn ảnh).
3. Sinh `NormalizeAdjust` cho từng ảnh = giá trị cụm + chỉnh lệch nhỏ của từng ảnh.
4. Người dùng duyệt theo cụm, bắt đầu từ cụm "cần duyệt": chỉnh cả cụm bằng thanh trượt, hoặc chỉnh một ảnh ở Develop → "áp cho cả cảnh".
5. Merge Preset vào `EditRecipe` của từng ảnh. Bước này độc lập với 2–4: làm trước hay sau đều ra cùng một recipe.
- **Kết quả:** mọi ảnh có recipe hoàn chỉnh, sẵn sàng xuất.

### W3b. Đặt tên cảnh theo phần lễ
1. Ở màn Cảnh, người dùng chọn phần lễ cho từng cảnh từ danh sách có sẵn (sửa được theo dự án).
2. App đếm ảnh Giữ của từng phần; dự án chưa giữ ảnh nào thì đếm mọi ảnh không bị loại.
3. Phần có ảnh nhưng ít hơn mức tối thiểu được báo. Phần chưa có ảnh nào chỉ hiện "Chưa có", vì đám cưới có thể không có phần đó.
- **Kết quả:** biết phần nào còn thiếu ảnh trước khi giao, và xuất được mỗi phần ra một thư mục (W6).

### W4. Tinh chỉnh & đồng bộ
1. Người dùng mở ảnh trong Develop, kéo thanh trượt, preview cập nhật real-time.
2. Chỉnh nhiều ảnh một lượt: chọn một nhóm ảnh ở dải ảnh (bấm kèm `Ctrl` hoặc `Shift`, hoặc cả cảnh), rồi áp chỉnh sửa của ảnh đang mở cho nhóm, hoặc bật Chỉnh cùng lúc để kéo thanh trượt nào là cả nhóm đổi theo. Sao chép rồi dán ở Thư viện cũng được. Người dùng chọn phần nào của recipe được mang theo ([05 §3.1](./05-pipeline-spec.md#31-mang-chỉnh-sửa-sang-ảnh-khác)).
3. Mỗi thay đổi tạo một mục EditHistory (gộp các thao tác kéo liên tục). Một lượt chỉnh nhiều ảnh hoàn tác được bằng một lần bấm.

### W5. Retouch hàng loạt *(sau MVP)*
1. Người dùng bật tính năng (cần Entitlement + model pack).
2. Phân tích pose/matting/parsing cho tập ảnh được chọn.
3. Người dùng chọn đối tượng (vd. "cô dâu" = người được chọn ở ảnh mẫu; khớp ở ảnh khác bằng embedding khuôn mặt) và mức độ.
4. Sinh RetouchOp cho từng ảnh. Ảnh có độ tin cậy thấp được đưa vào "cần duyệt".
5. Người dùng duyệt nhanh trước/sau, tắt từng ảnh nếu cần.

### W6. Xuất hàng loạt
1. Chọn ảnh + ExportProfile. Có thể chia thư mục con theo phần lễ: `<nhóm> - <tên phần>`, ảnh chưa đặt vào `Chưa đặt phần lễ`. Thư mục chốt lúc xếp lô.
2. Tạo ExportBatch → một job render cho mỗi ảnh (lớp tài nguyên CPU/GPU).
3. Render tất định → ghi file tạm → rename. Xử lý trùng tên theo `conflict_policy`. Với định dạng file gốc thì chép nguyên file thay vì render, và không cho chép vào thư mục đang chứa ảnh gốc của dự án (rule 1).
4. Báo cáo: số thành công, số lỗi, mở thư mục.
- **Kết quả:** file ở thư mục đích, ảnh gốc không đổi.

### W6b. Khách chốt ảnh
1. Dán tin nhắn của khách (`0123, DSC_0789, 120-125`). App so theo tên file.
2. Mã khớp chắc chắn được chọn sẵn. Mã trùng nhiều ảnh hoặc chỉ gần giống tên thì người dùng chọn. Mã không có ảnh được liệt kê để hỏi lại khách.
3. Hoặc thả chính ảnh khách gửi (đã nén, đổi màu, cắt, chụp màn hình). App tìm ảnh gốc theo nội dung trong các ảnh đã Phân tích AI và đặt ảnh khách cạnh ảnh tìm được. Ảnh chắc chắn được chọn sẵn, ảnh cần xem lại thì người dùng chọn, ảnh không thấy được liệt kê.
4. Lưu thành Collection mới hoặc thêm vào bộ đã có → chỉnh hoặc xuất riêng bộ đó.

### W6c. Soát lỗi trước khi giao
1. Chọn bộ sắp giao: ảnh giữ, ảnh có sao, hoặc một Collection.
2. App chỉ ra ảnh lệch sáng/màu so với cách chỉnh chung của cảnh, ảnh gần trùng cùng được giao, và ảnh trong Collection bị thiếu. Ảnh chưa soát được (chưa cân, chưa Phân tích AI) được nói rõ.
3. Người dùng mở ảnh để sửa, đổi bộ giao, hoặc đánh dấu "cố ý" → DeliveryException. App không tự sửa ảnh nào.
4. Xuất đúng bộ vừa soát.

### W7. Kích hoạt license & cập nhật
1. Nhập key → gửi `(key, device_hash, os, app_version)` → nhận token đã ký.
2. App lưu token vào kho bảo mật của OS (Windows Credential Manager / macOS Keychain).
3. Gia hạn token định kỳ. Hết ân hạn offline → chế độ hạn chế (vẫn xem/xuất được ảnh đã chỉnh, khoá tính năng AI mới; TBD).

## Domain rules & invariants

1. **Ảnh gốc bất biến:** không thao tác nào ghi vào file nguồn hay thư mục nguồn, trừ `.pa.json` khi người dùng bật.
2. **Quyết định của người dùng luôn thắng AI:** cờ `flag_source = user` không bao giờ bị phân tích lại ghi đè. `user` gồm cả quyết định **bỏ cờ**; ảnh người dùng chưa đụng tới mang `ai`. Nhóm đã có Pick của người dùng thì AI không Pick thêm ảnh khác.
3. Mỗi BurstGroup có **tối đa một** Pick do AI đề xuất. Người dùng có thể Pick nhiều tấm.
4. Một Photo thuộc **tối đa một** BurstGroup và **tối đa một** SceneCluster.
5. **Tính tất định:** cùng file gốc (`file_hash`) + `EditRecipe` + `engine_version` + cùng model version thì luôn ra cùng một ảnh xuất. App không tự đổi `engine_version` của recipe đang có; người dùng chuyển cả dự án một lần, và quay lại được từng ảnh qua Lịch sử.
6. Mọi Analysis và RetouchOp ghi lại `model_ref` (tên + version). Model đổi → Analysis cũ bị đánh dấu "cũ", **không** tự tính lại kết quả đã được người dùng duyệt.
7. Áp Preset **không** ghi đè `normalize` và `crop`. Normalize chạy lại **không** ghi đè chỉnh tay `basic.exposure/temp_offset/tint_offset` (vì hai phần được lưu tách). SceneCluster đã khoá không bị chạy lại đụng tới; người dùng chỉnh, tách hay gộp cụm thì cụm **tự khoá**.
8. EditRecipe luôn có `schema_version`. App đọc được mọi version cũ (có migration), không bao giờ ghi recipe ở version cao hơn version mình hiểu.
9. Ảnh `Reject` bị loại khỏi lô Normalize/Export mặc định. Người dùng có thể đưa vào lại.
10. Tính năng gửi ảnh ra ngoài (Generative Fill) chỉ chạy khi có đồng ý rõ ràng cho từng phiên và chỉ gửi vùng cắt cần thiết.
11. Export không bao giờ ghi đè file đã có trừ khi `conflict_policy = overwrite` do người dùng chọn.
12. Số thiết bị đang kích hoạt của một License ≤ `max_devices`.

## Open domain questions (TBD)

- ~~Có cần "Bộ sưu tập ảo" (collection) ngoài cờ/sao không?~~ → **có** (2026-12-27), bắt đầu từ lọc theo danh sách khách gửi.
- Culling có cần chấm điểm "khoảnh khắc/biểu cảm" (cười, ánh nhìn) hay chỉ kỹ thuật (nét, mắt)? Điểm thẩm mỹ cần dữ liệu huấn luyện riêng.
- Nhận diện và gom theo **người** (face clustering: cô dâu, chú rể, gia đình) có thuộc MVP không? Rất hữu ích cho cả culling lẫn retouch.
- "Phong cách cá nhân" (học từ các chỉnh sửa trước đây của chính người dùng, như Imagen) có nằm trong tầm nhìn không?
- Snapshot/Virtual copy (nhiều phiên bản chỉnh cho một ảnh) có cần ở MVP không?
- Chế độ hạn chế khi license hết hạn cụ thể khoá những gì?
