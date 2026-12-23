-- Smart Normalize (02-domain: SceneCluster, NormalizeAdjust; 05 §5): cảnh và giá trị từng ảnh.
-- Giá trị cuối cùng nằm ở edit_recipe.recipe.normalize; hai bảng này giữ phần máy tính ra và phần
-- người dùng chỉnh cho cả cảnh, để chỉnh lại hay chạy lại mà không cộng dồn sai.

-- Một cảnh = nhóm ảnh chụp dưới cùng một ánh sáng.
--   * id = id nhỏ nhất trong các ảnh của cảnh, nên giữ nguyên khi chạy lại mà cảnh không đổi;
--   * mired, tint: nguồn sáng ước lượng (mired = 1e6 / Kelvin); ev: bù sáng trung vị;
--   * confidence: 0..1; detail: JSON lý do cần duyệt + số liệu (pa-normalize định nghĩa);
--   * locked: 1 = chạy lại không đụng tới cảnh này;
--   * user_*: phần người dùng chỉnh thêm cho cả cảnh (warmth: mired, dương = ấm hơn);
--   * solver_ref: phiên bản thuật toán ('normalize-stat@N').
CREATE TABLE scene (
    id           INTEGER PRIMARY KEY,
    mired        REAL    NOT NULL,
    tint         REAL    NOT NULL,
    ev           REAL    NOT NULL,
    confidence   REAL    NOT NULL,
    detail       TEXT    NOT NULL CHECK (json_valid(detail)),
    locked       INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1)),
    user_ev      REAL    NOT NULL DEFAULT 0,
    user_warmth  REAL    NOT NULL DEFAULT 0,
    user_tint    REAL    NOT NULL DEFAULT 0,
    solver_ref   TEXT    NOT NULL,
    updated_at   INTEGER NOT NULL
);

-- Ảnh thuộc cảnh nào (tối đa một, bất biến 4) và giá trị máy tính cho riêng ảnh đó, chưa cộng
-- phần user_* của cảnh: ev (EV), temp (Kelvin), tint theo đúng nghĩa của recipe.normalize.
CREATE TABLE scene_photo (
    photo_id  INTEGER PRIMARY KEY REFERENCES photo(id) ON DELETE CASCADE,
    scene_id  INTEGER NOT NULL REFERENCES scene(id) ON DELETE CASCADE,
    ev        REAL    NOT NULL,
    temp      REAL    NOT NULL,
    tint      REAL    NOT NULL
);
CREATE INDEX scene_photo_by_scene ON scene_photo (scene_id);
