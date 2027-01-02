-- Dấu "đã chỉnh" (02-domain) của từng ảnh, để Thư viện đánh dấu và lọc mà không phải đọc recipe của cả dự án. App tính
-- dấu này lúc lưu recipe, vì catalog không đọc nội dung recipe.
--   * NULL = recipe lưu trước migration này, app tính bổ sung khi mở dự án;
--   * 0    = chưa chỉnh, hoặc mới chỉ được cân tự động theo cảnh;
--   * 1    = người dùng đã chỉnh.
ALTER TABLE edit_recipe ADD COLUMN edited INTEGER CHECK (edited IN (0, 1));
CREATE INDEX edit_recipe_edited ON edit_recipe (photo_id) WHERE edited = 1;
CREATE INDEX edit_recipe_unmarked ON edit_recipe (photo_id) WHERE edited IS NULL;
