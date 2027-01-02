//! `pa-retouch`: làm mịn da tự nhiên và xoá vật thể cho ảnh chân dung, ảnh cưới (05-pipeline-spec §6).
//!
//! **Làm mịn da.** Đầu vào là ảnh làm việc Rec.2020 tuyến tính, các khuôn mặt (YuNet) và xác suất da (`pa_ai::SkinCoverage`).
//! Đầu ra là một [`pa_color::SkinMap`]: lượng đổi sáng và đổi màu của từng điểm ở độ mạnh tối đa. Preview và bản
//! xuất cùng nhân bản đồ này, nên kéo thanh trượt không phải tính lại gì.
//!
//! **Bóp eo.** Đầu vào là đường ngang eo người dùng kéo; đầu ra cũng là một [`pa_color::Patch`].
//!
//! **Xoá vật thể.** Đầu vào là các nét cọ của người dùng và ảnh cỡ gốc; đầu ra là các [`pa_color::Patch`]. Crate này
//! không gọi AI: bên gọi đưa vào hàm chạy model.
//!
//! | Module | Nội dung |
//! |---|---|
//! | `grid` | [`LinearGrid`]: ảnh thu nhỏ theo diện tích, lưới mà bản đồ được tính trên đó |
//! | `mask` | xác suất da → mask 0..1: chọn ngưỡng, chừa mắt, lông mày và môi (nội bộ) |
//! | `blur` | lọc trung bình có trọng số, song song, chi phí không phụ thuộc bán kính (nội bộ) |
//! | `smooth` | [`build_skin_map`]: tách lớp theo cỡ mặt, bỏ loang sáng tối và loang màu |
//! | `file` | [`read_map`], [`write_map`], [`read_person`], [`write_person`]: bản đồ da và mask người trong cache của dự án, dạng PNG |
//! | `brush` | nét cọ → vùng cần xoá theo điểm ảnh: gom nét gần nhau, nới mép, viền mềm (nội bộ) |
//! | `detail` | chọn chỗ lấy chi tiết và hạt nhiễu thật cho từng điểm của vùng dựng lại (nội bộ) |
//! | `inpaint` | [`build_patches`]: khung quanh vật → model → ghép chi tiết ở cỡ gốc → miếng vá |
//! | `waist` | [`build_waist_base`]: tách người, dựng nền sau lưng; [`reshape`]: bóp eo theo thanh trượt (05 §7) |
//! | `person` | [`build_person_mask`]: mask mọi người trong ảnh, cho phần chỉnh riêng Người và Nền (05 §2.1) |
//! | `patch_file` | [`read_patches`], [`write_patches`]: miếng vá trong cache của dự án |

mod blur;
mod brush;
mod detail;
mod file;
mod grid;
mod inpaint;
mod mask;
mod patch_file;
mod person;
mod smooth;
mod waist;

pub use file::{read_map, read_person, write_map, write_person};
pub use grid::{GRID_EDGE, LinearGrid};
pub use inpaint::{PATCH_VERSION, affects, build_patches};
pub use patch_file::{read_patches, write_patches};
pub use person::{PERSON_VERSION, build_person_mask, person_share};
pub use smooth::{MAP_VERSION, build_skin_map};
pub use waist::{WAIST_VERSION, build_waist_base, edge_is_unclear, reshape};
