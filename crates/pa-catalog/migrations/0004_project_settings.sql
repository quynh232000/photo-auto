-- Thiết lập theo dự án dạng khoá → giá trị JSON (vd. `sidecar.autoWrite` = true).
-- Một bảng key/value chung để thêm thiết lập mới không cần migration; tầng trên định nghĩa
-- khoá và kiểu giá trị, `pa-catalog` chỉ lưu JSON nguyên vẹn.
CREATE TABLE project_setting (
    key         TEXT    PRIMARY KEY,
    value       TEXT    NOT NULL CHECK (json_valid(value)),
    updated_at  INTEGER NOT NULL
);
