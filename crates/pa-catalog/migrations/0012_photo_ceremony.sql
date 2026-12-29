-- Phần lễ của từng ảnh (02-domain: Ceremony), vd. Vu quy hay Rước dâu. Danh sách phần nằm ở project_setting; bảng này
-- chỉ giữ id của phần. Gắn với ảnh chứ không với cảnh: id cảnh đổi khi cân lại, tách hay gộp, còn nhãn phải ở lại.
CREATE TABLE photo_ceremony (
    photo_id     INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE,
    ceremony_id  TEXT    NOT NULL
);
