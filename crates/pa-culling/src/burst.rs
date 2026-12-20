//! Gom burst (05 §4.2): ảnh liền kề theo thời gian, cùng thân máy, đủ giống nhau.

use crate::{CullingPolicy, PhotoSignals};
use pa_ai::cosine;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Số ảnh liền sau được so khi ảnh không có thời điểm chụp.
const UNTIMED_WINDOW: usize = 20;

/// Gom ảnh thành các burst. Trả danh sách nhóm **từ 2 ảnh**, mỗi nhóm là chỉ số vào `photos`
/// theo thứ tự chụp; ảnh không nằm trong nhóm nào là ảnh lẻ. Mỗi ảnh thuộc tối đa một nhóm.
///
/// - Ảnh có thời điểm: nối hai ảnh liền kề khi cách nhau ≤ `max_gap_s` **và** cosine ≥
///   `min_similarity`; chuỗi dài hơn `max_burst` bị cắt dần ở mối nối yếu nhất.
/// - Ảnh thiếu thời điểm: xếp theo đường dẫn, nối trong cửa sổ 20 ảnh khi cosine ≥
///   `min_similarity_untimed`.
///
/// Chi phí: O(n log n) để sắp xếp, cộng một phép cosine mỗi cặp liền kề.
pub fn group_bursts(photos: &[PhotoSignals], policy: &CullingPolicy) -> Vec<Vec<usize>> {
    let mut by_camera: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in photos.iter().enumerate() {
        by_camera.entry(&p.camera).or_default().push(i);
    }
    let mut groups = Vec::new();
    for idx in by_camera.into_values() {
        let (mut timed, mut untimed): (Vec<_>, Vec<_>) =
            idx.into_iter().partition(|&i| photos[i].capture_time.is_some());
        timed.sort_by(|&a, &b| order(&photos[a], &photos[b]));
        untimed.sort_by(|&a, &b| order(&photos[a], &photos[b]));
        groups.extend(group_timed(photos, &timed, policy));
        groups.extend(group_untimed(photos, &untimed, policy));
    }
    groups
}

/// Thứ tự chụp: thời điểm, rồi đường dẫn (EXIF chỉ chính xác tới giây), rồi id.
fn order(a: &PhotoSignals, b: &PhotoSignals) -> Ordering {
    (a.capture_time, &a.path, a.id).cmp(&(b.capture_time, &b.path, b.id))
}

/// Nối chuỗi ảnh liền kề có thời điểm chụp.
fn group_timed(photos: &[PhotoSignals], seq: &[usize], policy: &CullingPolicy) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut chain: Vec<usize> = Vec::new();
    // links[k] = cosine giữa chain[k] và chain[k + 1].
    let mut links: Vec<f32> = Vec::new();
    for &i in seq {
        if let Some(&prev) = chain.last() {
            let gap = photos[i].capture_time.unwrap_or(0) - photos[prev].capture_time.unwrap_or(0);
            let sim = if gap <= policy.max_gap_s {
                cosine(&photos[prev].embedding, &photos[i].embedding)
            } else {
                f32::NEG_INFINITY
            };
            if sim >= policy.min_similarity {
                links.push(sim);
            } else {
                split_long(&chain, &links, policy.max_burst, &mut out);
                chain.clear();
                links.clear();
            }
        }
        chain.push(i);
    }
    split_long(&chain, &links, policy.max_burst, &mut out);
    out
}

/// Thêm `chain` vào `out` (bỏ chuỗi 1 ảnh); dài hơn `max` thì cắt đôi ở mối nối yếu nhất.
fn split_long(chain: &[usize], links: &[f32], max: usize, out: &mut Vec<Vec<usize>>) {
    if chain.len() < 2 {
        return;
    }
    if chain.len() <= max.max(2) {
        out.push(chain.to_vec());
        return;
    }
    let weakest = links
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(k, _)| k);
    split_long(&chain[..=weakest], &links[..weakest], max, out);
    split_long(&chain[weakest + 1..], &links[weakest + 1..], max, out);
}

/// Union-find trong cửa sổ trượt cho ảnh thiếu thời điểm chụp.
fn group_untimed(photos: &[PhotoSignals], seq: &[usize], policy: &CullingPolicy) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..seq.len()).collect();
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for a in 0..seq.len() {
        for b in a + 1..seq.len().min(a + 1 + UNTIMED_WINDOW) {
            if cosine(&photos[seq[a]].embedding, &photos[seq[b]].embedding) >= policy.min_similarity_untimed {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                // Gốc là phần tử đầu, để thứ tự nhóm theo tên file.
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, &i) in seq.iter().enumerate() {
        groups.entry(root(&mut parent, k)).or_default().push(i);
    }
    groups
        .into_values()
        .flat_map(|g| {
            g.chunks(policy.max_burst.max(2))
                .map(<[usize]>::to_vec)
                .collect::<Vec<_>>()
        })
        .filter(|g| g.len() >= 2)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::photo;

    #[test]
    fn needs_both_time_and_similarity() {
        let p = vec![
            photo(1, Some(100), 0.0),
            photo(2, Some(101), 0.1),
            photo(3, Some(103), 0.2),
            photo(4, Some(104), 1.2), // khác cảnh
            photo(5, Some(110), 1.2), // giống nhưng cách 6 s
        ];
        assert_eq!(group_bursts(&p, &CullingPolicy::default()), vec![vec![0, 1, 2]]);
    }

    #[test]
    fn cameras_are_grouped_separately_and_input_order_is_irrelevant() {
        let mut p = vec![
            photo(4, Some(101), 0.0),
            photo(1, Some(100), 0.0),
            photo(3, Some(101), 0.0),
            photo(2, Some(100), 0.0),
        ];
        p[0].camera = "Canon R5".into();
        p[3].camera = "Canon R5".into();
        assert_eq!(
            group_bursts(&p, &CullingPolicy::default()),
            vec![vec![3, 0], vec![1, 2]]
        );
    }

    #[test]
    fn long_chain_is_cut_at_weakest_link() {
        let mut p: Vec<_> = (0..40).map(|i| photo(i, Some(100 + i), 0.0)).collect();
        for q in &mut p[15..] {
            q.embedding = vec![0.3f32.cos(), 0.3f32.sin()];
        }
        let g = group_bursts(&p, &CullingPolicy::default());
        assert_eq!(g.iter().map(Vec::len).collect::<Vec<_>>(), [15, 25]);
    }

    #[test]
    fn untimed_photos_use_stricter_similarity() {
        let p = vec![
            photo(1, None, 0.0),
            photo(2, None, 1.0),
            photo(3, None, 0.1),
            photo(4, None, 0.5), // cosine 0,92 với ảnh 3: chưa đủ 0,95
        ];
        assert_eq!(group_bursts(&p, &CullingPolicy::default()), vec![vec![0, 2]]);
        assert!(group_bursts(&[], &CullingPolicy::default()).is_empty());
    }
}
