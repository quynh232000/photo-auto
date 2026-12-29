-- Serial thân máy (02-domain: Photo), để phân biệt hai máy cùng dòng trong một dự án.
--   * NULL = chưa đọc (ảnh nhập trước migration này), app đọc bổ sung từ file gốc khi mở dự án;
--   * ''   = đã đọc, file không ghi serial.
ALTER TABLE photo ADD COLUMN body_serial TEXT;

-- Ảnh đã đo màu cho Smart Normalize có sẵn serial trong số đo: lấy lại, không phải mở file gốc.
UPDATE photo SET body_serial = (
    SELECT json_extract(a.payload, '$.bodySerial') FROM analysis a
    WHERE a.photo_id = photo.id AND a.kind = 'color' AND a.input_hash = photo.file_hash
      AND json_extract(a.payload, '$.bodySerial') IS NOT NULL
    LIMIT 1
);

-- Ảnh chỉ có JPEG: app không đọc được serial, khỏi thử lại.
UPDATE photo SET body_serial = '' WHERE decode_support = 'preview_only';
CREATE INDEX photo_without_serial ON photo (id) WHERE body_serial IS NULL;
