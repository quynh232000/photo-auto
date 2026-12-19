-- Nhóm job (02-domain: Job): một việc người dùng thấy như một (vd. một lô xuất) gồm nhiều job
-- con, mỗi job một ảnh. Nhóm cho phép tạm dừng / huỷ / đếm tiến độ cả lô, và bền qua lần mở app.
CREATE TABLE job_group (
    id          INTEGER PRIMARY KEY,
    kind        TEXT    NOT NULL,                                  -- loại nhóm, vd. 'export'
    meta        TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(meta)), -- dữ liệu riêng của loại nhóm
    paused      INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1)),   -- 1 = không nhận job mới của nhóm
    created_at  INTEGER NOT NULL,                                  -- Unix ms
    updated_at  INTEGER NOT NULL
);
CREATE INDEX job_group_by_kind ON job_group (kind, id);

-- Job thuộc nhóm nào (NULL = job lẻ). Xoá nhóm thì xoá luôn job con.
ALTER TABLE job ADD COLUMN group_id INTEGER REFERENCES job_group (id) ON DELETE CASCADE;
-- Kết quả JSON do handler ghi khi xong (vd. {"outcome":"skipped"} hoặc đường dẫn file xuất).
ALTER TABLE job ADD COLUMN result TEXT CHECK (result IS NULL OR json_valid(result));

CREATE INDEX job_by_group ON job (group_id, status) WHERE group_id IS NOT NULL;
