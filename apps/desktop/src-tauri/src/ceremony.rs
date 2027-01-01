//! Đặt tên cảnh theo phần lễ (Lễ gia tiên, Vu quy, Rước dâu…) và đếm ảnh từng phần để biết phần nào còn ít
//! (02-domain: `Ceremony`, W3b).
//!
//! Người dùng đặt tên theo cảnh, nhưng nhãn lưu ở **từng ảnh**: cân lại, tách hay gộp cảnh đều không làm mất nhãn. Danh
//! sách phần thuộc về dự án (thiết lập [`SETTING`]), sửa được vì phong tục mỗi miền một khác.
//!
//! Khi xuất, mỗi phần có thể thành một thư mục con ([`photo_folders`]).

use pa_catalog::{Catalog, Flag, PhotoFilter, PhotoId, Scene};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Khoá thiết lập dự án: danh sách [`Ceremony`] theo thứ tự hiển thị.
const SETTING: &str = "ceremony.list";
/// Số ảnh tối thiểu mặc định của một phần. Giá trị khởi đầu, người dùng sửa được theo từng phần.
const DEFAULT_MIN: u32 = 5;
/// Số phần tối đa trong danh sách, và số ký tự tối đa của tên phần hay tên nhóm.
const MAX_ITEMS: usize = 60;
const MAX_NAME: usize = 60;
/// Thư mục xuất của ảnh chưa đặt phần lễ.
const UNASSIGNED_FOLDER: &str = "Chưa đặt phần lễ";

/// Bộ phần mặc định `(id, nhóm, tên)`, theo bộ section mẫu của Framory (framory-design §2.5). Id không được đổi: nhãn
/// của ảnh trỏ tới nó.
const DEFAULTS: [(&str, &str, &str); 14] = [
    ("nha-gai-gia-tien", "Nhà gái", "Lễ gia tiên"),
    ("nha-gai-vu-quy", "Nhà gái", "Vu quy"),
    ("nha-gai-tiec", "Nhà gái", "Tiệc nhà gái"),
    ("nha-trai-ruoc-dau", "Nhà trai", "Rước dâu"),
    ("nha-trai-gia-tien", "Nhà trai", "Lễ gia tiên"),
    ("nha-trai-tiec", "Nhà trai", "Tiệc nhà trai"),
    ("le-duong", "Lễ đường", "Nhà thờ / Chùa"),
    ("nha-hang-don-khach", "Nhà hàng", "Đón khách"),
    ("nha-hang-nghi-thuc", "Nhà hàng", "Nghi thức"),
    ("nha-hang-tiec", "Nhà hàng", "Tiệc"),
    ("chan-dung-doi", "Chân dung", "Cô dâu chú rể"),
    ("chan-dung-gia-dinh", "Chân dung", "Gia đình"),
    ("khoanh-khac-hau-truong", "Khoảnh khắc", "Hậu trường"),
    ("khoanh-khac-chi-tiet", "Khoảnh khắc", "Chi tiết"),
];

/// Một phần của đám cưới.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ceremony {
    /// Định danh ổn định; rỗng khi UI gửi một phần mới, app tự đặt.
    pub id: String,
    /// Nhóm, vd. "Nhà gái"; có thể rỗng.
    pub group: String,
    /// Tên phần, vd. "Vu quy".
    pub name: String,
    /// Ít hơn chừng này ảnh thì báo còn ít; 0 = không báo.
    pub min: u32,
}

/// Một phần kèm số ảnh đang có.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CeremonyCount {
    /// Phần lễ.
    #[serde(flatten)]
    pub ceremony: Ceremony,
    /// Số ảnh thuộc phần này, không kể ảnh loại.
    pub photos: usize,
    /// Số ảnh Giữ trong đó.
    pub picks: usize,
    /// Có ảnh nhưng ít hơn mức tối thiểu.
    pub low: bool,
}

/// Phần lễ của một cảnh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneCeremony {
    /// Id cảnh.
    pub scene_id: i64,
    /// Phần có nhiều ảnh nhất trong cảnh; `None` khi chưa ảnh nào được đặt.
    pub ceremony_id: Option<String>,
    /// Số ảnh của cảnh không mang nhãn `ceremony_id` (cảnh vừa gộp, hoặc có ảnh mới).
    pub others: usize,
}

/// Mọi thứ màn Cảnh cần về phần lễ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CeremonyOverview {
    /// Các phần theo thứ tự người dùng xếp.
    pub items: Vec<CeremonyCount>,
    /// Phần lễ của từng cảnh, cùng thứ tự với danh sách cảnh.
    pub scenes: Vec<SceneCeremony>,
    /// `true` khi "còn ít" tính trên ảnh Giữ; `false` khi dự án chưa giữ ảnh nào nên tính trên mọi ảnh không bị loại.
    pub by_picks: bool,
}

/// Một thư mục con sẽ có khi xuất chia theo phần lễ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CeremonyFolder {
    /// Tên thư mục, vd. "Nhà gái - Vu quy".
    pub name: String,
    /// Số ảnh sẽ vào thư mục này.
    pub photos: usize,
    /// `true` với thư mục của ảnh chưa đặt phần lễ.
    pub unassigned: bool,
}

/// Danh sách phần của dự án; bộ mặc định khi chưa sửa lần nào.
async fn list(catalog: &Catalog) -> Result<Vec<Ceremony>, String> {
    let saved = catalog.setting(SETTING).await.map_err(|e| e.to_string())?;
    Ok(saved.unwrap_or_else(|| {
        DEFAULTS
            .map(|(id, group, name)| Ceremony {
                id: id.into(),
                group: group.into(),
                name: name.into(),
                min: DEFAULT_MIN,
            })
            .into()
    }))
}

/// Tên thư mục xuất của từng phần, theo thứ tự danh sách: `<nhóm> - <tên>`, chỉ `<tên>` khi phần không có nhóm.
///
/// Hai phần khác nhau không bao giờ chung thư mục (không phân biệt hoa thường): phần sau được thêm ` (2)`, ` (3)`…
fn folder_names(items: &[Ceremony]) -> Vec<String> {
    let mut used = HashSet::from([UNASSIGNED_FOLDER.to_lowercase()]);
    let name = |c: &Ceremony| {
        let full = match c.group.is_empty() {
            true => c.name.clone(),
            false => format!("{} - {}", c.group, c.name),
        };
        let base = pa_render::folder_name(&full).unwrap_or_else(|| "Phần lễ".to_string());
        let mut folder = base.clone();
        let mut n = 2;
        while !used.insert(folder.to_lowercase()) {
            folder = format!("{base} ({n})");
            n += 1;
        }
        folder
    };
    items.iter().map(name).collect()
}

/// Thư mục con của từng ảnh khi xuất chia theo phần lễ, cùng thứ tự với `ids`. Ảnh chưa đặt, hoặc thuộc phần đã xoá
/// khỏi danh sách, vào thư mục [`UNASSIGNED_FOLDER`].
///
/// # Errors
/// Lỗi catalog.
pub async fn photo_folders(catalog: &Catalog, ids: &[PhotoId]) -> Result<Vec<String>, String> {
    let items = list(catalog).await?;
    let labels = catalog.photo_ceremonies().await.map_err(|e| e.to_string())?;
    let by_id: HashMap<&str, String> = items.iter().map(|c| c.id.as_str()).zip(folder_names(&items)).collect();
    let folder = |id: &PhotoId| {
        let assigned = labels.get(id).and_then(|label| by_id.get(label.as_str()));
        assigned.map_or(UNASSIGNED_FOLDER, String::as_str).to_string()
    };
    Ok(ids.iter().map(folder).collect())
}

/// Các thư mục sẽ có khi xuất `ids` chia theo phần lễ, theo thứ tự danh sách phần; ảnh chưa đặt ở cuối.
///
/// # Errors
/// Lỗi catalog.
pub async fn folder_preview(catalog: &Catalog, ids: &[PhotoId]) -> Result<Vec<CeremonyFolder>, String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for folder in photo_folders(catalog, ids).await? {
        *counts.entry(folder).or_default() += 1;
    }
    let mut names = folder_names(&list(catalog).await?);
    names.push(UNASSIGNED_FOLDER.to_string());
    let folder = |name: String| {
        let photos = *counts.get(&name)?;
        let unassigned = name == UNASSIGNED_FOLDER;
        Some(CeremonyFolder {
            name,
            photos,
            unassigned,
        })
    };
    Ok(names.into_iter().filter_map(folder).collect())
}

/// Phần lễ chiếm nhiều ảnh nhất của một cảnh; hoà thì lấy phần gặp trước trong cảnh.
fn scene_ceremony(scene: &Scene, labels: &HashMap<PhotoId, String>) -> SceneCeremony {
    let mut votes: Vec<(&String, usize)> = Vec::new();
    for label in scene.photos.iter().filter_map(|p| labels.get(&p.photo_id)) {
        match votes.iter_mut().find(|(l, _)| *l == label) {
            Some((_, n)) => *n += 1,
            None => votes.push((label, 1)),
        }
    }
    let best = votes.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a });
    SceneCeremony {
        scene_id: scene.id,
        ceremony_id: best.map(|(l, _)| l.clone()),
        others: scene.photos.len() - best.map_or(0, |(_, n)| n),
    }
}

/// Danh sách phần, số ảnh từng phần, và phần của từng cảnh.
///
/// # Errors
/// Lỗi catalog.
pub async fn overview(catalog: &Catalog) -> Result<CeremonyOverview, String> {
    let items = list(catalog).await?;
    let mut labels = catalog.photo_ceremonies().await.map_err(|e| e.to_string())?;
    // Nhãn của phần đã xoá khỏi danh sách coi như chưa đặt.
    let known: HashSet<&str> = items.iter().map(|c| c.id.as_str()).collect();
    labels.retain(|_, id| known.contains(id.as_str()));

    let photos = catalog.photos(&PhotoFilter::default()).await;
    let photos = photos.map_err(|e| e.to_string())?;
    let by_picks = photos.iter().any(|p| p.flag == Flag::Pick);
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for p in photos.iter().filter(|p| p.flag != Flag::Reject) {
        if let Some(id) = labels.get(&p.id) {
            let (all, picks) = counts.entry(id).or_default();
            *all += 1;
            *picks += usize::from(p.flag == Flag::Pick);
        }
    }
    let scenes = catalog.scenes().await.map_err(|e| e.to_string())?;
    Ok(CeremonyOverview {
        scenes: scenes.iter().map(|s| scene_ceremony(s, &labels)).collect(),
        items: items
            .iter()
            .map(|c| {
                let (photos, picks) = counts.get(c.id.as_str()).copied().unwrap_or_default();
                let counted = if by_picks { picks } else { photos };
                CeremonyCount {
                    ceremony: c.clone(),
                    photos,
                    picks,
                    low: photos > 0 && counted < c.min as usize,
                }
            })
            .collect(),
        by_picks,
    })
}

/// Đặt phần lễ `ceremony_id` cho mọi ảnh của cảnh `scene_id`; `None` là bỏ.
///
/// # Errors
/// Cảnh không còn (vừa cân lại), phần không có trong danh sách, hoặc lỗi catalog.
pub async fn assign(catalog: &Catalog, scene_id: i64, ceremony_id: Option<&str>) -> Result<(), String> {
    if let Some(id) = ceremony_id
        && !list(catalog).await?.iter().any(|c| c.id == id)
    {
        return Err("Phần này không còn trong danh sách".to_string());
    }
    let scenes = catalog.scenes().await.map_err(|e| e.to_string())?;
    let scene = scenes
        .iter()
        .find(|s| s.id == scene_id)
        .ok_or("Cảnh này không còn, có thể vừa được cân lại")?;
    let ids: Vec<PhotoId> = scene.photos.iter().map(|p| p.photo_id).collect();
    let saved = catalog.set_photo_ceremony(&ids, ceremony_id).await;
    saved.map_err(|e| e.to_string())
}

/// Thay danh sách phần. Phần có `id` rỗng được cấp id mới. Ảnh thuộc phần bị xoá trở thành chưa đặt.
///
/// # Errors
/// Tên trống, quá dài, trùng trong cùng nhóm, trùng id, quá nhiều phần, hoặc lỗi catalog; khi đó danh sách giữ nguyên.
pub async fn save_list(catalog: &Catalog, items: Vec<Ceremony>) -> Result<(), String> {
    if items.len() > MAX_ITEMS {
        return Err(format!("Danh sách chỉ chứa tối đa {MAX_ITEMS} phần"));
    }
    let labels = catalog.photo_ceremonies().await.map_err(|e| e.to_string())?;
    // Tránh cả id mà ảnh còn mang từ một phần đã xoá, để phần mới không tự nhận ảnh cũ.
    let mut used: HashSet<String> = labels.into_values().collect();
    used.extend(list(catalog).await?.into_iter().map(|c| c.id));
    used.extend(items.iter().map(|c| c.id.clone()));
    let mut next = 1;
    let (mut names, mut ids) = (HashSet::new(), HashSet::new());
    let mut clean = Vec::with_capacity(items.len());
    for item in items {
        let (group, name) = (item.group.trim().to_string(), item.name.trim().to_string());
        if name.is_empty() {
            return Err("Có phần chưa đặt tên".to_string());
        }
        if name.chars().count() > MAX_NAME || group.chars().count() > MAX_NAME {
            return Err(format!("Tên dài quá {MAX_NAME} ký tự: {name}"));
        }
        if !names.insert((group.to_lowercase(), name.to_lowercase())) {
            return Err(format!("Phần \"{name}\" bị trùng"));
        }
        let id = if item.id.is_empty() {
            while !used.insert(format!("rieng-{next}")) {
                next += 1;
            }
            format!("rieng-{next}")
        } else {
            item.id
        };
        if !ids.insert(id.clone()) {
            return Err(format!("Phần \"{name}\" bị trùng"));
        }
        clean.push(Ceremony {
            id,
            group,
            name,
            min: item.min,
        });
    }
    catalog.set_setting(SETTING, &clean).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalize::{self, testutil::project};
    use pa_catalog::FlagSource;

    fn count<'a>(o: &'a CeremonyOverview, id: &str) -> &'a CeremonyCount {
        o.items.iter().find(|c| c.ceremony.id == id).expect("có phần")
    }

    /// Nhãn sống qua gộp cảnh và cân lại; "còn ít" tính trên ảnh Giữ khi dự án đã có ảnh Giữ.
    #[tokio::test]
    async fn labels_survive_regrouping_and_count_photos() {
        let p = project().await;
        normalize::run(&p.cat).await.expect("cân");
        let scenes = p.cat.scenes().await.expect("cảnh");
        assert_eq!(scenes.len(), 2);
        assign(&p.cat, scenes[0].id, Some("nha-gai-vu-quy")).await.expect("đặt");
        assign(&p.cat, scenes[1].id, Some("nha-trai-ruoc-dau"))
            .await
            .expect("đặt");
        assert!(assign(&p.cat, scenes[0].id, Some("khong-co")).await.is_err());
        assert!(assign(&p.cat, 999, None).await.is_err());

        let o = overview(&p.cat).await.expect("đọc");
        assert!(!o.by_picks);
        assert_eq!(
            (count(&o, "nha-gai-vu-quy").photos, count(&o, "nha-gai-vu-quy").low),
            (5, false)
        );
        // Phần chưa có ảnh nào không bị báo: có thể đám cưới này không có phần đó.
        assert!(!count(&o, "le-duong").low);

        p.cat
            .set_flag(&p.ids[..2], Flag::Pick, FlagSource::User)
            .await
            .expect("cờ");
        p.cat
            .set_flag(&p.ids[2..3], Flag::Reject, FlagSource::User)
            .await
            .expect("cờ");
        let o = overview(&p.cat).await.expect("đọc");
        let vu_quy = count(&o, "nha-gai-vu-quy");
        assert!(o.by_picks);
        assert_eq!((vu_quy.photos, vu_quy.picks, vu_quy.low), (4, 2, true));

        // Gộp: 5 ảnh Vu quy + 2 ảnh Rước dâu.
        normalize::regroup(&p.cat, &p.ids[..7]).await.expect("gộp");
        let o = overview(&p.cat).await.expect("đọc");
        let merged = &o.scenes[0];
        assert_eq!(merged.ceremony_id.as_deref(), Some("nha-gai-vu-quy"));
        assert_eq!(merged.others, 2);

        normalize::clear(&p.cat).await.expect("bỏ cân");
        normalize::run(&p.cat).await.expect("cân lại");
        let o = overview(&p.cat).await.expect("đọc");
        let labels: Vec<_> = o.scenes.iter().map(|s| s.ceremony_id.as_deref()).collect();
        assert_eq!(labels, [Some("nha-gai-vu-quy"), Some("nha-trai-ruoc-dau")]);
    }

    /// Mỗi phần một thư mục, không phần nào trùng thư mục với phần khác hay với ảnh chưa đặt.
    #[test]
    fn every_part_gets_its_own_folder() {
        let part = |group: &str, name: &str| Ceremony {
            id: String::new(),
            group: group.into(),
            name: name.into(),
            min: 0,
        };
        let items = [
            part("Nhà gái", "Vu quy"),
            part("Lễ đường", "Nhà thờ / Chùa"),
            part("Lễ đường", "nhà thờ - chùa"),
            part("", "Chưa đặt phần lễ"),
            part("", "..."),
        ];
        assert_eq!(
            folder_names(&items),
            [
                "Nhà gái - Vu quy",
                "Lễ đường - Nhà thờ - Chùa",
                "Lễ đường - nhà thờ - chùa (2)",
                "Chưa đặt phần lễ (2)",
                "Phần lễ",
            ]
        );
    }

    /// Xem trước đếm đúng ảnh được xuất, và ảnh của phần đã xoá coi như chưa đặt.
    #[tokio::test]
    async fn folder_preview_counts_the_exported_photos() {
        let p = project().await;
        let set = |ids, label| p.cat.set_photo_ceremony(ids, Some(label));
        set(&p.ids[..3], "nha-trai-ruoc-dau").await.expect("đặt");
        set(&p.ids[3..5], "nha-gai-vu-quy").await.expect("đặt");
        set(&p.ids[5..6], "da-xoa").await.expect("đặt");
        let preview = folder_preview(&p.cat, &p.ids[1..8]).await.expect("xem trước");
        let rows: Vec<_> = preview
            .iter()
            .map(|f| (f.name.as_str(), f.photos, f.unassigned))
            .collect();
        assert_eq!(
            rows,
            [
                ("Nhà gái - Vu quy", 2, false),
                ("Nhà trai - Rước dâu", 2, false),
                ("Chưa đặt phần lễ", 3, true),
            ]
        );
    }

    /// Phần mới có id riêng, phần bị xoá trả ảnh về chưa đặt và id của nó không được dùng lại.
    #[tokio::test]
    async fn the_list_can_be_edited() {
        let p = project().await;
        normalize::run(&p.cat).await.expect("cân");
        let scene = p.cat.scenes().await.expect("cảnh")[0].id;
        let new = |name: &str| Ceremony {
            id: String::new(),
            group: "Miền Tây".into(),
            name: name.into(),
            min: 3,
        };
        save_list(&p.cat, vec![new(" Nhóm họ "), new("Lên đèn")])
            .await
            .expect("lưu");
        let saved = list(&p.cat).await.expect("đọc");
        assert_eq!(saved[0].name, "Nhóm họ");
        assert_eq!((saved[0].id.as_str(), saved[1].id.as_str()), ("rieng-1", "rieng-2"));

        assign(&p.cat, scene, Some("rieng-1")).await.expect("đặt");
        save_list(&p.cat, vec![saved[1].clone()]).await.expect("lưu");
        assert_eq!(overview(&p.cat).await.expect("đọc").scenes[0].ceremony_id, None);
        save_list(&p.cat, vec![saved[1].clone(), new("Nhóm họ")])
            .await
            .expect("lưu");
        assert_eq!(list(&p.cat).await.expect("đọc")[1].id, "rieng-3");

        assert!(save_list(&p.cat, vec![new("  ")]).await.is_err());
        assert!(save_list(&p.cat, vec![new("Tiệc"), new("tiệc")]).await.is_err());
        assert_eq!(list(&p.cat).await.expect("đọc").len(), 2);
    }
}
