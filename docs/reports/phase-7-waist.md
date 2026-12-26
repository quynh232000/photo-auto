# Bóp eo (2026-12-26)

Phần đầu của Phase 7. Đặc tả: [05 §7.1](../design/05-pipeline-spec.md#71-bóp-eo). Bước thử nghiệm: [spikes/body-reshape](../../spikes/body-reshape/README.md).

**Quyết định:** người dùng kẻ đường ngang eo, app tách người khỏi nền, co riêng lớp người và dựng phần nền lộ ra. Không kéo cả nền, nên tường và khung cửa không cong.

## Chất lượng

**Chỉ mới thử trên hình nộm vẽ bằng máy** (RAW giả 24 MP, tường gạch), chưa thử trên ảnh người thật.

- Váy đỏ, mức 100: eo hẹp đi khoảng 11%, mạch gạch thẳng và nối liền ở phần vừa lộ, kể cả khoảng tường hẹp giữa tay và thân.
- Váy trắng trước tường sáng, mức 100: dùng được, còn vệt mờ rất nhẹ sát eo ở 100%. App tự nhắc xem kỹ ảnh này.
- Ảnh xuất trông giống màn Chỉnh màu.

## Tốc độ

Bản release, i5-10300H + GTX 1650 Ti, RAW 24 MP:

| Việc | Thời gian |
| --- | --- |
| Kẻ xong đường, công cụ đã mở vài giây | ~2 s |
| Lần đầu, model chưa nạp xong | ~5 s |
| Đổi mức bóp | ~0,2 s |

Tiêu chí Phase 7 là dưới 4 giây mỗi ảnh trên máy tham chiếu.

## Giới hạn

- Tay, hoa che ngang eo co theo thân. Mức nhẹ thì khó thấy, mức cao thì tay hẹp lại.
- Hai người đứng sát: AI không tách được người này với người kia, phần người bên cạnh nằm trong tầm ảnh hưởng cũng bị kéo.
- Áo gần trùng màu nền, voan, tóc xoã ngang eo: mép có thể nhoè.
- Chưa có kéo chân, gợi ý vị trí eo, chạy hàng loạt.
