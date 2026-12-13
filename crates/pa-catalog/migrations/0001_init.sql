-- Schema v1 của catalog dự án (Phase 1): dự án, thư mục nguồn, ảnh, recipe, lịch sử chỉnh.
-- Quy ước:
--   * thời gian: Unix mili giây (INTEGER), trừ capture_time là Unix giây theo giờ máy ảnh;
--   * enum lưu TEXT có CHECK (dễ đọc khi gỡ lỗi, thêm giá trị bằng migration mới);
--   * đường dẫn: chuỗi UTF-8 tuyệt đối, đúng như hệ điều hành trả về;
--   * không sửa file migration đã phát hành, chỉ thêm file mới (0002_..., 0003_...).

-- Một catalog = một dự án: bảng luôn có đúng một hàng (id = 1).
CREATE TABLE project (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    name        TEXT    NOT NULL,
    created_at  INTEGER NOT NULL
);

-- Thư mục nguồn người dùng đã nhập (chỉ đọc, không bao giờ ghi vào).
CREATE TABLE source (
    id        INTEGER PRIMARY KEY,
    path      TEXT    NOT NULL UNIQUE,
    added_at  INTEGER NOT NULL
);

-- Ảnh: một file gốc (RAW hoặc JPEG; RAW+JPEG cùng tên gộp làm một, JPEG ở sidecar_jpeg_path).
CREATE TABLE photo (
    id                 INTEGER PRIMARY KEY,
    source_id          INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
    source_path        TEXT    NOT NULL UNIQUE,
    sidecar_jpeg_path  TEXT,
    file_hash          TEXT    NOT NULL,
    file_size          INTEGER NOT NULL,
    camera_make        TEXT    NOT NULL DEFAULT '',
    camera_model       TEXT    NOT NULL DEFAULT '',
    lens               TEXT    NOT NULL DEFAULT '',
    capture_time       INTEGER,
    iso                REAL,
    shutter_s          REAL,
    aperture           REAL,
    focal_mm           REAL,
    width              INTEGER NOT NULL,
    height             INTEGER NOT NULL,
    orientation        INTEGER NOT NULL DEFAULT 1 CHECK (orientation BETWEEN 1 AND 8),
    flag               TEXT    NOT NULL DEFAULT 'none'  CHECK (flag IN ('none', 'pick', 'reject')),
    flag_source        TEXT    NOT NULL DEFAULT 'user'  CHECK (flag_source IN ('user', 'ai')),
    rating             INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),
    color_label        TEXT    NOT NULL DEFAULT 'none'
                       CHECK (color_label IN ('none', 'red', 'yellow', 'green', 'blue', 'purple')),
    decode_support     TEXT    NOT NULL DEFAULT 'full' CHECK (decode_support IN ('full', 'preview_only')),
    imported_at        INTEGER NOT NULL
);
-- Lưới mặc định sắp theo thời điểm chụp; ảnh không có thời điểm xếp theo id.
CREATE INDEX photo_by_capture ON photo (capture_time, id);
CREATE INDEX photo_by_flag ON photo (flag, rating);
CREATE INDEX photo_by_source ON photo (source_id);

-- Recipe hiện tại của ảnh (ADR-04: SQLite là nguồn sự thật). JSON theo 05 §3.
CREATE TABLE edit_recipe (
    photo_id        INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE,
    schema_version  INTEGER NOT NULL,
    engine_version  TEXT    NOT NULL,
    recipe          TEXT    NOT NULL CHECK (json_valid(recipe)),
    updated_at      INTEGER NOT NULL
);

-- Lịch sử chỉnh: mỗi lần lưu recipe thêm một bản chụp, seq tăng dần theo ảnh.
CREATE TABLE edit_history (
    id          INTEGER PRIMARY KEY,
    photo_id    INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
    seq         INTEGER NOT NULL,
    label       TEXT    NOT NULL,
    recipe      TEXT    NOT NULL CHECK (json_valid(recipe)),
    created_at  INTEGER NOT NULL,
    UNIQUE (photo_id, seq)
);
