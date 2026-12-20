-- Kết quả phân tích AI thô (02-domain: Analysis; 05 §4.1), dùng lại cho culling và normalize.
-- Một hàng = một loại kết quả của một ảnh theo một model:
--   * kind: 'faces' (bbox + điểm mốc + độ nét mặt), 'embedding' (vector), 'quality' (độ nét, mờ,
--     phơi sáng); thêm loại mới không cần migration;
--   * model_ref: 'tên@version' (vd. 'yunet@2023mar'); đổi model thì hàng cũ thành "cũ" và phân
--     tích lại (bất biến 6), không ghi đè kết quả của model khác;
--   * input_hash: băm của đầu vào đã phân tích (hiện là photo.file_hash); lệch thì kết quả cũ;
--   * payload: JSON nhỏ; data: khối nhị phân tuỳ loại (embedding: f16 little-endian).
CREATE TABLE analysis (
    photo_id    INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL,
    model_ref   TEXT    NOT NULL,
    input_hash  TEXT    NOT NULL,
    payload     TEXT    NOT NULL CHECK (json_valid(payload)),
    data        BLOB,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (photo_id, kind, model_ref)
) WITHOUT ROWID;
-- Đọc mọi kết quả một loại (vd. mọi embedding để gom burst).
CREATE INDEX analysis_by_kind ON analysis (kind, model_ref);
