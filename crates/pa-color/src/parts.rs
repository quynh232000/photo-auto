//! Mang chỉnh sửa từ ảnh này sang ảnh khác (05-pipeline-spec §3.1): dán, áp cho nhiều ảnh, áp preset.
//!
//! Recipe chia thành các [`EditPart`]; người dùng chọn phần nào được mang theo. Những gì chỉ đúng với chính một ảnh (kết
//! quả cân theo cảnh, engine màu, vật đã xoá, vùng tự vẽ, mức da riêng từng người) không thuộc phần nào nên không bao
//! giờ đi theo. Khớp `takeParts` ở `modules/develop/lib/parts.ts`.

use crate::local::MAX_LOCAL_AREAS;
use crate::recipe::{EditRecipe, LocalArea, LocalShape, TEMP_RANGE};
use serde::{Deserialize, Serialize};

/// Một phần chỉnh sửa mang được sang ảnh khác.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditPart {
    /// Phơi sáng.
    Exposure,
    /// Nhiệt độ màu và ngả màu.
    WhiteBalance,
    /// Tương phản, vùng sáng, vùng tối, điểm trắng, điểm đen, đường cong.
    Tone,
    /// Độ rực, bão hoà, từng màu, màu theo vùng sáng tối, LUT.
    Color,
    /// Độ trong, viền ảnh, hạt phim, khử nhiễu.
    Effects,
    /// Mức chỉnh da chung của ảnh.
    Skin,
    /// Các vùng Người và Nền chưa tô cọ.
    Areas,
    /// Khung cắt và góc xoay.
    Crop,
}

impl EditPart {
    /// Những phần mà một preset mang theo; `include_wb_exposure`: preset có cả phơi sáng và cân bằng trắng.
    pub fn of_preset(include_wb_exposure: bool) -> &'static [EditPart] {
        const ALL: &[EditPart] = &[
            EditPart::Tone,
            EditPart::Color,
            EditPart::Effects,
            EditPart::Exposure,
            EditPart::WhiteBalance,
        ];
        if include_wb_exposure { ALL } else { &ALL[..3] }
    }
}

impl EditRecipe {
    /// Nhận các phần `parts` của ảnh khác hoặc của preset, sửa lại cho hợp với ảnh này:
    ///
    /// - Nhiệt độ màu: ấm lên **bằng mức** ảnh nguồn đã ấm lên so với nền của nó (tính bằng mired), vì nền của hai ảnh
    ///   có thể khác nhau sau khi cân theo cảnh.
    /// - Khử nhiễu: chỉ đổi khi nguồn có khử nhiễu, vì nhiễu nhiều hay ít là tuỳ từng ảnh.
    /// - Vùng chỉnh riêng: các vùng Người và Nền đang chỉnh mà chưa tô cọ của nguồn thay cho vùng cùng loại của ảnh này;
    ///   nguồn không có vùng nào như vậy thì giữ nguyên.
    /// - Tên preset đi cùng khi mang cả tông lẫn màu; mang một nửa thì ảnh vẫn tính là theo preset cũ của nó.
    pub fn take_parts(&mut self, from: &EditRecipe, parts: &[EditPart]) {
        let mut fitted = from.clone();
        fitted.basic.temp_offset = self.matching_temp_offset(from);
        if fitted.effects.denoise == 0.0 {
            fitted.effects.denoise = self.effects.denoise;
        }
        fitted.local = self.areas_with_people_of(from);
        self.set_parts(&fitted, parts);
    }

    /// Đặt các phần `parts` y hệt `from`, không sửa gì. Dùng để trả một ảnh về bản trước đó của chính nó.
    pub fn set_parts(&mut self, from: &EditRecipe, parts: &[EditPart]) {
        let (basic, source) = (&mut self.basic, &from.basic);
        for part in parts {
            match part {
                EditPart::Exposure => basic.exposure = source.exposure,
                EditPart::WhiteBalance => {
                    basic.temp_offset = source.temp_offset;
                    basic.tint_offset = source.tint_offset;
                }
                EditPart::Tone => {
                    basic.contrast = source.contrast;
                    basic.highlights = source.highlights;
                    basic.shadows = source.shadows;
                    basic.whites = source.whites;
                    basic.blacks = source.blacks;
                    self.tone_curve = from.tone_curve.clone();
                }
                EditPart::Color => {
                    basic.vibrance = source.vibrance;
                    basic.saturation = source.saturation;
                    self.hsl = from.hsl.clone();
                    self.grade = from.grade;
                    self.lut_ref = from.lut_ref.clone();
                }
                EditPart::Effects => self.effects = from.effects,
                EditPart::Skin => self.skin.set_level(from.skin.level()),
                EditPart::Areas => self.local = from.local.clone(),
                EditPart::Crop => self.crop = from.crop,
            }
        }
        if parts.contains(&EditPart::Tone) && parts.contains(&EditPart::Color) {
            self.preset_ref = from.preset_ref.clone();
        }
    }

    /// `true` khi các phần `parts` của hai recipe y hệt nhau.
    pub fn same_parts(&self, other: &EditRecipe, parts: &[EditPart]) -> bool {
        let mut copy = self.clone();
        copy.set_parts(other, parts);
        copy == *self
    }

    /// Độ lệch nhiệt độ màu (Kelvin) để ảnh này ấm lên bằng mức `from` đã ấm lên so với nền của nó.
    fn matching_temp_offset(&self, from: &EditRecipe) -> f32 {
        let (base, from_base) = (self.normalized_temp(), from.normalized_temp());
        if base == from_base {
            return from.basic.temp_offset;
        }
        let (low, high) = TEMP_RANGE;
        let mired = |kelvin: f32| 1e6 / kelvin;
        let moved = mired(from.effective_temp()) - mired(from_base);
        // Kẹp trước khi chia, để không bao giờ chia cho số ≤ 0.
        let temp = 1e6 / (mired(base) + moved).clamp(mired(high), mired(low));
        (temp - base).round()
    }

    /// Các vùng chỉnh riêng của ảnh này sau khi nhận những vùng Người và Nền mang sang được của `from`.
    fn areas_with_people_of(&self, from: &EditRecipe) -> Vec<LocalArea> {
        let portable = |a: &LocalArea| a.shape == LocalShape::Person && a.strokes.is_empty();
        let active = from.local_areas().iter().filter(|a| portable(a) && a.is_active());
        let mut carried: Vec<LocalArea> = active.cloned().collect();
        let mut areas = self.local.clone();
        if carried.is_empty() {
            return areas;
        }
        areas.retain(|a| !portable(a));
        areas.truncate(MAX_LOCAL_AREAS - carried.len());
        for area in &mut carried {
            // Chép về chính ảnh nguồn sau khi đã tô thêm vùng đó: hai vùng không được trùng định danh.
            while areas.iter().any(|own| own.id == area.id) {
                area.id.push('+');
            }
        }
        areas.append(&mut carried);
        areas
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{CropRect, LocalStroke, LutRef, PresetRef, SkinPerson};

    const EVERY_PART: [EditPart; 8] = [
        EditPart::Exposure,
        EditPart::WhiteBalance,
        EditPart::Tone,
        EditPart::Color,
        EditPart::Effects,
        EditPart::Skin,
        EditPart::Areas,
        EditPart::Crop,
    ];

    fn person_area(id: &str, exposure: f32) -> LocalArea {
        LocalArea {
            id: id.to_owned(),
            shape: LocalShape::Person,
            exposure,
            ..LocalArea::default()
        }
    }

    /// Recipe có chỉnh ở mọi phần, và ở cả những chỗ không bao giờ được mang theo.
    fn busy() -> EditRecipe {
        let mut r = EditRecipe {
            engine_version: "1.0.0".to_owned(),
            lut_ref: Some(LutRef::default()),
            preset_ref: Some(PresetRef::default()),
            crop: Some(CropRect::default()),
            local: vec![person_area("người", 0.5)],
            retouch_ops: vec![serde_json::from_str(r#"{"kind":"waist","id":"b"}"#).unwrap()],
            ..EditRecipe::default()
        };
        r.normalize.ev = 0.4;
        r.basic.exposure = 0.7;
        r.basic.temp_offset = 300.0;
        r.basic.tint_offset = 5.0;
        r.basic.contrast = 10.0;
        r.basic.highlights = 11.0;
        r.basic.shadows = 12.0;
        r.basic.whites = 13.0;
        r.basic.blacks = 14.0;
        r.basic.vibrance = 15.0;
        r.basic.saturation = 16.0;
        r.tone_curve.points_red = vec![[0.0, 0.1], [1.0, 1.0]];
        r.hsl.orange.s = -8.0;
        r.grade.shadows.s = 12.0;
        r.effects.vignette = -20.0;
        r.skin.smooth = 30.0;
        r.skin.people = vec![SkinPerson::default()];
        r
    }

    /// Chọn phần nào thì chỉ phần đó đổi; chọn hết thì mọi thứ mang được đều sang, và không gì hơn.
    #[test]
    fn each_part_carries_exactly_its_own_settings() {
        let (from, own) = (busy(), EditRecipe::default());
        for (i, part) in EVERY_PART.into_iter().enumerate() {
            let mut r = own.clone();
            r.take_parts(&from, &[part]);
            assert!(r.same_parts(&from, &[part]), "{part:?}");
            let others = [&EVERY_PART[..i], &EVERY_PART[i + 1..]].concat();
            assert!(r.same_parts(&own, &others), "{part:?} kéo theo phần khác");
            assert!(!r.same_parts(&own, &[part]), "{part:?} không đổi gì");
        }
        let mut all = own.clone();
        all.take_parts(&from, &EVERY_PART);
        let mut wanted = from.clone();
        wanted.engine_version.clone_from(&own.engine_version);
        wanted.normalize = own.normalize.clone();
        wanted.retouch_ops.clear();
        wanted.skin.people.clear();
        assert_eq!(all, wanted);
        all.take_parts(&EditRecipe::default(), &[]);
        assert_eq!(all, wanted);
    }

    /// Ảnh dưới đèn vàng và ảnh ngoài trời ấm lên như nhau, dù số Kelvin khác nhau; cùng nền thì chép đúng con số.
    #[test]
    fn white_balance_moves_both_photos_by_the_same_warmth() {
        let balanced = |temp: f32| {
            let mut r = EditRecipe::default();
            r.normalize.temp = temp;
            r
        };
        let warmth = |r: &EditRecipe| 1e6 / r.normalized_temp() - 1e6 / r.effective_temp();
        let mut from = balanced(6500.0);
        from.basic.temp_offset = 800.0;
        let mut lamp = balanced(3200.0);
        lamp.take_parts(&from, &[EditPart::WhiteBalance]);
        assert!(
            (warmth(&lamp) - warmth(&from)).abs() < 0.1,
            "{}",
            lamp.basic.temp_offset
        );
        assert!(lamp.basic.temp_offset < 250.0);

        let mut same = balanced(6500.0);
        same.take_parts(&from, &[EditPart::WhiteBalance]);
        assert_eq!(same.basic.temp_offset, 800.0);
        // Nguồn chưa chỉnh nhiệt độ thì ảnh nhận cũng về nền của nó.
        lamp.take_parts(&balanced(5000.0), &[EditPart::WhiteBalance]);
        assert_eq!(lamp.basic.temp_offset, 0.0);
        // Ảnh đã ở gần trần: dừng ở trần chứ không tràn số.
        from.basic.temp_offset = 18_000.0;
        let mut shade = balanced(20_000.0);
        shade.take_parts(&from, &[EditPart::WhiteBalance]);
        assert_eq!(shade.effective_temp(), 25_000.0);
    }

    /// Preset không có khử nhiễu nên ảnh giữ mức của nó; chép từ một ảnh có khử nhiễu thì nhận mức đó.
    #[test]
    fn denoise_follows_only_when_the_source_has_it() {
        let mut photo = EditRecipe::default();
        (photo.effects.denoise, photo.effects.grain) = (40.0, 10.0);
        let mut from = EditRecipe::default();
        from.effects.vignette = -20.0;
        photo.take_parts(&from, EditPart::of_preset(false));
        let got = photo.effects;
        assert_eq!((got.vignette, got.grain, got.denoise), (-20.0, 0.0, 40.0));
        from.effects.denoise = 15.0;
        photo.take_parts(&from, EditPart::of_preset(false));
        assert_eq!(photo.effects.denoise, 15.0);
    }

    /// Preset chỉ đụng tới tông, màu và hiệu ứng, thêm phơi sáng và cân bằng trắng nếu được đánh dấu.
    #[test]
    fn presets_leave_exposure_alone_unless_marked() {
        let preset = busy();
        for marked in [false, true] {
            let mut photo = EditRecipe::default();
            photo.take_parts(&preset, EditPart::of_preset(marked));
            assert_eq!(photo.basic.contrast, 10.0);
            assert_eq!(photo.preset_ref, preset.preset_ref);
            assert_eq!(photo.basic.exposure != 0.0, marked);
            let rest = [EditPart::Skin, EditPart::Areas, EditPart::Crop];
            assert!(photo.same_parts(&EditRecipe::default(), &rest));
        }
    }

    /// Mang cả tông lẫn màu thì ảnh tính là dùng preset của nguồn; mang một nửa thì vẫn theo preset cũ.
    #[test]
    fn preset_name_needs_both_tone_and_color() {
        let own = Some(PresetRef {
            id: "của-tôi".to_owned(),
            strength: 0.5,
        });
        let mut photo = EditRecipe {
            preset_ref: own.clone(),
            ..EditRecipe::default()
        };
        photo.take_parts(&busy(), &[EditPart::Color]);
        assert_eq!(photo.preset_ref, own);
        photo.take_parts(&EditRecipe::default(), &[EditPart::Color, EditPart::Tone]);
        assert_eq!(photo.preset_ref, None);
    }

    /// Vùng Người, Nền chưa tô cọ thì mang sang được; vùng vẽ tay của ảnh nhận giữ nguyên.
    #[test]
    fn only_untouched_person_areas_are_carried() {
        let linear = LocalShape::Linear {
            from: [0.5, 0.0],
            to: [0.5, 0.5],
        };
        let drawn = LocalArea {
            shape: linear,
            ..person_area("b", 1.0)
        };
        let painted = LocalArea {
            strokes: vec![LocalStroke::default()],
            ..person_area("a", 0.3)
        };
        let mut own = EditRecipe {
            local: vec![painted, drawn.clone(), person_area("c", 2.0)],
            ..EditRecipe::default()
        };
        let before = own.local.clone();
        own.take_parts(&EditRecipe::default(), &EVERY_PART);
        assert_eq!(own.local, before, "nguồn không có vùng nào mang được");

        let from = EditRecipe {
            local: vec![person_area("a", 0.5), drawn],
            ..EditRecipe::default()
        };
        own.take_parts(&from, &[EditPart::Areas]);
        let got: Vec<_> = own.local.iter().map(|a| (a.id.as_str(), a.exposure)).collect();
        assert_eq!(got, [("a", 0.3), ("b", 1.0), ("a+", 0.5)]);
    }
}
