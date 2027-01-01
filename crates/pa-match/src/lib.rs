//! `pa-match`: so **ảnh khách gửi** (đã nén, đổi màu, cắt, chụp màn hình) với ảnh trong dự án để tìm đúng ảnh gốc
//! (02-domain W6b; 06-feature-ideas §3).
//!
//! Embedding chỉ đủ để lấy danh sách ứng viên vì hay nhầm giữa các tấm gần giống. Crate này làm phần còn lại:
//!
//! 1. [`trim_border`]: cắt viền phẳng của ảnh chụp màn hình.
//! 2. [`Query::coarse`]: thử nhiều cỡ (và vài góc xoay) trên ảnh nhỏ để biết ảnh khách nằm ở đâu trong ảnh gốc.
//! 3. [`Query::verify`]: chỉnh tinh phép biến đổi rồi chấm điểm giống từng chi tiết, không phụ thuộc màu.
//! 4. [`decide`]: chắc chắn, cần xem lại hay không thấy.
//!
//! Tính toán thuần và tất định, không đọc file. Cách làm và ngưỡng lấy từ `spikes/find-by-image`.
//!
//! | Module | Nội dung |
//! |---|---|
//! | `affine` | [`Affine`]: phép biến đổi 2×3 |
//! | `plane` | ảnh xám `f32`, làm mờ, chuẩn hoá tương phản cục bộ |
//! | `trim` | [`trim_border`] |
//! | `coarse` | dò thô bằng tương quan chuẩn hoá |
//! | `refine` | chỉnh tinh bằng ECC |
//! | `score` | điểm giống sau khi căn khớp |
//! | `query` | [`Query`]: ghép các bước cho một ảnh khách gửi |
//! | `decide` | [`decide`], [`Decision`] và các ngưỡng |

mod affine;
mod coarse;
mod decide;
mod plane;
mod query;
mod refine;
mod score;
mod trim;

pub use affine::Affine;
pub use coarse::CoarseFit;
pub use decide::{Decision, decide};
pub use query::{LIBRARY_EDGE, Query};
pub use trim::{Rect, trim_border};
