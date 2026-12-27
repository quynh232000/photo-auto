-- Mục soát lỗi trước khi giao mà người dùng đã đánh dấu "cố ý" (02-domain: DeliveryException), để lần soát sau
-- không báo lại. Lỗi chỉ dính tới một ảnh thì other_id = photo_id; lỗi của một cặp thì photo_id < other_id.
CREATE TABLE delivery_exception (
    check_kind  TEXT    NOT NULL,
    photo_id    INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
    other_id    INTEGER NOT NULL REFERENCES photo(id) ON DELETE CASCADE,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (check_kind, photo_id, other_id)
) WITHOUT ROWID;
CREATE INDEX delivery_exception_by_other ON delivery_exception (other_id);
