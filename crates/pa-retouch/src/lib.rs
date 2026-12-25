//! `pa-retouch`: làm mịn da tự nhiên cho ảnh chân dung và ảnh cưới (05-pipeline-spec §6.1).
//!
//! Đầu vào là ảnh làm việc Rec.2020 tuyến tính, các khuôn mặt (YuNet) và xác suất da (`pa_ai::SkinCoverage`).
//! Đầu ra là một [`pa_color::SkinMap`]: lượng đổi sáng và đổi màu của từng điểm ở độ mạnh tối đa. Preview và bản
//! xuất cùng nhân bản đồ này, nên kéo thanh trượt không phải tính lại gì.
//!
//! | Module | Nội dung |
//! |---|---|
//! | `grid` | [`LinearGrid`]: ảnh thu nhỏ theo diện tích, lưới mà bản đồ được tính trên đó |
//! | `mask` | xác suất da → mask 0..1: chọn ngưỡng, chừa mắt, lông mày và môi (nội bộ) |
//! | `blur` | lọc trung bình có trọng số, song song, chi phí không phụ thuộc bán kính (nội bộ) |
//! | `smooth` | [`build_skin_map`]: tách lớp theo cỡ mặt, bỏ loang sáng tối và loang màu |
//! | `file` | [`read_map`], [`write_map`]: bản đồ trong cache của dự án, dạng PNG |

mod blur;
mod file;
mod grid;
mod mask;
mod smooth;

pub use file::{read_map, write_map};
pub use grid::{GRID_EDGE, LinearGrid};
pub use smooth::{MAP_VERSION, build_skin_map};
