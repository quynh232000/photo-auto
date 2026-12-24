//! Bước 5–6 của pipeline màu (05-pipeline-spec §2): Tương phản và **tone map** đưa ảnh scene-linear về
//! ảnh hiển thị. Đây là phần khác nhau giữa hai thế hệ engine ([`Engine`]).
//!
//! **Engine 2** ([`ToneMap::film`]) được chọn để recipe mặc định ra ảnh giống JPEG của máy. Với
//! `q = x^c`:
//!
//! ```text
//! y = gain · q / (q + knee),   gain = (w + knee) / w,   w = W^c
//! ```
//!
//! - `0,18 → 0,18`: xám trung tính giữ nguyên ở mọi mức phơi sáng và tương phản.
//! - `W → 1`: điểm trắng `W` là mức **cảm biến bão hoà** sau khi nhân phơi sáng, nên tăng Phơi sáng
//!   không cắt thêm chi tiết vùng sáng nào mà cảm biến còn ghi được. `W` không xuống dưới
//!   [`MIN_WHITE`]: giảm Phơi sáng mạnh thì vùng cháy thành xám, như phim và như Lightroom.
//! - Tương phản đổi số mũ `c`, hai đầu mút vẫn ghim, nên kéo hết cỡ cũng không cháy sáng hay bệt đen.
//!
//! `c = 1,6` là giá trị cho sai số nhỏ nhất so với JPEG của máy, đo trên 313 ảnh cưới (Sony A7 III) và
//! 24 file mẫu của 16 dòng máy (05 §2, bước 6).
//!
//! **Engine 1** ([`ToneMap::reinhard`]) giữ cho recipe cũ: Reinhard mở rộng, không có nền phơi sáng.
//!
//! Preview GPU chạy lại đúng các công thức này (`packages/gl-pipeline`: `math.ts`, `shaders.ts`); đổi
//! hằng số ở đây phải đổi cả bên đó.

/// Mức xám trung tính scene-linear, cũng là mức hiển thị của nó ở engine 2.
pub(crate) const MID_GRAY: f32 = 0.18;

/// Nền phơi sáng (EV) dùng khi không đo được từ JPEG của máy, và cho ảnh nguồn là JPEG. Là giá trị phổ
/// biến của các dòng máy đã đo (0,5–1,9).
pub const NOMINAL_BASELINE_EV: f32 = 1.2;

/// Số mũ `c` của engine 2 khi Tương phản = 0.
const FILM_POWER: f32 = 1.6;
/// Tương phản ±100 nhân hoặc chia số mũ cho `2^(100 / 160) ≈ 1,54`.
const CONTRAST_OCTAVE: f32 = 160.0;
/// Điểm trắng thấp nhất của engine 2. Thấp hơn nữa thì đường cong không còn đi qua được cả xám trung tính
/// lẫn điểm trắng khi giảm hết Tương phản.
const MIN_WHITE: f32 = 1.2;

/// Điểm trắng của Reinhard mở rộng (engine 1): `x = 16 → y = 1`.
const REINHARD_WHITE_SQ: f32 = 256.0;

/// Thế hệ engine màu, suy từ `engine_version` của recipe. Ảnh hưởng nền phơi sáng, tone map, Tương phản và
/// mức nâng của Blacks; các bước khác giống nhau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// `1.x`: không có nền phơi sáng, Reinhard mở rộng.
    V1,
    /// `2.x`: nền phơi sáng đo theo từng ảnh, tone map [`ToneMap::film`].
    V2,
}

impl Engine {
    /// Engine của một `engine_version` dạng `major.minor.patch`. Chỉ xét `major`; bản lạ (recipe do app
    /// mới hơn ghi) dùng engine mới nhất biết được.
    pub fn of(version: &str) -> Self {
        if version.split('.').next() == Some("1") {
            Self::V1
        } else {
            Self::V2
        }
    }

    /// `engine_version` để ghi vào recipe có các con số tính cho engine này.
    pub fn version(self) -> &'static str {
        match self {
            Self::V1 => "1.0.0",
            Self::V2 => crate::recipe::ENGINE_VERSION,
        }
    }
}

/// Tương phản + tone map của **một kênh** Rec.2020: scene-linear đã nhân phơi sáng → hiển thị tuyến tính.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToneMap {
    /// Engine 1: `0,18 · (x / 0,18)^k`, rồi `x(1 + x/256) / (1 + x)`.
    Reinhard {
        /// Hệ số tương phản `k = 1 + contrast / 200`.
        contrast: f32,
    },
    /// Engine 2: `gain · x^power / (x^power + knee)`.
    Film {
        /// Số mũ `c`: độ dốc ở vùng tối.
        power: f32,
        /// Giá trị tiệm cận trên (> 1); phần vượt 1 bị cắt sau khi đổi sang Rec.709.
        gain: f32,
        /// Vị trí vai của đường cong, theo đơn vị `x^power`.
        knee: f32,
    },
}

impl ToneMap {
    /// Đường cong của `engine`.
    ///
    /// - `exposure_ev`: tổng EV đã nhân vào ảnh, gồm cả nền phơi sáng (engine 1 không dùng).
    /// - `contrast`: thanh Tương phản, −100..=100.
    pub fn new(engine: Engine, exposure_ev: f32, contrast: f32) -> Self {
        match engine {
            Engine::V1 => Self::reinhard(contrast),
            Engine::V2 => Self::film(exposure_ev, contrast),
        }
    }

    /// Đường cong của engine 1.
    pub fn reinhard(contrast: f32) -> Self {
        Self::Reinhard {
            contrast: 1.0 + contrast / 200.0,
        }
    }

    /// Đường cong của engine 2 (tham số như [`Self::new`]).
    pub fn film(exposure_ev: f32, contrast: f32) -> Self {
        let power = FILM_POWER * (contrast.clamp(-100.0, 100.0) / CONTRAST_OCTAVE).exp2();
        let white = exposure_ev.exp2().max(MIN_WHITE).powf(power);
        let gray = MID_GRAY.powf(power);
        let knee = (1.0 - MID_GRAY) * gray * white / (MID_GRAY * white - gray);
        Self::Film {
            power,
            gain: (white + knee) / white,
            knee,
        }
    }

    /// Giá trị hiển thị tuyến tính của `x` (âm coi như 0). Có thể vượt 1 ở vùng cháy.
    #[inline]
    pub fn eval(&self, x: f32) -> f32 {
        let x = x.max(0.0);
        match *self {
            Self::Reinhard { contrast } => {
                let c = if (contrast - 1.0).abs() > 1e-6 && x > 0.0 {
                    MID_GRAY * (contrast * (x / MID_GRAY).log2()).exp2()
                } else {
                    x
                };
                (c * (1.0 + c / REINHARD_WHITE_SQ)) / (1.0 + c)
            }
            Self::Film { power, gain, knee } => {
                // Dạng chia này đúng cả ở hai đầu: `q = 0` cho 0, `q` tràn thành vô cực cho `gain`.
                gain / (1.0 + knee / x.powf(power))
            }
        }
    }

    /// Phép ngược của [`Self::eval`]: giá trị scene-linear hiển thị ra `y` (0..=1).
    pub fn inverse(&self, y: f32) -> f32 {
        let y = y.clamp(0.0, 1.0);
        match *self {
            Self::Reinhard { contrast } => {
                // c²/256 + (1 − y)·c − y = 0, lấy nghiệm dương (dạng không trừ hai số gần nhau).
                let b = 1.0 - y;
                let c = 2.0 * y / (b + (b * b + 4.0 * y / REINHARD_WHITE_SQ).sqrt());
                MID_GRAY * (c / MID_GRAY).powf(1.0 / contrast)
            }
            Self::Film { power, gain, knee } => (y * knee / (gain - y)).powf(1.0 / power),
        }
    }
}

/// Tổng EV (gồm cả nền phơi sáng) để một điểm có luminance `scene` hiển thị ra đúng mức `display` ở engine
/// 2, Tương phản = 0. Cả hai là giá trị tuyến tính; `scene` > 0, `display` trong `(0, 1)`.
pub fn film_exposure_for(scene: f32, display: f32) -> f32 {
    // Đường cong phụ thuộc EV qua điểm trắng, nhưng rất yếu (0,02 EV mỗi stop) nên lặp hội tụ ngay.
    let mut ev = NOMINAL_BASELINE_EV;
    for _ in 0..4 {
        ev = (ToneMap::film(ev, 0.0).inverse(display) / scene).log2();
    }
    ev
}

/// EV phải cộng thêm vào phơi sáng của một recipe engine 1 khi chuyển sang engine 2, để phần ảnh đang hiển
/// thị ở mức `display` (tuyến tính, trong `(0, 1)`) vẫn sáng như cũ trên ảnh có nền `baseline_ev`.
///
/// Hai đường cong khác hình dạng nên chỉ một mức sáng giữ được đúng tuyệt đối; các mức khác đổi theo tương
/// phản mới. Sai số do coi điểm trắng cố định: dưới 0,05 EV.
pub fn engine_upgrade_shift(baseline_ev: f32, display: f32) -> f32 {
    let new = ToneMap::film(NOMINAL_BASELINE_EV, 0.0).inverse(display);
    let old = ToneMap::reinhard(0.0).inverse(display);
    (new / old).log2() - baseline_ev
}

/// Phần chỉnh sáng thêm `offset_ev` (EV) của engine 1 cho vùng vốn hiển thị ở mức `display`, đổi sang engine 2
/// để vùng đó vẫn hiện ra sáng như cũ. Engine 2 dốc hơn quanh da người nên cần chỉnh ít hơn: ở mức da mặc định,
/// +1,05 EV thành +0,62 EV.
pub fn engine_upgrade_offset(offset_ev: f32, display: f32) -> f32 {
    let (old, new) = (ToneMap::reinhard(0.0), ToneMap::film(NOMINAL_BASELINE_EV, 0.0));
    let moved = old.eval(old.inverse(display) * offset_ev.exp2());
    (new.inverse(moved) / new.inverse(display)).log2()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32, tolerance: f32) {
        assert!((a - b).abs() <= tolerance, "{a} ≠ {b}");
    }

    #[test]
    fn engine_follows_the_major_version() {
        assert_eq!(Engine::of("1.0.0"), Engine::V1);
        assert_eq!(Engine::of("1.7.2"), Engine::V1);
        assert_eq!(Engine::of("2.0.0"), Engine::V2);
        // Bản lạ hoặc hỏng: engine mới nhất.
        assert_eq!(Engine::of("10.1.0"), Engine::V2);
        assert_eq!(Engine::of(""), Engine::V2);
        for engine in [Engine::V1, Engine::V2] {
            assert_eq!(Engine::of(engine.version()), engine);
        }
    }

    /// Xám trung tính và điểm trắng ghim ở mọi phơi sáng và tương phản; đường cong luôn tăng.
    #[test]
    fn film_pins_gray_and_white_and_never_inverts() {
        for ev in [-6.0f32, -1.0, 0.0, 0.5, 1.2, 3.0, 8.0] {
            for contrast in [-100.0f32, -40.0, 0.0, 40.0, 100.0] {
                let map = ToneMap::film(ev, contrast);
                close(map.eval(0.18), 0.18, 1e-4);
                close(map.eval(ev.exp2().max(MIN_WHITE)), 1.0, 1e-4);
                assert_eq!(map.eval(0.0), 0.0);
                assert_eq!(map.eval(-1.0), 0.0);
                let mut previous = 0.0;
                for i in 0..400 {
                    let y = map.eval((i as f32 / 20.0 - 14.0).exp2());
                    assert!(y >= previous && y.is_finite(), "ev {ev} tương phản {contrast}, mẫu {i}");
                    previous = y;
                }
            }
        }
        assert!(ToneMap::film(1.2, 100.0).eval(f32::MAX).is_finite());
    }

    #[test]
    fn contrast_darkens_shadows_and_brightens_highlights() {
        let at = |contrast: f32, x: f32| ToneMap::film(1.2, contrast).eval(x);
        assert!(at(60.0, 0.05) < at(0.0, 0.05) && at(0.0, 0.05) < at(-60.0, 0.05));
        assert!(at(60.0, 0.8) > at(0.0, 0.8) && at(0.0, 0.8) > at(-60.0, 0.8));
    }

    #[test]
    fn inverse_undoes_eval() {
        for map in [
            ToneMap::reinhard(0.0),
            ToneMap::reinhard(35.0),
            ToneMap::film(1.2, 0.0),
            ToneMap::film(-2.0, -100.0),
            ToneMap::film(4.0, 80.0),
        ] {
            for x in [0.0f32, 1e-3, 0.02, 0.18, 0.6, 1.1] {
                close(map.inverse(map.eval(x)), x, 1e-3 * x.max(1e-3));
            }
        }
    }

    /// Chỉnh thêm bao nhiêu ở engine cũ thì sau khi đổi vẫn sáng đúng như thế, kể cả chỉnh hết cỡ.
    #[test]
    fn upgraded_offsets_show_the_same_brightness() {
        let (old, new) = (ToneMap::reinhard(0.0), ToneMap::film(NOMINAL_BASELINE_EV, 0.0));
        for display in [0.2f32, 0.366, 0.5] {
            for offset in [-5.0f32, -0.7, 0.0, 0.3, 1.05, 5.0] {
                let was = old.eval(old.inverse(display) * offset.exp2()).min(1.0);
                let ev = engine_upgrade_offset(offset, display);
                close(new.eval(new.inverse(display) * ev.exp2()), was, 1e-3);
            }
        }
        close(engine_upgrade_offset(1.05, 0.366), 0.62, 0.01);
    }

    #[test]
    fn exposure_for_a_display_level_reaches_it() {
        for scene in [0.01f32, 0.08, 0.3, 0.9] {
            for display in [0.05f32, 0.18, 0.37, 0.8] {
                let ev = film_exposure_for(scene, display);
                close(ToneMap::film(ev, 0.0).eval(scene * ev.exp2()), display, 2e-3);
            }
        }
    }
}
