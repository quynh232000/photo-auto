-- AI Culling (02-domain: BurstGroup, QualityScore; 05 §4.2-4.3). Hai bảng này là kết quả suy ra từ
-- `analysis`, được thay toàn bộ mỗi lần lọc; cờ của ảnh vẫn nằm ở photo.flag.

-- Nhóm ảnh chụp liên tiếp. id = id ảnh đầu nhóm, nên giữ nguyên khi lọc lại mà nhóm không đổi.
CREATE TABLE burst_group (
    id             INTEGER PRIMARY KEY,
    best_photo_id  INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE
);

-- Điểm và đề xuất của từng ảnh.
--   * overall: điểm tổng 0..1; detail: JSON điểm thành phần + lý do (pa-culling định nghĩa);
--   * suggestion: điều AI đề xuất, kể cả khi không được áp vì người dùng đã tự quyết định;
--   * scorer_ref: phiên bản thuật toán ('pa-culling@N').
CREATE TABLE quality_score (
    photo_id    INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE,
    burst_id    INTEGER REFERENCES burst_group(id) ON DELETE SET NULL,
    overall     REAL    NOT NULL,
    suggestion  TEXT    NOT NULL CHECK (suggestion IN ('none', 'pick', 'reject')),
    detail      TEXT    NOT NULL CHECK (json_valid(detail)),
    scorer_ref  TEXT    NOT NULL
);
CREATE INDEX quality_score_by_burst ON quality_score (burst_id);

-- Từ đây flag_source = 'user' nghĩa là "người dùng đã quyết định" (kể cả quyết định bỏ cờ), còn
-- 'ai' là "chưa có quyết định của người dùng". Trước đây mọi ảnh chưa gắn cờ đều mang 'user' theo
-- mặc định cột, nên chuyển chúng về 'ai'.
UPDATE photo SET flag_source = 'ai' WHERE flag = 'none';
