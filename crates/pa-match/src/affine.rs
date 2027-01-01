//! Phép biến đổi affine 2×3 giữa toạ độ điểm ảnh của hai ảnh.

/// `x' = a·x + b·y + c`, `y' = d·x + e·y + f`, toạ độ tâm điểm ảnh (px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    /// Co giãn đều `s` lần rồi dời `(tx, ty)`.
    pub fn scale_shift(s: f64, tx: f64, ty: f64) -> Self {
        Self([s, 0.0, tx, 0.0, s, ty])
    }

    /// Xoay `degrees` độ quanh điểm `(cx, cy)`.
    pub fn rotation(degrees: f64, cx: f64, cy: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self([c, -s, cx - c * cx + s * cy, s, c, cy - s * cx - c * cy])
    }

    /// Ảnh của điểm `(x, y)`.
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + b * y + c, d * x + e * y + f)
    }

    /// Phép biến đổi "làm `first` trước, rồi tới `self`".
    pub fn after(&self, first: &Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [p, q, r, s, t, u] = first.0;
        Self([
            a * p + b * s,
            a * q + b * t,
            a * r + b * u + c,
            d * p + e * s,
            d * q + e * t,
            d * r + e * u + f,
        ])
    }

    /// Phép biến đổi ngược; `None` khi suy biến.
    pub fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * e - b * d;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let (ia, ib, id, ie) = (e / det, -b / det, -d / det, a / det);
        Some(Self([ia, ib, -(ia * c + ib * f), id, ie, -(id * c + ie * f)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_and_composition_cancel() {
        let m = Affine::scale_shift(1.7, 12.0, -5.0).after(&Affine::rotation(3.0, 100.0, 60.0));
        let id = m.inverse().expect("khả nghịch").after(&m);
        let (x, y) = id.apply(33.0, 44.0);
        assert!((x - 33.0).abs() < 1e-9 && (y - 44.0).abs() < 1e-9);
        let (x, y) = Affine::rotation(30.0, 5.0, 6.0).apply(5.0, 6.0);
        assert!((x - 5.0).abs() < 1e-9 && (y - 6.0).abs() < 1e-9);
        assert!(Affine([1.0, 2.0, 0.0, 2.0, 4.0, 0.0]).inverse().is_none());
    }
}
