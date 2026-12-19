//! Demosaic full-size tự viết bằng Rust theo ADR-12:
//! - Luôn nhân WB as-shot **trước** demosaic (bắt buộc theo kết quả spike D3a).
//! - Bayer: thuật toán Malvar–He–Cutler (2004) nhân chập 5×5 chất lượng cao, song song theo hàng.
//! - Fujifilm X-Trans: nội suy lân cận 3×3 có trọng số theo kênh, song song theo hàng.
//!
//! Mỗi thuật toán có hai nhánh cho cùng một công thức:
//! - **nhánh nhanh** cho vùng trong (cách biên ≥ 2 px với Bayer, ≥ 1 px với X-Trans): đọc thẳng
//!   các hàng dạng slice, hệ số WB tra theo vị trí trong mẫu, không kẹp toạ độ, không `match`
//!   kênh cho từng mẫu;
//! - **nhánh biên** cho viền ảnh: phản chiếu toạ độ (Bayer) hoặc kẹp (X-Trans, nội suy theo kênh
//!   thực tế nên kẹp vẫn đúng màu).
//!
//! Test so sánh hai nhánh trên ảnh ngẫu nhiên để giữ chúng trùng nhau.

use pa_raw::{CameraRgb, CfaImage, CfaPattern, Channel};
use rayon::prelude::*;

/// Demosaic full-size [`CfaImage`] sau khi nhân `as_shot_wb`, trả về [`CameraRgb`] tuyến tính.
///
/// `as_shot_wb`: hệ số nhân của kênh R, G, B (tuyến tính, G thường = 1). Giá trị âm sau nội suy
/// được kẹp về 0. Hot path của xuất full-size: song song theo hàng bằng `rayon`.
pub fn demosaic_cfa(cfa: &CfaImage, as_shot_wb: [f32; 3]) -> CameraRgb {
    match &cfa.pattern {
        CfaPattern::Bayer(p) => demosaic_bayer_mhc(cfa, p, as_shot_wb),
        CfaPattern::XTrans(p) => demosaic_xtrans(cfa, p, as_shot_wb),
    }
}

// ---------------------------------------------------------------------------------------------
// Bayer: Malvar–He–Cutler 5×5
// ---------------------------------------------------------------------------------------------

/// Phản chiếu chỉ số quanh biên mà không lặp lại điểm biên (reflect-101: `-1 → 1`, `n → n-2`).
///
/// Giữ nguyên tính chẵn lẻ của toạ độ nên điểm "ảo" ngoài ảnh mang đúng kênh màu của mẫu Bayer.
/// Kẹp về biên (cách cũ) làm điểm ảo mang sai kênh, gây viền màu ở 2 px sát mép ảnh.
#[inline]
fn reflect(i: isize, n: usize) -> usize {
    let n = n as isize;
    if n <= 1 {
        return 0;
    }
    let mut i = i;
    loop {
        if i < 0 {
            i = -i;
        } else if i >= n {
            i = 2 * (n - 1) - i;
        } else {
            return i as usize;
        }
    }
}

/// Công thức Malvar–He–Cutler cho một điểm ảnh.
///
/// `ch`: kênh tại điểm đang xét; `horiz_ch`: kênh của điểm kề trái/phải (chỉ dùng khi `ch` là G);
/// `s(dx, dy)`: giá trị đã nhân WB tại điểm lệch `(dx, dy)`, `dx, dy ∈ [-2, 2]`.
/// Trả về `[R, G, B]` chưa kẹp âm. Dùng chung cho nhánh nhanh và nhánh biên.
#[inline(always)]
fn mhc_pixel(ch: Channel, horiz_ch: Channel, s: impl Fn(isize, isize) -> f32) -> [f32; 3] {
    let c = s(0, 0);
    match ch {
        Channel::R | Channel::B => {
            let cross1 = s(-1, 0) + s(1, 0) + s(0, -1) + s(0, 1);
            let cross2 = s(-2, 0) + s(2, 0) + s(0, -2) + s(0, 2);
            let diag = s(-1, -1) + s(1, -1) + s(-1, 1) + s(1, 1);
            // G tại vị trí R hoặc B.
            let g = (4.0 * c + 2.0 * cross1 - cross2) * 0.125;
            // Kênh đối diện (B tại R, hoặc R tại B).
            let opp = (6.0 * c + 2.0 * diag - 1.5 * cross2) * 0.125;
            if ch == Channel::R { [c, g, opp] } else { [opp, g, c] }
        }
        Channel::G => {
            let diag = s(-1, -1) + s(1, -1) + s(-1, 1) + s(1, 1);
            let h2 = s(-2, 0) + s(2, 0);
            let v2 = s(0, -2) + s(0, 2);
            // Kênh cùng hàng (trái/phải).
            let horiz = (5.0 * c + 4.0 * (s(-1, 0) + s(1, 0)) - diag - h2 + 0.5 * v2) * 0.125;
            // Kênh cùng cột (trên/dưới).
            let vert = (5.0 * c + 4.0 * (s(0, -1) + s(0, 1)) - diag - v2 + 0.5 * h2) * 0.125;
            if horiz_ch == Channel::R {
                [horiz, c, vert]
            } else {
                [vert, c, horiz]
            }
        }
    }
}

/// Nhánh biên của Bayer: một điểm ảnh bất kỳ, toạ độ lân cận phản chiếu bằng [`reflect`].
fn bayer_pixel_edge(cfa: &CfaImage, p: &[[Channel; 2]; 2], wb: [f32; 3], x: usize, y: usize) -> [f32; 3] {
    let (w, h) = (cfa.width, cfa.height);
    let s = |dx: isize, dy: isize| {
        let cx = reflect(x as isize + dx, w);
        let cy = reflect(y as isize + dy, h);
        cfa.data[cy * w + cx] * wb[p[cy & 1][cx & 1] as usize]
    };
    mhc_pixel(p[y & 1][x & 1], p[y & 1][(x + 1) & 1], s)
}

/// Malvar–He–Cutler (2004) 5×5 linear demosaic cho cảm biến Bayer.
fn demosaic_bayer_mhc(cfa: &CfaImage, p: &[[Channel; 2]; 2], wb: [f32; 3]) -> CameraRgb {
    let w = cfa.width;
    let h = cfa.height;
    let mut data = vec![0.0f32; w * h * 3];
    // Hệ số WB theo vị trí trong mẫu 2×2: `wb_at[y & 1][x & 1]`.
    let wb_at = [
        [wb[p[0][0] as usize], wb[p[0][1] as usize]],
        [wb[p[1][0] as usize], wb[p[1][1] as usize]],
    ];
    let fast_rows = 2..h.saturating_sub(2);
    let fast_cols = 2..w.saturating_sub(2);

    data.par_chunks_exact_mut(w * 3).enumerate().for_each(|(y, row)| {
        let write = |row: &mut [f32], x: usize, v: [f32; 3]| {
            let dst = &mut row[x * 3..x * 3 + 3];
            dst[0] = v[0].max(0.0);
            dst[1] = v[1].max(0.0);
            dst[2] = v[2].max(0.0);
        };
        if !fast_rows.contains(&y) || fast_cols.is_empty() {
            for x in 0..w {
                write(row, x, bayer_pixel_edge(cfa, p, wb, x, y));
            }
            return;
        }

        // Năm hàng y-2 … y+2 dạng slice, cùng hệ số WB theo tính chẵn lẻ của từng hàng.
        let lines: [&[f32]; 5] = std::array::from_fn(|k| &cfa.data[(y + k - 2) * w..(y + k - 1) * w]);
        let line_wb: [[f32; 2]; 5] = std::array::from_fn(|k| wb_at[(y + k) & 1]);
        let row_ch = p[y & 1];

        for x in 0..2 {
            write(row, x, bayer_pixel_edge(cfa, p, wb, x, y));
        }
        for x in fast_cols.clone() {
            let s = |dx: isize, dy: isize| {
                let k = (dy + 2) as usize;
                let cx = (x as isize + dx) as usize;
                lines[k][cx] * line_wb[k][cx & 1]
            };
            write(row, x, mhc_pixel(row_ch[x & 1], row_ch[(x + 1) & 1], s));
        }
        for x in fast_cols.end..w {
            write(row, x, bayer_pixel_edge(cfa, p, wb, x, y));
        }
    });

    CameraRgb {
        width: w,
        height: h,
        data,
    }
}

// ---------------------------------------------------------------------------------------------
// X-Trans: trung bình có trọng số theo kênh trong cửa sổ 3×3
// ---------------------------------------------------------------------------------------------

/// Trọng số khoảng cách của ô `(dx, dy)` trong cửa sổ 3×3: tâm 4, cạnh 2, góc 1.
#[inline]
fn xtrans_dist_weight(dx: isize, dy: isize) -> f32 {
    match (dx, dy) {
        (0, 0) => 4.0,
        (0, _) | (_, 0) => 2.0,
        _ => 1.0,
    }
}

/// Nhánh biên của X-Trans: một điểm ảnh bất kỳ, toạ độ lân cận kẹp vào ảnh.
///
/// Kẹp vẫn đúng màu ở đây vì mỗi mẫu được cộng vào đúng kênh thực tế của nó.
fn xtrans_pixel_edge(cfa: &CfaImage, p: &[[Channel; 6]; 6], wb: [f32; 3], x: usize, y: usize) -> [f32; 3] {
    let (w, h) = (cfa.width, cfa.height);
    let center_ch = p[y % 6][x % 6] as usize;
    let mut sum = [0.0f32; 3];
    let mut weight = [0.0f32; 3];
    for dy in -1isize..=1 {
        let cy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
        for dx in -1isize..=1 {
            let cx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
            let ch = p[cy % 6][cx % 6] as usize;
            let wd = xtrans_dist_weight(dx, dy);
            sum[ch] += cfa.data[cy * w + cx] * wb[ch] * wd;
            weight[ch] += wd;
        }
    }
    std::array::from_fn(|c| {
        if c == center_ch {
            cfa.data[y * w + x] * wb[c]
        } else if weight[c] > 0.0 {
            sum[c] / weight[c]
        } else {
            // Ở góc ảnh cửa sổ 3×3 đã kẹp có thể thiếu hẳn một kênh (ví dụ chỉ toàn G):
            // lấy trung bình kênh đó trong cửa sổ 5×5 thay vì trả về 0 (điểm đen/lệch màu).
            let (mut s, mut n) = (0.0f32, 0.0f32);
            for dy in -2isize..=2 {
                let cy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -2isize..=2 {
                    let cx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    if p[cy % 6][cx % 6] as usize == c {
                        s += cfa.data[cy * w + cx];
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 { s / n * wb[c] } else { 0.0 }
        }
    })
}

/// Hệ số của nhánh nhanh X-Trans cho một vị trí trong mẫu 6×6: `m[k][c]` là đóng góp của mẫu
/// thứ `k` (cửa sổ 3×3 theo hàng, `k = (dy+1)·3 + (dx+1)`) vào kênh ra `c`, đã gộp WB, trọng số
/// khoảng cách và phép chia chuẩn hoá. Kênh tại tâm chỉ lấy đúng mẫu tâm × WB.
type XTransCoefs = [[f32; 3]; 9];

/// Dựng bảng hệ số [`XTransCoefs`] cho 36 vị trí `(y % 6, x % 6)` của mẫu X-Trans.
fn xtrans_coef_table(p: &[[Channel; 6]; 6], wb: [f32; 3]) -> [[XTransCoefs; 6]; 6] {
    std::array::from_fn(|py| {
        std::array::from_fn(|px| {
            let center_ch = p[py][px] as usize;
            let ch_at = |dx: isize, dy: isize| {
                p[(py as isize + dy).rem_euclid(6) as usize][(px as isize + dx).rem_euclid(6) as usize] as usize
            };
            let mut weight = [0.0f32; 3];
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    weight[ch_at(dx, dy)] += xtrans_dist_weight(dx, dy);
                }
            }
            let mut m = [[0.0f32; 3]; 9];
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let k = ((dy + 1) * 3 + dx + 1) as usize;
                    let ch = ch_at(dx, dy);
                    if ch == center_ch {
                        if dx == 0 && dy == 0 {
                            m[k][ch] = wb[ch];
                        }
                    } else {
                        m[k][ch] = xtrans_dist_weight(dx, dy) * wb[ch] / weight[ch];
                    }
                }
            }
            m
        })
    })
}

/// Nội suy full-size cho cảm biến Fujifilm X-Trans (mẫu 6×6) bằng cửa sổ 3×3 có trọng số khoảng cách.
fn demosaic_xtrans(cfa: &CfaImage, p: &[[Channel; 6]; 6], wb: [f32; 3]) -> CameraRgb {
    let w = cfa.width;
    let h = cfa.height;
    let mut data = vec![0.0f32; w * h * 3];
    let table = xtrans_coef_table(p, wb);
    let fast_rows = 1..h.saturating_sub(1);
    let fast_cols = 1..w.saturating_sub(1);

    data.par_chunks_exact_mut(w * 3).enumerate().for_each(|(y, row)| {
        let write = |row: &mut [f32], x: usize, v: [f32; 3]| {
            let dst = &mut row[x * 3..x * 3 + 3];
            dst[0] = v[0].max(0.0);
            dst[1] = v[1].max(0.0);
            dst[2] = v[2].max(0.0);
        };
        if !fast_rows.contains(&y) || fast_cols.is_empty() {
            for x in 0..w {
                write(row, x, xtrans_pixel_edge(cfa, p, wb, x, y));
            }
            return;
        }

        let lines: [&[f32]; 3] = std::array::from_fn(|k| &cfa.data[(y + k - 1) * w..(y + k) * w]);
        let row_table = &table[y % 6];

        write(row, 0, xtrans_pixel_edge(cfa, p, wb, 0, y));
        for x in fast_cols.clone() {
            let m = &row_table[x % 6];
            let mut out = [0.0f32; 3];
            for (dy, line) in lines.iter().enumerate() {
                let win = &line[x - 1..x + 2];
                for (dx, &v) in win.iter().enumerate() {
                    let coef = &m[dy * 3 + dx];
                    out[0] += v * coef[0];
                    out[1] += v * coef[1];
                    out[2] += v * coef[2];
                }
            }
            write(row, x, out);
        }
        for x in fast_cols.end..w {
            write(row, x, xtrans_pixel_edge(cfa, p, wb, x, y));
        }
    });

    CameraRgb {
        width: w,
        height: h,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Channel::{B, G, R};

    /// Mẫu X-Trans chuẩn của Fujifilm (6×6).
    const XTRANS: [[Channel; 6]; 6] = [
        [G, G, R, G, G, B],
        [G, G, B, G, G, R],
        [B, R, G, R, B, G],
        [G, G, B, G, G, R],
        [G, G, R, G, G, B],
        [R, B, G, B, R, G],
    ];

    const BAYERS: [[[Channel; 2]; 2]; 4] = [[[R, G], [G, B]], [[B, G], [G, R]], [[G, R], [B, G]], [[G, B], [R, G]]];

    /// Ảnh CFA một màu đồng nhất `vals` (sau WB), giá trị thô = `vals / wb`.
    fn uniform(pattern: CfaPattern, w: usize, h: usize, vals: [f32; 3], wb: [f32; 3]) -> CfaImage {
        let data = (0..w * h)
            .map(|i| {
                let ch = pattern.at(i / w, i % w) as usize;
                vals[ch] / wb[ch]
            })
            .collect();
        CfaImage {
            width: w,
            height: h,
            pattern,
            data,
        }
    }

    /// Ảnh CFA ngẫu nhiên (LCG cố định) để so hai nhánh.
    fn random(pattern: CfaPattern, w: usize, h: usize) -> CfaImage {
        let mut state = 12_345u64;
        let data = (0..w * h)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (state >> 40) as f32 / (1u64 << 24) as f32
            })
            .collect();
        CfaImage {
            width: w,
            height: h,
            pattern,
            data,
        }
    }

    fn assert_uniform(rgb: &CameraRgb, vals: [f32; 3]) {
        for (i, px) in rgb.data.as_chunks::<3>().0.iter().enumerate() {
            for c in 0..3 {
                assert!(
                    (px[c] - vals[c]).abs() < 1e-4,
                    "điểm ({}, {}) kênh {c}: {} ≠ {}",
                    i % rgb.width,
                    i / rgb.width,
                    px[c],
                    vals[c]
                );
            }
        }
    }

    #[test]
    fn bayer_mhc_preserves_uniform_color() {
        // Cả 4 cách sắp mẫu Bayer, kích thước lẻ/chẵn, kể cả 2 px sát biên.
        let vals = [0.4f32, 0.5, 0.2];
        let wb = [2.1f32, 1.0, 1.6];
        for p in BAYERS {
            for (w, h) in [(8, 8), (13, 9), (5, 5), (3, 4)] {
                let cfa = uniform(CfaPattern::Bayer(p), w, h, vals, wb);
                assert_uniform(&demosaic_cfa(&cfa, wb), vals);
            }
        }
    }

    #[test]
    fn bayer_fast_path_matches_edge_path() {
        let wb = [2.1f32, 1.0, 1.6];
        for p in BAYERS {
            let cfa = random(CfaPattern::Bayer(p), 37, 23);
            let rgb = demosaic_cfa(&cfa, wb);
            for y in 0..cfa.height {
                for x in 0..cfa.width {
                    let want = bayer_pixel_edge(&cfa, &p, wb, x, y).map(|v| v.max(0.0));
                    let got = &rgb.data[(y * cfa.width + x) * 3..][..3];
                    for c in 0..3 {
                        assert!((got[c] - want[c]).abs() < 1e-5, "({x}, {y}) kênh {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn xtrans_preserves_uniform_color() {
        let vals = [0.4f32, 0.5, 0.2];
        let wb = [1.9f32, 1.0, 1.4];
        for (w, h) in [(12, 12), (17, 11), (3, 3)] {
            let cfa = uniform(CfaPattern::XTrans(XTRANS), w, h, vals, wb);
            assert_uniform(&demosaic_cfa(&cfa, wb), vals);
        }
    }

    #[test]
    fn xtrans_fast_path_matches_edge_path() {
        let wb = [1.9f32, 1.0, 1.4];
        let cfa = random(CfaPattern::XTrans(XTRANS), 31, 19);
        let rgb = demosaic_cfa(&cfa, wb);
        for y in 0..cfa.height {
            for x in 0..cfa.width {
                let want = xtrans_pixel_edge(&cfa, &XTRANS, wb, x, y).map(|v| v.max(0.0));
                let got = &rgb.data[(y * cfa.width + x) * 3..][..3];
                for c in 0..3 {
                    assert!((got[c] - want[c]).abs() < 1e-5, "({x}, {y}) kênh {c}");
                }
            }
        }
    }
}
