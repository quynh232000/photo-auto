-- Bộ sưu tập (02-domain: Collection): nhóm ảnh có tên do người dùng lập, vd. "Khách chọn". Độc lập với
-- cờ, sao và nhãn màu; một ảnh thuộc nhiều bộ sưu tập được.
CREATE TABLE collection (
    id          INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL UNIQUE,
    created_at  INTEGER NOT NULL
);

CREATE TABLE collection_photo (
    collection_id  INTEGER NOT NULL REFERENCES collection(id) ON DELETE CASCADE,
    photo_id       INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, photo_id)
) WITHOUT ROWID;
CREATE INDEX collection_photo_by_photo ON collection_photo (photo_id);
