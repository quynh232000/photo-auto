//! Đường AVX2 của pipeline màu CPU (hot path xuất full-size, Phase 2): 8 điểm ảnh một lần.
//!
//! Làm **đúng các phép tính, đúng thứ tự** của bản vô hướng ([`ColorPipeline::process_with_matrix`],
//! [`TransferLut::eval`], [`crate::Lut3D::sample_tetrahedral_unit`]) và không dùng FMA, nên kết
//! quả trùng bit (test `simd_matches_scalar_bitwise`). Bảng tra đọc bằng `vgatherdps`.
//!
//! An toàn bộ nhớ: mọi chỉ số đưa vào gather đều đã kẹp trong bảng (làn ngoài miền được thay bằng
//! một giá trị hợp lệ trước khi tính chỉ số, rồi ghép kết quả đúng sau), nên không đọc ra ngoài
//! bảng kể cả với `NaN` hay `±∞`.
//!
//! Chọn đường lúc chạy bằng `is_x86_feature_detected!("avx2")` (kết quả được std cache). Ngoài
//! x86-64 hoặc CPU không có AVX2, [`process_batch`] trả `false` để bên gọi chạy bản vô hướng.

use crate::matrix::Mat3;
use crate::pipeline::ColorPipeline;

/// Xử lý tại chỗ `px` bằng AVX2 nếu CPU hỗ trợ. Trả `false` (không làm gì) nếu không hỗ trợ.
pub(crate) fn process_batch(p: &ColorPipeline, fused: &Mat3, px: &mut [[f32; 3]]) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: vừa kiểm tra CPU có AVX2.
            unsafe { avx2::process_batch(p, fused, px) };
            return true;
        }
    }
    let _ = (p, fused, px);
    false
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use crate::matrix::{Mat3, REC2020_TO_SRGB};
    use crate::pipeline::{ColorPipeline, TransferLut, gamma_exact, output_exact};
    use std::arch::x86_64::*;

    /// Số bit định trị làm chỉ số của `TransferLut` (khớp `LUT_MANTISSA_BITS` ở `pipeline.rs`).
    const SHIFT: i32 = 23 - 10;

    /// Xử lý `px` theo lô 8 điểm ảnh; phần đuôi (< 8) đệm vào một lô tạm.
    #[target_feature(enable = "avx2")]
    pub(super) fn process_batch(p: &ColorPipeline, fused: &Mat3, px: &mut [[f32; 3]]) {
        let (chunks, tail) = px.as_chunks_mut::<8>();
        for chunk in chunks {
            process8(p, fused, chunk);
        }
        if !tail.is_empty() {
            let mut tmp = [[0.0f32; 3]; 8];
            tmp[..tail.len()].copy_from_slice(tail);
            process8(p, fused, &mut tmp);
            tail.copy_from_slice(&tmp[..tail.len()]);
        }
    }

    /// 8 điểm ảnh: AoS → SoA, chạy các bước, SoA → AoS.
    #[target_feature(enable = "avx2")]
    fn process8(p: &ColorPipeline, fused: &Mat3, px: &mut [[f32; 3]; 8]) {
        let mut soa = [[0.0f32; 8]; 3];
        for (i, v) in px.iter().enumerate() {
            soa[0][i] = v[0];
            soa[1][i] = v[1];
            soa[2][i] = v[2];
        }
        // SAFETY: mỗi mảng có đúng 8 phần tử f32.
        let (r, g, b) = unsafe {
            (
                _mm256_loadu_ps(soa[0].as_ptr()),
                _mm256_loadu_ps(soa[1].as_ptr()),
                _mm256_loadu_ps(soa[2].as_ptr()),
            )
        };

        // Bước 2 + 3 (+ ma trận đầu vào), rồi Whites/Blacks và bước 5 + 6 theo từng kênh.
        let [c0, c1, c2] = mul_vec(fused, [r, g, b]);
        let tone = |x| eval(&p.tone_lut, x, |v| p.tone.eval(v));
        let c = [tone(c0), tone(c1), tone(c2)];
        // Rec.2020 → Rec.709 tuyến tính, cắt ≤ 1, gamma 1/2.4.
        let one = _mm256_set1_ps(1.0);
        let lin = mul_vec(&REC2020_TO_SRGB, c);
        let gamma = |x| eval(&p.gamma_lut, _mm256_min_ps(x, one), gamma_exact);
        let g24 = [gamma(lin[0]), gamma(lin[1]), gamma(lin[2])];
        // Bước 7–10: LUT 65³ nội suy tứ diện.
        let graded = tetrahedral(p, g24);
        // Bước 12.
        let out = |x| eval(&p.output_lut, _mm256_min_ps(x, one), output_exact);
        let res = [out(graded[0]), out(graded[1]), out(graded[2])];

        // SAFETY: mỗi mảng có đúng 8 phần tử f32.
        unsafe {
            _mm256_storeu_ps(soa[0].as_mut_ptr(), res[0]);
            _mm256_storeu_ps(soa[1].as_mut_ptr(), res[1]);
            _mm256_storeu_ps(soa[2].as_mut_ptr(), res[2]);
        }
        for (i, v) in px.iter_mut().enumerate() {
            *v = [soa[0][i], soa[1][i], soa[2][i]];
        }
    }

    /// `m · v` theo đúng thứ tự cộng của `matrix::mul_vec`: `(m0·v0 + m1·v1) + m2·v2`.
    #[target_feature(enable = "avx2")]
    fn mul_vec(m: &Mat3, v: [__m256; 3]) -> [__m256; 3] {
        let row = |r: &[f32; 3]| {
            _mm256_add_ps(
                _mm256_add_ps(
                    _mm256_mul_ps(_mm256_set1_ps(r[0]), v[0]),
                    _mm256_mul_ps(_mm256_set1_ps(r[1]), v[1]),
                ),
                _mm256_mul_ps(_mm256_set1_ps(r[2]), v[2]),
            )
        };
        [row(&m[0]), row(&m[1]), row(&m[2])]
    }

    /// Bản 8 làn của [`TransferLut::eval`].
    ///
    /// - `x < 2^-24` (gồm `x ≤ 0` và `NaN`): `max(x, 0) · low_slope + at_zero`.
    /// - `x ≥ max_x`: gọi `exact` vô hướng cho từng làn đó (hiếm).
    /// - còn lại: chỉ số từ bit `f32`, nội suy tuyến tính `a + (b − a) · frac`.
    #[target_feature(enable = "avx2")]
    fn eval(t: &TransferLut, x: __m256, exact: impl Fn(f32) -> f32) -> __m256 {
        let min_x = f32::from_bits(t.min_bits);
        let vmin = _mm256_set1_ps(min_x);
        // "không ≥" (không thứ tự = đúng): bắt cả NaN vào nhánh thấp.
        let low = _mm256_cmp_ps::<_CMP_NGE_UQ>(x, vmin);
        let high = _mm256_andnot_ps(low, _mm256_cmp_ps::<_CMP_GE_OQ>(x, _mm256_set1_ps(t.max_x)));
        // Làn ngoài miền bảng: thay bằng 2^-24 (chỉ số 0) để gather luôn trong bảng.
        let safe = _mm256_blendv_ps(x, vmin, _mm256_or_ps(low, high));

        let off = _mm256_sub_epi32(_mm256_castps_si256(safe), _mm256_set1_epi32(t.min_bits as i32));
        let idx = _mm256_srli_epi32::<SHIFT>(off);
        let frac_bits = _mm256_and_si256(off, _mm256_set1_epi32((1 << SHIFT) - 1));
        let frac = _mm256_mul_ps(
            _mm256_cvtepi32_ps(frac_bits),
            _mm256_set1_ps(1.0 / (1u32 << SHIFT) as f32),
        );
        let base = t.table.as_ptr();
        // SAFETY: `safe ∈ [2^-24, max_x)` nên `idx + 1 ≤ steps`, trong bảng dài `steps + 1`.
        let (a, b) = unsafe {
            (
                _mm256_i32gather_ps::<4>(base, idx),
                _mm256_i32gather_ps::<4>(base, _mm256_add_epi32(idx, _mm256_set1_epi32(1))),
            )
        };
        let v = _mm256_add_ps(a, _mm256_mul_ps(_mm256_sub_ps(b, a), frac));
        let low_val = _mm256_add_ps(
            _mm256_mul_ps(_mm256_max_ps(x, _mm256_setzero_ps()), _mm256_set1_ps(t.low_slope)),
            _mm256_set1_ps(t.at_zero),
        );
        let mut res = _mm256_blendv_ps(v, low_val, low);

        let high_mask = _mm256_movemask_ps(high);
        if high_mask != 0 {
            let mut xs = [0.0f32; 8];
            let mut rs = [0.0f32; 8];
            // SAFETY: mảng 8 phần tử f32.
            unsafe {
                _mm256_storeu_ps(xs.as_mut_ptr(), x);
                _mm256_storeu_ps(rs.as_mut_ptr(), res);
            }
            for lane in 0..8 {
                if high_mask & (1 << lane) != 0 {
                    rs[lane] = exact(xs[lane]);
                }
            }
            // SAFETY: mảng 8 phần tử f32.
            res = unsafe { _mm256_loadu_ps(rs.as_ptr()) };
        }
        res
    }

    /// Bản 8 làn của `Lut3D::sample_tetrahedral_unit` (bản không rẽ nhánh) trên LUT nướng.
    #[target_feature(enable = "avx2")]
    fn tetrahedral(p: &ColorPipeline, rgb: [__m256; 3]) -> [__m256; 3] {
        let lut = &p.baked_lut;
        let s = lut.size as i32;
        let n = _mm256_set1_ps((s - 1) as f32);
        let zero = _mm256_setzero_ps();
        let one = _mm256_set1_ps(1.0);
        let max_cell = _mm256_set1_epi32(s - 2);
        // `clamp(0, 1) · n`, chỉ số = phần nguyên (cắt) kẹp ≤ s − 2, phần lẻ = x − chỉ số.
        let cell = |v: __m256| {
            let x = _mm256_mul_ps(_mm256_min_ps(_mm256_max_ps(v, zero), one), n);
            // `max(·, 0)` phòng NaN (cvtt ra số âm lớn); làn hữu hạn không đổi.
            let i = _mm256_max_epi32(
                _mm256_min_epi32(_mm256_cvttps_epi32(x), max_cell),
                _mm256_setzero_si256(),
            );
            (i, _mm256_sub_ps(x, _mm256_cvtepi32_ps(i)))
        };
        let (r0, fr) = cell(rgb[0]);
        let (g0, fg) = cell(rgb[1]);
        let (b0, fb) = cell(rgb[2]);
        let (dr, dg, db) = (1, s, s * s);
        let vs = _mm256_set1_epi32(s);
        // base = (b0 · s + g0) · s + r0
        let base = _mm256_add_epi32(
            _mm256_mullo_epi32(_mm256_add_epi32(_mm256_mullo_epi32(b0, vs), g0), vs),
            r0,
        );

        let hi = _mm256_max_ps(_mm256_max_ps(fr, fg), fb);
        let lo = _mm256_min_ps(_mm256_min_ps(fr, fg), fb);
        let mid = _mm256_max_ps(_mm256_min_ps(fr, fg), _mm256_min_ps(_mm256_max_ps(fr, fg), fb));

        // o_hi: fr ≥ fg && fr ≥ fb → dr; ngược lại fg ≥ fb → dg; ngược lại db.
        let r_is_hi = _mm256_and_ps(_mm256_cmp_ps::<_CMP_GE_OQ>(fr, fg), _mm256_cmp_ps::<_CMP_GE_OQ>(fr, fb));
        let g_ge_b = _mm256_cmp_ps::<_CMP_GE_OQ>(fg, fb);
        let o_hi = select_i(
            r_is_hi,
            _mm256_set1_epi32(dr),
            select_i(g_ge_b, _mm256_set1_epi32(dg), _mm256_set1_epi32(db)),
        );
        // o_lo: fb ≤ fg && fb ≤ fr → db; ngược lại fg ≤ fr → dg; ngược lại dr.
        let b_is_lo = _mm256_and_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(fb, fg), _mm256_cmp_ps::<_CMP_LE_OQ>(fb, fr));
        let g_le_r = _mm256_cmp_ps::<_CMP_LE_OQ>(fg, fr);
        let o_lo = select_i(
            b_is_lo,
            _mm256_set1_epi32(db),
            select_i(g_le_r, _mm256_set1_epi32(dg), _mm256_set1_epi32(dr)),
        );

        let all = _mm256_set1_epi32(dr + dg + db);
        let i000 = base;
        let i111 = _mm256_add_epi32(base, all);
        let i1 = _mm256_add_epi32(base, o_hi);
        let i2 = _mm256_sub_epi32(i111, o_lo);

        let w0 = _mm256_sub_ps(one, hi);
        let w1 = _mm256_sub_ps(hi, mid);
        let w2 = _mm256_sub_ps(mid, lo);
        let w3 = lo;

        // Dữ liệu LUT là `[f32; 3]` liền nhau: phần tử kênh `ch` của ô `i` ở `i·3 + ch`.
        let data = lut.data.as_ptr().cast::<f32>();
        let three = _mm256_set1_epi32(3);
        let (j000, j1, j2, j111) = (
            _mm256_mullo_epi32(i000, three),
            _mm256_mullo_epi32(i1, three),
            _mm256_mullo_epi32(i2, three),
            _mm256_mullo_epi32(i111, three),
        );
        let channel = |ch: i32| {
            let c = _mm256_set1_epi32(ch);
            // SAFETY: r0, g0, b0 ∈ [0, s−2] nên mọi góc của ô ∈ [0, s³ − 1]; chỉ số f32 < 3·s³.
            let (c000, c1, c2, c111) = unsafe {
                (
                    _mm256_i32gather_ps::<4>(data, _mm256_add_epi32(j000, c)),
                    _mm256_i32gather_ps::<4>(data, _mm256_add_epi32(j1, c)),
                    _mm256_i32gather_ps::<4>(data, _mm256_add_epi32(j2, c)),
                    _mm256_i32gather_ps::<4>(data, _mm256_add_epi32(j111, c)),
                )
            };
            // w0·c000 + w1·c1 + w2·c2 + w3·c111, cộng từ trái sang phải như bản vô hướng.
            _mm256_add_ps(
                _mm256_add_ps(
                    _mm256_add_ps(_mm256_mul_ps(w0, c000), _mm256_mul_ps(w1, c1)),
                    _mm256_mul_ps(w2, c2),
                ),
                _mm256_mul_ps(w3, c111),
            )
        };
        [channel(0), channel(1), channel(2)]
    }

    /// Chọn số nguyên theo mặt nạ so sánh float: `mask ? a : b`.
    #[target_feature(enable = "avx2")]
    fn select_i(mask: __m256, a: __m256i, b: __m256i) -> __m256i {
        _mm256_castps_si256(_mm256_blendv_ps(_mm256_castsi256_ps(b), _mm256_castsi256_ps(a), mask))
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::camera_to_rec2020;
    use crate::{ColorPipeline, EditRecipe, HslBand, Lut3D, LutRef};

    /// Recipe có đủ các bước (WB, EV, whites/blacks, contrast, curve, HSL, vibrance, LUT sáng tạo).
    fn busy_recipe() -> EditRecipe {
        let mut r = EditRecipe::default();
        r.basic.exposure = 0.6;
        r.basic.temp_offset = 700.0;
        r.basic.tint_offset = -8.0;
        r.basic.whites = 35.0;
        r.basic.blacks = 40.0;
        r.basic.contrast = 30.0;
        r.basic.vibrance = 20.0;
        r.tone_curve.points_rgb = vec![[0.0, 0.04], [0.35, 0.3], [0.7, 0.78], [1.0, 0.96]];
        r.hsl.orange = HslBand {
            h: -6.0,
            s: -12.0,
            l: 10.0,
        };
        r.lut_ref = Some(LutRef {
            strength: 0.7,
            ..LutRef::default()
        });
        r
    }

    /// Đầu vào phủ mọi nhánh: âm, 0, rất nhỏ (< 2^-24), dải thường, rất sáng (> 2^12), ±∞.
    fn inputs() -> Vec<[f32; 3]> {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut v: Vec<[f32; 3]> = (0..200_003)
            .map(|_| {
                // log-uniform 2^-30 … 2^14, thỉnh thoảng âm.
                let mut c = || {
                    let m = (next() * 44.0 - 30.0).exp2();
                    if next() < 0.03 { -m } else { m }
                };
                [c(), c(), c()]
            })
            .collect();
        v.extend([
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.18, 0.18, 0.18],
            [f32::INFINITY, 0.5, 0.2],
            [-f32::INFINITY, 0.5, 0.2],
            [5000.0, 0.0, 1.0],
            [1e-9, 2e-8, 3e-7],
        ]);
        v
    }

    #[test]
    fn simd_matches_scalar_bitwise() {
        let mut swap = Lut3D::identity(17);
        for rgb in &mut swap.data {
            rgb.swap(0, 2);
        }
        let src = inputs();
        for engine in ["1.0.0", "2.0.0"] {
            let mut recipe = busy_recipe();
            recipe.engine_version = engine.to_owned();
            let pipe = ColorPipeline::build(&recipe, 1.2, Some(&swap));
            let cam = [[1.8, -0.6, -0.2], [-0.2, 1.5, -0.3], [0.05, -0.5, 1.45]];
            let fused = pipe.fused_input_matrix(&camera_to_rec2020(&cam));
            let mut batch = src.clone();
            pipe.process_batch_with_matrix(&fused, &mut batch);
            for (i, (s, b)) in src.iter().zip(&batch).enumerate() {
                let want = pipe.process_with_matrix(&fused, *s);
                assert!(
                    want.iter().zip(b).all(|(w, g)| w.to_bits() == g.to_bits()),
                    "engine {engine}, điểm {i} {s:?}: vô hướng {want:?}, lô {b:?}"
                );
            }
        }
    }

    /// Chỉ đường AVX2 chịu được `NaN` (bản vô hướng không được thiết kế cho `NaN`).
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn nan_input_stays_in_bounds() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        let pipe = ColorPipeline::build(&EditRecipe::default(), 1.2, None);
        let fused = pipe.fused_input_matrix(&crate::SRGB_TO_REC2020);
        let mut px = vec![[f32::NAN, 0.5, 0.5]; 9];
        pipe.process_batch_with_matrix(&fused, &mut px);
        assert!(px.iter().flatten().all(|v| v.is_finite()));
    }
}
