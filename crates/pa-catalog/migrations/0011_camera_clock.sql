-- Chỉnh lệch giờ theo thân máy (02-domain: CameraBody). Từ đây photo.capture_time là giờ **đã chỉnh**:
--   giờ ghi trong file = capture_time - clock_offset_s.
-- Mọi ảnh cùng thân máy (hãng, dòng máy, serial) luôn mang cùng một clock_offset_s.
ALTER TABLE photo ADD COLUMN clock_offset_s INTEGER NOT NULL DEFAULT 0;
CREATE INDEX photo_by_camera ON photo (camera_make, camera_model, IFNULL(body_serial, ''));
