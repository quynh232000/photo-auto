//! Thống kê bền vững dùng chung: phân vị và trung vị có trọng số.

/// Phân vị `q` (0..1) có trọng số: giá trị đầu tiên mà tổng trọng số tích luỹ chạm `q` × tổng.
/// `items` là `(giá trị, trọng số ≥ 0)` và bị sắp lại. `None` khi tổng trọng số bằng 0 hoặc có NaN.
pub(crate) fn weighted_quantile(items: &mut [(f32, f32)], q: f32) -> Option<f32> {
    items.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = items.iter().map(|&(_, w)| f64::from(w)).sum();
    if !total.is_finite() || total <= 0.0 {
        return None;
    }
    let mut acc = 0.0f64;
    for &(v, w) in items.iter() {
        acc += f64::from(w);
        if w > 0.0 && acc >= f64::from(q) * total {
            return Some(v);
        }
    }
    items.iter().rev().find(|(_, w)| *w > 0.0).map(|&(v, _)| v)
}

/// Trung vị có trọng số (xem [`weighted_quantile`]).
pub(crate) fn weighted_median(items: impl IntoIterator<Item = (f32, f32)>) -> Option<f32> {
    let mut items: Vec<_> = items.into_iter().collect();
    weighted_quantile(&mut items, 0.5)
}

/// Phân vị `q` (0..1) của `values`, bị sắp lại một phần. `None` khi rỗng.
pub(crate) fn quantile(values: &mut [f32], q: f32) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    let k = ((values.len() - 1) as f32 * q).round() as usize;
    Some(*values.select_nth_unstable_by(k, f32::total_cmp).1)
}

/// Trung vị của `values`. `None` khi rỗng.
pub(crate) fn median(mut values: Vec<f32>) -> Option<f32> {
    quantile(&mut values, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_move_the_median() {
        assert_eq!(weighted_median([(1.0, 1.0), (2.0, 1.0), (9.0, 1.0)]), Some(2.0));
        assert_eq!(weighted_median([(1.0, 1.0), (2.0, 1.0), (9.0, 5.0)]), Some(9.0));
        assert_eq!(weighted_median([(1.0, 0.0), (2.0, 1.0)]), Some(2.0));
        assert_eq!(weighted_median([(1.0, 0.0)]), None);
        assert_eq!(weighted_median([]), None);
    }

    #[test]
    fn plain_quantiles() {
        let mut v = vec![5.0, 1.0, 4.0, 2.0, 3.0];
        assert_eq!(quantile(&mut v, 0.0), Some(1.0));
        assert_eq!(quantile(&mut v, 1.0), Some(5.0));
        assert_eq!(median(v), Some(3.0));
        assert_eq!(median(Vec::new()), None);
    }
}
