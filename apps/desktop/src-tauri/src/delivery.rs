//! Soát lỗi trước khi giao (02-domain W6c, 06-feature-ideas §5): đọc bộ ảnh sắp giao và chỉ ra những ảnh đáng nghi
//! kèm lý do. Không tự sửa gì.
//!
//! Ba phép kiểm, chọn vì ít báo nhầm:
//! - **nhảy sáng, nhảy màu** so với ảnh cùng cảnh ([`crate::delivery_tone`]);
//! - **gần trùng**: hai ảnh cùng khoảnh khắc, bố cục gần như y hệt, cùng được giao;
//! - **bỏ sót**: ảnh nằm trong bộ sưu tập (vd. "Khách chọn") mà không có trong bộ giao.
//!
//! Người dùng đánh dấu "cố ý" thì mục đó được nhớ trong catalog và không báo lại. Dấu gắn với ảnh (hoặc cặp ảnh),
//! không gắn với giá trị chỉnh.

use crate::ai::KIND_EMBEDDING;
use crate::baseline::Baselines;
use crate::delivery_tone::{ToneFinding, ToneInput, ToneIssue, find_outliers};
use crate::develop::cache_name;
use crate::frame_server::FrameServer;
use crate::normalize::{self, Recipes, ScenePhotoView, view};
use crate::{luts, measure, proxy};
use pa_ai::{IMAGE_EMBEDDING, cosine, from_f16_bytes};
use pa_catalog::{Catalog, DeliveryException, Photo, PhotoFilter, PhotoId, Scene};
use pa_color::Lut3D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Tên phép kiểm trong bảng `delivery_exception`.
const CHECK_TONE: &str = "tone";
const CHECK_DUPLICATE: &str = "duplicate";
const CHECK_FORGOTTEN: &str = "forgotten";

/// Cosine embedding từ mức này là gần trùng. Hiệu chỉnh bằng mắt trên 314 ảnh cưới mà người chụp đã chọn: từ 0,97
/// là cùng bố cục, chỉ khác nét mặt hoặc tay chút ít; quanh 0,95 đã lẫn ảnh khác tư thế được giữ có chủ ý.
const DUPLICATE_SIMILARITY: f32 = 0.97;
/// Hai ảnh gần trùng chụp cách nhau tối đa chừng này (giây).
const DUPLICATE_GAP_S: i64 = 15;

/// Một mục đáng nghi.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Finding {
    /// Ảnh sáng hoặc màu khác hẳn các ảnh cùng cảnh.
    Tone {
        /// Ảnh lệch.
        photo: Box<ScenePhotoView>,
        /// Ảnh cùng cảnh để so.
        reference: Box<ScenePhotoView>,
        /// Lệch ở điểm nào.
        issues: Vec<ToneIssue>,
    },
    /// Các ảnh gần như y hệt cùng được giao.
    Duplicate {
        /// Từ 2 ảnh, theo thứ tự chụp.
        photos: Vec<Photo>,
    },
    /// Ảnh trong bộ sưu tập nhưng không có trong bộ giao.
    Forgotten {
        /// Ảnh bị thiếu.
        photo: Box<Photo>,
        /// Tên bộ sưu tập chứa nó.
        collection: String,
    },
}

/// Kết quả soát một bộ ảnh.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryReport {
    /// Số ảnh của bộ giao còn trong dự án.
    pub checked: usize,
    /// Số ảnh đã được so sáng và màu với cảnh. Ít hơn `checked` khi ảnh chưa cân theo cảnh hoặc cảnh quá ít ảnh.
    pub tone_judged: usize,
    /// Số ảnh có dữ liệu Phân tích AI để tìm ảnh gần trùng.
    pub compared: usize,
    /// Số mục không báo vì đã đánh dấu "cố ý".
    pub ignored: usize,
    /// Các mục đáng nghi: nhảy sáng/màu, gần trùng, rồi bỏ sót; trong mỗi loại theo thứ tự chụp.
    pub findings: Vec<Finding>,
}

/// Mục mà người dùng đánh dấu "cố ý".
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum IgnoredFinding {
    /// Ảnh lệch cảnh.
    Tone {
        /// Ảnh lệch.
        photo_id: PhotoId,
    },
    /// Nhóm ảnh gần trùng.
    Duplicate {
        /// Mọi ảnh của nhóm.
        photo_ids: Vec<PhotoId>,
    },
    /// Ảnh khách chọn không giao.
    Forgotten {
        /// Ảnh bị thiếu.
        photo_id: PhotoId,
    },
}

/// Nhớ một mục là "cố ý".
///
/// # Errors
/// Ảnh không còn trong dự án hoặc lỗi catalog, dạng chuỗi.
pub async fn ignore(catalog: &Catalog, finding: &IgnoredFinding) -> Result<(), String> {
    let items: Vec<DeliveryException> = match finding {
        IgnoredFinding::Tone { photo_id } => vec![DeliveryException::single(CHECK_TONE, *photo_id)],
        IgnoredFinding::Forgotten { photo_id } => vec![DeliveryException::single(CHECK_FORGOTTEN, *photo_id)],
        // Nhớ từng cặp: sau này thêm một ảnh trùng nữa vào nhóm thì ảnh đó vẫn được báo.
        IgnoredFinding::Duplicate { photo_ids } => photo_ids
            .iter()
            .enumerate()
            .flat_map(|(i, a)| {
                photo_ids[i + 1..]
                    .iter()
                    .map(|b| DeliveryException::pair(CHECK_DUPLICATE, *a, *b))
            })
            .collect(),
    };
    catalog.add_delivery_exceptions(&items).await.map_err(|e| e.to_string())
}

/// Soát bộ ảnh khớp `filter`, cùng bộ lọc mà màn Xuất dùng để lấy ảnh.
///
/// - `check_collections`: có tìm ảnh nằm trong bộ sưu tập mà thiếu trong bộ giao không. Chỉ có nghĩa khi bộ giao là
///   cả job; giao riêng một bộ sưu tập thì tắt.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn check(
    catalog: &Catalog,
    server: &FrameServer,
    filter: &PhotoFilter,
    check_collections: bool,
) -> Result<DeliveryReport, String> {
    let photos = catalog.photos(filter).await.map_err(|e| e.to_string())?;
    let known = catalog.delivery_exceptions().await.map_err(|e| e.to_string())?;
    let is_known = |check: &str, id: PhotoId| known.contains(&DeliveryException::single(check, id));

    let tone_set = ToneSet::load(catalog, &photos).await?;
    let tone = tokio::task::spawn_blocking(move || find_outliers(&tone_set.scenes, &tone_set.photos, &tone_set.luts))
        .await
        .map_err(|e| e.to_string())?;
    let embeddings = embeddings(catalog).await?;
    let compared = photos.iter().filter(|p| embeddings.contains_key(&p.id)).count();
    let pairs = duplicate_pairs(&photos, &embeddings);

    let by_id: HashMap<PhotoId, &Photo> = photos.iter().map(|p| (p.id, p)).collect();
    let baselines = Baselines::load(catalog).await?;
    let mut ignored = 0;
    let mut findings = Vec::new();
    for ToneFinding {
        photo,
        reference,
        issues,
    } in tone.findings
    {
        if is_known(CHECK_TONE, photo) {
            ignored += 1;
            continue;
        }
        let show = |id: PhotoId| view(catalog, server, &baselines, by_id[&id].clone());
        findings.push(Finding::Tone {
            photo: Box::new(show(photo).await?),
            reference: Box::new(show(reference).await?),
            issues,
        });
    }

    let (hidden, open): (Vec<_>, Vec<_>) = pairs
        .into_iter()
        .partition(|&(a, b)| known.contains(&DeliveryException::pair(CHECK_DUPLICATE, photos[a].id, photos[b].id)));
    ignored += groups(&hidden).len();
    findings.extend(groups(&open).into_iter().map(|group| Finding::Duplicate {
        photos: group.into_iter().map(|i| photos[i].clone()).collect(),
    }));

    if check_collections {
        let mut seen = HashSet::new();
        for collection in catalog.collections().await.map_err(|e| e.to_string())? {
            let filter = PhotoFilter {
                collection_id: Some(collection.id),
                ..PhotoFilter::default()
            };
            for photo in catalog.photos(&filter).await.map_err(|e| e.to_string())? {
                if by_id.contains_key(&photo.id) || !seen.insert(photo.id) {
                    continue;
                }
                if is_known(CHECK_FORGOTTEN, photo.id) {
                    ignored += 1;
                    continue;
                }
                findings.push(Finding::Forgotten {
                    photo: Box::new(photo),
                    collection: collection.name.clone(),
                });
            }
        }
    }
    Ok(DeliveryReport {
        checked: photos.len(),
        tone_judged: tone.judged,
        compared,
        ignored,
        findings,
    })
}

/// Mọi thứ mà [`find_outliers`] cần.
pub(crate) struct ToneSet {
    /// Các cảnh của dự án.
    pub scenes: Vec<Scene>,
    /// Ảnh được giao và đã có nền phơi sáng.
    pub photos: HashMap<PhotoId, ToneInput>,
    /// LUT sáng tạo mà các ảnh đó dùng. LUT mất khỏi kho thì không có ở đây; lúc xuất ảnh đó sẽ báo lỗi riêng.
    pub luts: HashMap<String, Lut3D>,
}

impl ToneSet {
    /// Đọc dữ liệu của `photos` từ catalog.
    ///
    /// # Errors
    /// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
    pub(crate) async fn load(catalog: &Catalog, photos: &[Photo]) -> Result<Self, String> {
        let scenes = normalize::load_scenes(catalog).await?;
        let recipes = Recipes::load(catalog).await?;
        let baselines = Baselines::load(catalog).await?;
        let mut skins = measure::skin_samples(catalog, photos).await?;
        let dir = &catalog.paths().normalize;
        let inputs: HashMap<PhotoId, ToneInput> = photos
            .iter()
            .filter_map(|p| {
                let recipe = recipes.get(p.id);
                let samples = skins.remove(&p.id).unwrap_or_default();
                let input = ToneInput {
                    baseline_ev: baselines.get(p)?,
                    proxy: proxy::path(dir, &cache_name(p, recipe.engine())),
                    skin: samples
                        .into_iter()
                        .max_by(|a, b| (a.size * a.score).total_cmp(&(b.size * b.score))),
                    recipe,
                };
                Some((p.id, input))
            })
            .collect();
        let hashes: HashSet<String> = inputs
            .values()
            .filter_map(|i| Some(i.recipe.lut_ref.as_ref()?.hash.clone()))
            .collect();
        let root = catalog.paths().root.clone();
        let luts = tokio::task::spawn_blocking(move || {
            hashes
                .into_iter()
                .filter_map(|hash| Some((luts::load_lut(&root, &hash).ok()?, hash)))
                .map(|(lut, hash)| (hash, lut))
                .collect()
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok(Self {
            scenes,
            photos: inputs,
            luts,
        })
    }
}

/// Embedding của mọi ảnh đã phân tích AI.
async fn embeddings(catalog: &Catalog) -> Result<HashMap<PhotoId, Vec<f32>>, String> {
    let rows = catalog
        .analyses_of_kind(KIND_EMBEDDING, &IMAGE_EMBEDDING.model_ref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter_map(|r| Some((r.photo_id, from_f16_bytes(&r.data?))))
        .collect())
}

/// Các cặp gần trùng, là vị trí trong `photos` (đã theo thứ tự chụp). Chỉ so ảnh cùng dòng máy, chụp cách nhau
/// không quá [`DUPLICATE_GAP_S`]; ảnh không có giờ chụp thì bỏ qua.
fn duplicate_pairs(photos: &[Photo], embeddings: &HashMap<PhotoId, Vec<f32>>) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for (i, a) in photos.iter().enumerate() {
        let (Some(start), Some(ea)) = (a.capture_time, embeddings.get(&a.id)) else {
            continue;
        };
        for (j, b) in photos.iter().enumerate().skip(i + 1) {
            if b.capture_time.is_none_or(|t| t - start > DUPLICATE_GAP_S) {
                break;
            }
            let same_camera = (&a.camera_make, &a.camera_model) == (&b.camera_make, &b.camera_model);
            if same_camera
                && embeddings
                    .get(&b.id)
                    .is_some_and(|eb| cosine(ea, eb) >= DUPLICATE_SIMILARITY)
            {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

/// Gộp các cặp có chung ảnh thành nhóm. Nhóm xếp theo ảnh đầu, ảnh trong nhóm theo thứ tự tăng dần.
fn groups(pairs: &[(usize, usize)]) -> Vec<Vec<usize>> {
    // `first[x]` = ảnh đầu của nhóm chứa x.
    let mut first: BTreeMap<usize, usize> = BTreeMap::new();
    for &(a, b) in pairs {
        let (ra, rb) = (*first.entry(a).or_insert(a), *first.entry(b).or_insert(b));
        let (keep, drop) = (ra.min(rb), ra.max(rb));
        first.values_mut().filter(|r| **r == drop).for_each(|r| *r = keep);
    }
    let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (x, r) in first {
        out.entry(r).or_default().push(x);
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalize::testutil::project;
    use pa_ai::to_f16_bytes;
    use pa_catalog::{Flag, FlagSource, NewAnalysis};
    use pa_render::LinearImage;

    #[test]
    fn pairs_sharing_a_photo_become_one_group() {
        assert_eq!(
            groups(&[(4, 5), (0, 2), (2, 3), (1, 5)]),
            [vec![0, 2, 3], vec![1, 4, 5]]
        );
        assert!(groups(&[]).is_empty());
    }

    /// Cả ba phép kiểm chạy trên một dự án đã cân, và mục "cố ý" không bị báo lại cho tới khi bỏ dấu.
    #[tokio::test]
    async fn finds_ignores_and_restores() {
        let p = project().await;
        normalize::run(&p.cat).await.expect("cân");
        let paths = p.cat.paths().clone();
        std::fs::create_dir_all(&paths.normalize).expect("thư mục");
        let img = LinearImage {
            width: 60,
            height: 40,
            rgb: (0..2400).map(|i| [((i % 60) as f32 / 10.0 - 5.0).exp2(); 3]).collect(),
        };
        // Ảnh 0 và 1 cùng một góc nhìn, các ảnh khác đều khác nhau.
        let mut items = Vec::new();
        for (i, &id) in p.ids.iter().enumerate() {
            let photo = p.cat.photo(id).await.expect("ảnh");
            let file = proxy::path(&paths.normalize, &photo.file_hash);
            proxy::Proxy::pack(&img).write(&file).expect("ghi");
            let angle = i.max(1) as f32 * 0.5;
            items.push(NewAnalysis {
                photo_id: id,
                kind: KIND_EMBEDDING.into(),
                model_ref: IMAGE_EMBEDDING.model_ref(),
                input_hash: photo.file_hash,
                payload: serde_json::Value::Null,
                data: Some(to_f16_bytes(&[angle.cos(), angle.sin()])),
            });
        }
        p.cat.save_analyses(&items).await.expect("embedding");
        let mut odd = p.recipe(7).await;
        odd.basic.exposure = -1.0;
        p.save(7, &odd).await;
        let client = [p.ids[3], p.ids[9]];
        p.cat
            .create_collection("Khách chọn", &client)
            .await
            .expect("bộ sưu tập");

        let server = FrameServer::start().await.expect("máy chủ");
        // Ảnh 9 bị loại nên không nằm trong bộ giao, dù khách đã chọn.
        p.cat
            .set_flag(&p.ids[9..], Flag::Reject, FlagSource::User)
            .await
            .expect("loại");
        let filter = measure::usable_photos();
        let soat = |all: bool| {
            let (p, server, filter) = (&p, &server, &filter);
            async move { check(&p.cat, server, filter, all).await.expect("soát") }
        };
        let r = soat(true).await;
        assert_eq!((r.checked, r.tone_judged, r.compared, r.ignored), (9, 9, 9, 0));
        let [
            Finding::Tone { photo, issues, .. },
            Finding::Duplicate { photos },
            Finding::Forgotten {
                photo: missing,
                collection,
            },
        ] = &r.findings[..]
        else {
            panic!("{:?}", r.findings)
        };
        assert_eq!((photo.photo.id, issues[0]), (p.ids[7], ToneIssue::Darker));
        assert_eq!(photos.iter().map(|p| p.id).collect::<Vec<_>>(), p.ids[..2]);
        assert_eq!((missing.id, collection.as_str()), (p.ids[9], "Khách chọn"));

        for finding in [
            IgnoredFinding::Tone { photo_id: p.ids[7] },
            IgnoredFinding::Duplicate {
                photo_ids: p.ids[..2].to_vec(),
            },
            IgnoredFinding::Forgotten { photo_id: p.ids[9] },
        ] {
            ignore(&p.cat, &finding).await.expect("cố ý");
        }
        let r = soat(true).await;
        assert_eq!((r.findings.len(), r.ignored), (0, 3));
        assert_eq!(soat(false).await.ignored, 2);
        p.cat.clear_delivery_exceptions().await.expect("bỏ dấu");
        assert_eq!(soat(true).await.findings.len(), 3);
    }
}
