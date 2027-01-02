//! Kiểu dữ liệu domain lưu trong catalog (02-domain: Project, Source, Photo, EditRecipe,
//! EditHistory). Tên trường khớp cột SQL; enum lưu dạng TEXT (xem `migrations/0001_init.sql`).
//! Mọi kiểu `Serialize` để chuyển thẳng lên UI qua lệnh Tauri (camelCase).

use serde::{Deserialize, Serialize};

/// Định danh ảnh trong một catalog (không dùng chung giữa các catalog).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct PhotoId(pub i64);

/// Định danh thư mục nguồn trong một catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct SourceId(pub i64);

/// Định danh bộ sưu tập trong một catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct CollectionId(pub i64);

/// Bộ sưu tập: nhóm ảnh có tên do người dùng lập.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    /// Định danh.
    pub id: CollectionId,
    /// Tên, duy nhất trong dự án.
    pub name: String,
    /// Thời điểm tạo (Unix ms).
    pub created_at: i64,
    /// Số ảnh.
    pub photo_count: i64,
}

/// Thông tin dự án (một catalog = một dự án).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// Tên dự án do người dùng đặt.
    pub name: String,
    /// Thời điểm tạo (Unix ms).
    pub created_at: i64,
}

/// Thư mục nguồn đã nhập.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// Định danh.
    pub id: SourceId,
    /// Đường dẫn tuyệt đối (UTF-8).
    pub path: String,
    /// Thời điểm thêm (Unix ms).
    pub added_at: i64,
}

/// Cờ chọn/loại của ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// Chưa đánh cờ.
    #[default]
    None,
    /// Chọn.
    Pick,
    /// Loại.
    Reject,
}

/// Ai quyết định cờ của ảnh (để AI không đè lựa chọn của người dùng). Ảnh mới nhập mang `Ai`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum FlagSource {
    /// Người dùng đã quyết định, kể cả quyết định bỏ cờ.
    #[default]
    User,
    /// Chưa có quyết định của người dùng: cờ (nếu có) do AI culling đặt và được thay tự do.
    Ai,
}

/// Nhãn màu (như Lightroom).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ColorLabel {
    /// Không nhãn.
    #[default]
    None,
    /// Đỏ.
    Red,
    /// Vàng.
    Yellow,
    /// Lục.
    Green,
    /// Lam.
    Blue,
    /// Tím.
    Purple,
}

/// Mức hỗ trợ giải mã của ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum DecodeSupport {
    /// Giải mã RAW đầy đủ (develop, xuất).
    #[default]
    Full,
    /// Chỉ có ảnh nhúng/JPEG (máy chưa hỗ trợ, sRAW…): gắn nhãn "chưa hỗ trợ develop".
    PreviewOnly,
}

/// Dữ liệu một ảnh khi nhập (do bước quét + `pa-raw` tạo ra).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct NewPhoto {
    /// Đường dẫn file gốc (UTF-8, tuyệt đối). Duy nhất trong catalog.
    pub source_path: String,
    /// JPEG cùng tên đi kèm RAW, nếu có.
    pub sidecar_jpeg_path: Option<String>,
    /// Băm nhận dạng file (xxh3 của phần đầu file + kích thước + mtime, dạng hex).
    pub file_hash: String,
    /// Kích thước file (byte).
    pub file_size: i64,
    /// Hãng máy.
    pub camera_make: String,
    /// Dòng máy.
    pub camera_model: String,
    /// Serial thân máy; `Some("")` nếu file không ghi, `None` nếu chưa đọc.
    pub body_serial: Option<String>,
    /// Ống kính.
    pub lens: String,
    /// Thời điểm chụp (Unix giây, giờ máy ảnh).
    pub capture_time: Option<i64>,
    /// ISO.
    pub iso: Option<f64>,
    /// Tốc độ màn trập (giây).
    pub shutter_s: Option<f64>,
    /// Khẩu độ (số f).
    pub aperture: Option<f64>,
    /// Tiêu cự (mm).
    pub focal_mm: Option<f64>,
    /// Chiều rộng cảm biến/ảnh (px, trước khi xoay).
    pub width: i64,
    /// Chiều cao (px, trước khi xoay).
    pub height: i64,
    /// EXIF Orientation (1–8).
    pub orientation: i64,
    /// Mức hỗ trợ giải mã.
    pub decode_support: DecodeSupport,
}

/// Một ảnh trong catalog.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    /// Định danh.
    pub id: PhotoId,
    /// Thư mục nguồn chứa ảnh.
    pub source_id: SourceId,
    /// Đường dẫn file gốc (bất biến sau khi nhập; chuyển file thì phải relink).
    pub source_path: String,
    /// JPEG đi kèm, nếu có.
    pub sidecar_jpeg_path: Option<String>,
    /// Băm nhận dạng file.
    pub file_hash: String,
    /// Kích thước file (byte).
    pub file_size: i64,
    /// Hãng máy.
    pub camera_make: String,
    /// Dòng máy.
    pub camera_model: String,
    /// Serial thân máy; `Some("")` nếu file không ghi, `None` nếu chưa đọc (ảnh nhập trước khi có cột này).
    pub body_serial: Option<String>,
    /// Ống kính.
    pub lens: String,
    /// Thời điểm chụp (Unix giây), đã cộng độ lệch giờ của máy ([`crate::CameraBody::offset_s`]).
    pub capture_time: Option<i64>,
    /// Độ lệch giờ (giây) đang nằm trong `capture_time`; giờ ghi trong file = `capture_time - clock_offset_s`.
    pub clock_offset_s: i64,
    /// ISO.
    pub iso: Option<f64>,
    /// Tốc độ màn trập (giây).
    pub shutter_s: Option<f64>,
    /// Khẩu độ.
    pub aperture: Option<f64>,
    /// Tiêu cự (mm).
    pub focal_mm: Option<f64>,
    /// Chiều rộng (px).
    pub width: i64,
    /// Chiều cao (px).
    pub height: i64,
    /// EXIF Orientation (1–8).
    pub orientation: i64,
    /// Cờ.
    pub flag: Flag,
    /// Ai đặt cờ.
    pub flag_source: FlagSource,
    /// Số sao (0–5).
    pub rating: i64,
    /// Nhãn màu.
    pub color_label: ColorLabel,
    /// Mức hỗ trợ giải mã.
    pub decode_support: DecodeSupport,
    /// Thời điểm nhập (Unix ms).
    pub imported_at: i64,
    /// Người dùng đã chỉnh ảnh này; mới chỉ được cân tự động theo cảnh thì chưa tính.
    pub edited: bool,
}

impl Photo {
    /// Chiều rộng và chiều cao (px) sau khi xoay ảnh theo EXIF.
    pub fn upright_size(&self) -> (i64, i64) {
        // EXIF 5–8 xoay 90°: rộng và cao đổi chỗ so với cảm biến.
        if self.orientation >= 5 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// Khoá thân máy (hãng, dòng máy, serial): hai ảnh cùng khoá là cùng một máy chụp. Thiếu serial thì các máy
    /// cùng dòng chung một khoá.
    pub fn camera_key(&self) -> String {
        let serial = self.body_serial.as_deref().unwrap_or_default();
        format!("{} {} {serial}", self.camera_make, self.camera_model)
    }
}

/// Bộ lọc lưới ảnh. Trường `None` = không lọc theo tiêu chí đó.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoFilter {
    /// Chỉ ảnh có cờ này.
    pub flag: Option<Flag>,
    /// Bỏ ảnh có cờ này, vd. `Reject` để lấy mọi ảnh còn dùng.
    pub exclude_flag: Option<Flag>,
    /// Chỉ ảnh có số sao ≥ giá trị này.
    pub min_rating: Option<i64>,
    /// Chỉ ảnh có nhãn màu này.
    pub color_label: Option<ColorLabel>,
    /// Chỉ ảnh thuộc thư mục nguồn này.
    pub source_id: Option<SourceId>,
    /// Chỉ ảnh người dùng đã chỉnh (`true`) hoặc chưa chỉnh (`false`), theo [`Photo::edited`].
    pub edited: Option<bool>,
    /// Chỉ ảnh đã chấm có điểm tổng ≥ giá trị này (0..1).
    pub min_score: Option<f64>,
    /// Chỉ ảnh thuộc bộ sưu tập này.
    pub collection_id: Option<CollectionId>,
    /// Thu gọn nhóm chụp liên tiếp: ẩn ảnh không phải tốt nhất nhóm, trừ ảnh đã Pick. Bỏ qua khi
    /// có lọc cờ hoặc bộ sưu tập (người dùng đang tìm đích danh những ảnh đó).
    pub collapse_bursts: bool,
}

/// Phân trang theo vị trí. `limit` bị kẹp trong 1..=5000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Page {
    /// Bỏ qua bao nhiêu ảnh đầu.
    pub offset: i64,
    /// Lấy tối đa bao nhiêu ảnh.
    pub limit: i64,
}

/// Recipe đã lưu của một ảnh (JSON theo 05 §3; `pa-catalog` không diễn giải nội dung).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRecipe {
    /// Phiên bản schema của JSON recipe.
    pub schema_version: i64,
    /// Phiên bản engine màu đã tạo recipe (để biết khi nào cần chuyển đổi).
    pub engine_version: String,
    /// Nội dung recipe.
    pub recipe: serde_json::Value,
    /// Thời điểm lưu (Unix ms).
    pub updated_at: i64,
}

/// Một mục lịch sử chỉnh (không kèm nội dung recipe, để liệt kê nhanh).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// Thứ tự trong lịch sử của ảnh (bắt đầu từ 1).
    pub seq: i64,
    /// Nhãn thao tác (vd. "Phơi sáng +0,3", "Áp preset Cưới 01").
    pub label: String,
    /// Thời điểm (Unix ms).
    pub created_at: i64,
}
