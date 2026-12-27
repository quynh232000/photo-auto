//! Tìm mọi khuôn mặt của một người trong cả bộ ảnh (05 §6.1), từ vector của module `identity`.
//!
//! 1. **Gom mặt rõ:** gộp dần hai nhóm giống nhau nhất (trung bình mọi cặp) cho tới khi dưới [`SAME_PERSON`]. Hai mặt
//!    trong cùng một ảnh là hai người, nên hai nhóm có chung ảnh không bao giờ gộp.
//! 2. **Gán mặt khó** (quay ngang, nhỏ) cho người giống nhất, cặp giống hơn được gán trước, mỗi ảnh một mặt mỗi người.
//!
//! Những gì người dùng đã xác nhận ([`KnownPerson`]) là ràng buộc cứng của cả hai bước.
//!
//! Ngưỡng đo trên một đám cưới thật (`spikes/face-identity`): 2 mặt sai trên 385 mặt của bốn người chính.

/// Độ giống tối thiểu để coi là cùng một người.
pub const SAME_PERSON: f32 = 0.35;
/// Dưới mức này thì không đáng để hỏi người dùng.
const MAYBE: f32 = 0.3;
/// Số mặt "có thể là người này" tối đa.
const MAX_MAYBE: usize = 28;
/// Nhóm mặt rõ phải có từ chừng này mặt mới được nhận thêm mặt khó.
const MIN_GROUP: usize = 3;
/// Số mặt rõ tối đa đem gom, giống người cần tìm nhất trước: bảng độ giống khi đó là 64 MB.
const MAX_CLEAR: usize = 4000;

/// Một khuôn mặt của bộ ảnh.
#[derive(Debug, Clone, Copy)]
pub struct FaceVector<'a> {
    /// Ảnh chứa mặt này.
    pub photo: i64,
    /// Mặt nhìn rõ ([`crate::clearly_seen`]).
    pub clear: bool,
    /// Vector đã chuẩn hoá L2; mọi mặt cùng số chiều.
    pub vector: &'a [f32],
}

/// Một người mà người dùng đã xác nhận. Các số là vị trí trong danh sách mặt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownPerson {
    /// Các mặt đúng là người này. Một mặt chỉ thuộc về một người.
    pub faces: Vec<usize>,
    /// Các mặt đã bị bỏ ra: không bao giờ là người này.
    pub not: Vec<usize>,
}

/// Kết quả của [`find_person`]: vị trí mặt và độ giống người đó (cosine với mặt trung bình), giống nhất trước.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PersonFaces {
    /// Các mặt được coi là người này, gồm cả mặt đem hỏi.
    pub sure: Vec<(usize, f32)>,
    /// Các mặt hơi giống, để người dùng tự quyết; mỗi ảnh tối đa một mặt. Không gồm ảnh đã có
    /// người này và mặt đã rõ là của người khác.
    pub maybe: Vec<(usize, f32)>,
}

/// Tích vô hướng. Cộng theo 16 làn để trình biên dịch dùng được SIMD.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a, a_rest) = a.as_chunks::<16>();
    let (b, b_rest) = b.as_chunks::<16>();
    let mut lanes = [0.0f32; 16];
    for (x, y) in a.iter().zip(b) {
        for i in 0..16 {
            lanes[i] += x[i] * y[i];
        }
    }
    lanes.iter().sum::<f32>() + a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum::<f32>()
}

/// Các mặt được coi là một người.
#[derive(Debug, Default)]
struct Group {
    faces: Vec<usize>,
    /// Vị trí trong danh sách người đã xác nhận.
    known: Option<usize>,
}

impl Group {
    /// Tổng các vector của nhóm.
    fn sum(&self, faces: &[FaceVector<'_>]) -> Vec<f32> {
        let mut sum = vec![0.0; faces.first().map_or(0, |f| f.vector.len())];
        for &i in &self.faces {
            sum.iter_mut().zip(faces[i].vector).for_each(|(s, v)| *s += v);
        }
        sum
    }

    /// Mặt trung bình, độ dài 1.
    fn center(&self, faces: &[FaceVector<'_>]) -> Vec<f32> {
        let mut center = self.sum(faces);
        crate::embedding::l2_normalize(&mut center);
        center
    }
}

/// Tìm mọi mặt của người có mặt thứ `of`.
///
/// - `faces`: mọi mặt của bộ ảnh.
/// - `known`: những người đã xác nhận.
///
/// Thuần CPU, một luồng: khoảng 20 ms với 1000 mặt, vài giây khi chạm trần số mặt rõ. Gọi ngoài luồng async.
///
/// # Panics
/// Khi `of` hoặc một vị trí trong `known` nằm ngoài `faces`.
pub fn find_person(faces: &[FaceVector<'_>], known: &[KnownPerson], of: usize) -> PersonFaces {
    let mut owner: Vec<Option<usize>> = vec![None; faces.len()];
    for (p, person) in known.iter().enumerate() {
        person.faces.iter().for_each(|&i| owner[i] = Some(p));
    }
    let banned = |face: usize, group: &Group| group.known.is_some_and(|p| known[p].not.contains(&face));

    let mut groups: Vec<Group> = (0..known.len())
        .map(|p| Group {
            faces: (0..faces.len()).filter(|&i| owner[i] == Some(p)).collect(),
            known: Some(p),
        })
        .filter(|g| !g.faces.is_empty())
        .collect();
    let mut clear: Vec<usize> = (0..faces.len())
        .filter(|&i| faces[i].clear && owner[i].is_none())
        .collect();
    if clear.len() > MAX_CLEAR {
        let near = |i: usize| dot(faces[i].vector, faces[of].vector);
        clear.sort_by_cached_key(|&i| std::cmp::Reverse((near(i) * 1e6) as i32));
        clear.truncate(MAX_CLEAR);
    }
    groups.extend(clear.into_iter().map(|i| Group {
        faces: vec![i],
        known: None,
    }));
    let mut groups = merge(faces, groups, |a, b| {
        let same_photo = a
            .faces
            .iter()
            .any(|&i| b.faces.iter().any(|&j| faces[i].photo == faces[j].photo));
        (a.known.is_some() && b.known.is_some())
            || same_photo
            || a.faces.iter().any(|&i| banned(i, b))
            || b.faces.iter().any(|&i| banned(i, a))
    });
    groups.retain(|g| g.known.is_some() || g.faces.len() >= MIN_GROUP || g.faces.contains(&of));
    attach(faces, &owner, &mut groups, banned);

    let person = groups.iter().find(|g| g.faces.contains(&of));
    let alone = Group {
        faces: vec![of],
        known: None,
    };
    let person = person.unwrap_or(&alone);
    let center = person.center(faces);
    let mut scored: Vec<(usize, f32)> = (0..faces.len()).map(|i| (i, dot(faces[i].vector, &center))).collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut photos: std::collections::HashSet<i64> = person.faces.iter().map(|&i| faces[i].photo).collect();
    // Nhóm từng đứng chung ảnh với người này chắc chắn là người khác, dù mặt có giống (chị em, mẹ con). Nhóm chưa từng
    // đứng chung thì có thể là chính người này bị tách ra, nên vẫn đem hỏi.
    let others: std::collections::HashSet<usize> = groups
        .iter()
        .filter(|g| !g.faces.contains(&of))
        .filter(|g| {
            (g.known.is_some() && person.known.is_some()) || g.faces.iter().any(|&i| photos.contains(&faces[i].photo))
        })
        .flat_map(|g| g.faces.iter().copied())
        .collect();
    let mut maybe = Vec::new();
    for &(i, score) in &scored {
        if score < MAYBE || maybe.len() == MAX_MAYBE {
            break;
        }
        if owner[i].is_none() && !others.contains(&i) && !banned(i, person) && photos.insert(faces[i].photo) {
            maybe.push((i, score));
        }
    }
    let mine: std::collections::HashSet<usize> = person.faces.iter().copied().collect();
    scored.retain(|(i, _)| mine.contains(i));
    PersonFaces { sure: scored, maybe }
}

/// Bước 1: gộp dần hai nhóm giống nhau nhất, trừ các cặp `apart`.
fn merge(faces: &[FaceVector<'_>], mut groups: Vec<Group>, apart: impl Fn(&Group, &Group) -> bool) -> Vec<Group> {
    let n = groups.len();
    let sums: Vec<Vec<f32>> = groups.iter().map(|g| g.sum(faces)).collect();
    let mut size: Vec<f32> = groups.iter().map(|g| g.faces.len() as f32).collect();
    // Độ giống trung bình của từng cặp nhóm. Cặp cấm là âm vô cực, và giữ nguyên âm vô cực qua mọi lần lấy trung bình.
    let mut mean = vec![f32::NEG_INFINITY; n * n];
    for a in 0..n {
        for b in a + 1..n {
            if !apart(&groups[a], &groups[b]) {
                let value = dot(&sums[a], &sums[b]) / (size[a] * size[b]);
                (mean[a * n + b], mean[b * n + a]) = (value, value);
            }
        }
    }
    let nearest = |mean: &[f32], a: usize| {
        let row = &mean[a * n..][..n];
        (0..n).fold(a, |best, b| if row[b] > row[best] { b } else { best })
    };
    // Nhóm gần nhất của mỗi nhóm. Gộp hai nhóm không bao giờ làm nhóm mới gần ai hơn cả hai nhóm cũ, nên chỉ phải tìm
    // lại cho nhóm nào đang trỏ tới một trong hai.
    let mut next: Vec<usize> = (0..n).map(|a| nearest(&mean, a)).collect();
    loop {
        let best = (0..n).max_by(|&a, &b| mean[a * n + next[a]].total_cmp(&mean[b * n + next[b]]));
        let Some(a) = best else { break };
        let b = next[a];
        if mean[a * n + b] < SAME_PERSON {
            break;
        }
        for k in 0..n {
            let value = (size[a] * mean[a * n + k] + size[b] * mean[b * n + k]) / (size[a] + size[b]);
            (mean[a * n + k], mean[k * n + a]) = (value, value);
            (mean[b * n + k], mean[k * n + b]) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        }
        size[a] += size[b];
        let gone = std::mem::take(&mut groups[b]);
        groups[a].faces.extend(gone.faces);
        groups[a].known = groups[a].known.or(gone.known);
        for (k, near) in next.iter_mut().enumerate() {
            if k == a || k == b || *near == a || *near == b {
                *near = nearest(&mean, k);
            }
        }
    }
    groups.retain(|g| !g.faces.is_empty());
    groups
}

/// Bước 2: gán các mặt khó cho nhóm giống nhất.
fn attach(
    faces: &[FaceVector<'_>],
    owner: &[Option<usize>],
    groups: &mut [Group],
    banned: impl Fn(usize, &Group) -> bool,
) {
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        let center = group.center(faces);
        for (i, face) in faces.iter().enumerate() {
            if face.clear || owner[i].is_some() || banned(i, group) {
                continue;
            }
            let score = dot(face.vector, &center);
            if score >= SAME_PERSON {
                pairs.push((score, i, g));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut taken: std::collections::HashSet<(i64, usize)> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, group)| group.faces.iter().map(move |&i| (i, g)))
        .map(|(i, g)| (faces[i].photo, g))
        .collect();
    let mut given = std::collections::HashSet::new();
    for (_, i, g) in pairs {
        if !given.contains(&i) && taken.insert((faces[i].photo, g)) {
            given.insert(i);
            groups[g].faces.push(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vector đơn vị có cosine `same` với trục của `person`, phần còn lại nằm trên trục riêng `noise`.
    fn vector(person: usize, same: f32, noise: usize) -> Vec<f32> {
        let mut v = vec![0.0; 40];
        v[person] = same;
        v[10 + noise] = (1.0 - same * same).sqrt();
        v
    }

    /// `(ảnh, rõ, người, độ giống)` của từng mặt.
    fn find(rows: &[(i64, bool, usize, f32)], known: &[KnownPerson], of: usize) -> (Vec<usize>, Vec<usize>) {
        let vectors: Vec<Vec<f32>> = rows.iter().enumerate().map(|(i, r)| vector(r.2, r.3, i)).collect();
        let faces: Vec<FaceVector<'_>> = rows
            .iter()
            .zip(&vectors)
            .map(|(&(photo, clear, ..), vector)| FaceVector { photo, clear, vector })
            .collect();
        let found = find_person(&faces, known, of);
        let mut sure: Vec<usize> = found.sure.iter().map(|f| f.0).collect();
        sure.sort_unstable();
        (sure, found.maybe.iter().map(|f| f.0).collect())
    }

    /// Hai người trong ba ảnh, thêm một mặt nghiêng của người đầu ở ảnh thứ tư.
    const TWO: [(i64, bool, usize, f32); 7] = [
        (1, true, 0, 0.9),
        (1, true, 1, 0.9),
        (2, true, 0, 0.9),
        (2, true, 1, 0.9),
        (3, true, 0, 0.9),
        (3, true, 1, 0.9),
        (4, false, 0, 0.6),
    ];

    #[test]
    fn groups_clear_faces_then_attaches_hard_ones() {
        assert_eq!(find(&TWO, &[], 0), (vec![0, 2, 4, 6], vec![]));
        assert_eq!(find(&TWO, &[], 6), (vec![0, 2, 4, 6], vec![]), "hỏi từ mặt nghiêng");
        assert_eq!(find(&TWO, &[], 3), (vec![1, 3, 5], vec![]));
    }

    /// Hai mặt giống hệt nhau trong một ảnh vẫn là hai người, kể cả khi đi qua ảnh khác.
    #[test]
    fn faces_in_one_photo_are_never_one_person() {
        let twins = [(1, true, 0, 0.9), (1, true, 0, 0.9), (2, true, 0, 0.9)];
        let (sure, _) = find(&twins, &[], 0);
        assert!(!(sure.contains(&0) && sure.contains(&1)), "{sure:?}");
        let hard = [
            (1, true, 0, 0.9),
            (2, true, 0, 0.9),
            (3, true, 0, 0.9),
            (3, false, 0, 0.9),
        ];
        assert_eq!(find(&hard, &[], 0).0, [0, 1, 2]);
    }

    /// Mặt bị bỏ ra không quay lại, cả ở phần chắc lẫn phần gợi ý; mặt được thêm vào thì ở lại dù không giống.
    #[test]
    fn confirmed_faces_and_removals_are_kept() {
        let known = KnownPerson {
            faces: vec![0, 2, 5],
            not: vec![4, 6],
        };
        let (sure, maybe) = find(&TWO, std::slice::from_ref(&known), 0);
        assert_eq!(sure, [0, 2, 5]);
        assert!(maybe.is_empty(), "{maybe:?}");
        assert_eq!(
            find(&TWO, &[known], 1).0,
            [1, 3],
            "mặt đã xác nhận không thuộc về người khác"
        );
    }

    /// Mặt không giống ai thì đứng một mình; mặt hơi giống thành gợi ý, mỗi ảnh một mặt.
    #[test]
    fn weak_matches_are_only_suggested() {
        let rows = [
            (1, true, 0, 1.0),
            (2, false, 0, 0.31),
            (3, true, 0, 0.33),
            (3, true, 0, 0.31),
            (4, true, 1, 1.0),
        ];
        assert_eq!(find(&rows, &[], 0), (vec![0], vec![2, 1]));
        assert_eq!(find(&rows, &[], 4), (vec![4], vec![]));
    }

    /// Người trông giống nhưng từng đứng chung ảnh thì không được gợi ý ở ảnh khác; chưa từng đứng chung thì có.
    #[test]
    fn people_seen_together_are_not_suggested() {
        // Người thứ hai có cosine 0,33 với người đầu.
        let mut other = vector(0, 0.33, 0);
        other.swap(10, 1);
        let me = vector(0, 1.0, 0);
        let suggested = |photos: [i64; 6]| {
            let faces: Vec<FaceVector<'_>> = photos
                .iter()
                .enumerate()
                .map(|(i, &photo)| FaceVector {
                    photo,
                    clear: true,
                    vector: if i < 3 { &me } else { &other },
                })
                .collect();
            find_person(&faces, &[], 0).maybe.len()
        };
        assert_eq!(suggested([1, 2, 3, 3, 4, 5]), 0);
        assert_eq!(suggested([1, 2, 3, 4, 5, 6]), 3);
    }

    /// Kết quả của thuật toán nhanh trùng với cách làm thẳng: mỗi lượt quét lại mọi cặp.
    #[test]
    fn fast_merging_equals_scanning_every_pair() {
        let mut seed = 7u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_536.0
        };
        let vectors: Vec<Vec<f32>> = (0..60)
            .map(|i| {
                let mut v: Vec<f32> = (0..24).map(|_| random() - 0.5).collect();
                v[i % 5] += 1.1;
                crate::embedding::l2_normalize(&mut v);
                v
            })
            .collect();
        let faces: Vec<FaceVector<'_>> = vectors
            .iter()
            .enumerate()
            .map(|(i, vector)| FaceVector {
                photo: (i / 2) as i64,
                clear: true,
                vector,
            })
            .collect();
        let single = |i| Group {
            faces: vec![i],
            known: None,
        };
        let same_photo = |a: &Group, b: &Group| {
            let of = |g: &Group| g.faces.iter().map(|&i| faces[i].photo).collect::<Vec<_>>();
            of(a).iter().any(|p| of(b).contains(p))
        };
        let mut slow: Vec<Group> = (0..60).map(single).collect();
        loop {
            let mut best = (SAME_PERSON, 0, 0);
            for a in 0..slow.len() {
                for b in a + 1..slow.len() {
                    let pairs = (slow[a].faces.len() * slow[b].faces.len()) as f32;
                    let mean = dot(&slow[a].sum(&faces), &slow[b].sum(&faces)) / pairs;
                    if mean >= best.0 && !same_photo(&slow[a], &slow[b]) {
                        best = (mean, a, b);
                    }
                }
            }
            if best.1 == best.2 {
                break;
            }
            let gone = slow.remove(best.2);
            slow[best.1].faces.extend(gone.faces);
        }
        let sorted = |groups: Vec<Group>| {
            let mut all: Vec<Vec<usize>> = groups.into_iter().map(|g| g.faces).collect();
            all.iter_mut().for_each(|g| g.sort_unstable());
            all.sort();
            all
        };
        let fast = sorted(merge(&faces, (0..60).map(single).collect(), same_photo));
        assert!(fast.len() > 5 && fast.len() < 60, "{}", fast.len());
        assert_eq!(fast, sorted(slow));
    }
}
