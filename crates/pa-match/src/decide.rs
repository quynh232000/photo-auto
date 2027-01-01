//! Từ điểm giống ra kết luận: chắc chắn, cần xem lại, hay không thấy.

/// Điểm từ mức này mới có thể là chắc chắn. Trên ảnh giả lập của một đám cưới, tấm gần giống cao nhất đạt 0,88
/// (`spikes/find-by-image`, bản Rust, 2027-01-01); chưa kiểm bằng ảnh Zalo thật.
const CERTAIN: f32 = 0.90;
/// Ảnh đứng đầu phải hơn ảnh thứ hai từng này, để hai tấm gần y hệt luôn do người dùng chọn.
const CERTAIN_GAP: f32 = 0.05;
/// Dưới mức này coi như không liên quan: cặp ảnh khác nhau thường chỉ đạt 0,05–0,2.
const POSSIBLE: f32 = 0.3;
/// Số ảnh tối đa đưa cho người dùng chọn.
const MAX_CHOICES: usize = 4;

/// Kết luận cho một ảnh khách gửi. Số là vị trí trong danh sách điểm đưa vào [`decide`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Chắc chắn là ảnh này.
    Certain(usize),
    /// Người dùng phải chọn, giống nhất trước.
    Review(Vec<usize>),
    /// Không ảnh nào đủ giống.
    Missing,
}

/// Kết luận từ điểm giống của từng ứng viên.
pub fn decide(scores: &[f32]) -> Decision {
    let mut order: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] >= POSSIBLE).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    let Some(&first) = order.first() else {
        return Decision::Missing;
    };
    let second = order.get(1).map_or(0.0, |&i| scores[i]);
    if scores[first] >= CERTAIN && scores[first] - second >= CERTAIN_GAP {
        return Decision::Certain(first);
    }
    order.truncate(MAX_CHOICES);
    Decision::Review(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_winner_is_certain() {
        assert_eq!(decide(&[0.1, 0.93, 0.6]), Decision::Certain(1));
        assert_eq!(decide(&[0.91, 0.93]), Decision::Review(vec![1, 0]));
        assert_eq!(decide(&[0.1, 0.88]), Decision::Review(vec![1]));
        assert_eq!(decide(&[0.1, 0.2]), Decision::Missing);
        assert_eq!(decide(&[]), Decision::Missing);
        assert_eq!(decide(&[0.5, 0.4, 0.45, 0.35, 0.6]), Decision::Review(vec![4, 0, 2, 1]));
    }
}
