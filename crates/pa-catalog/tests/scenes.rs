//! Test cảnh của Smart Normalize trên SQLite thật: đọc lại theo thứ tự chụp, thay thế nguyên tử cùng
//! recipe, một ảnh thuộc tối đa một cảnh, và gộp mục lịch sử khi kéo thanh trượt.

use pa_catalog::{Catalog, CatalogError, Flag, FlagSource, NewPhoto, NewRecipe, PhotoId, Scene, ScenePhoto};
use serde_json::json;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

/// Catalog tạm có `n` ảnh, ảnh sau chụp **trước** ảnh trước để thứ tự id ngược thứ tự chụp.
async fn setup(n: i64) -> (tempfile::TempDir, Catalog, Vec<PhotoId>) {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án cưới"), "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos: Vec<NewPhoto> = (0..n)
        .map(|i| NewPhoto {
            source_path: format!("E:/Ảnh/{i}.ARW"),
            file_hash: format!("h{i}"),
            capture_time: Some(1000 - i),
            orientation: 1,
            ..Default::default()
        })
        .collect();
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    (tmp, cat, ids)
}

fn scene(ids: &[PhotoId]) -> Scene {
    Scene {
        id: ids[0].0,
        mired: 182.0,
        tint: 3.0,
        ev: 1.2,
        confidence: 0.8,
        detail: json!({ "issues": ["no_faces"] }),
        locked: false,
        user_ev: 0.0,
        user_warmth: 0.0,
        user_tint: 0.0,
        solver_ref: "normalize-stat@1".into(),
        photos: ids
            .iter()
            .map(|&photo_id| ScenePhoto {
                photo_id,
                ev: photo_id.0 as f64 * 0.1,
                temp: 6200.0,
                tint: -2.0,
            })
            .collect(),
    }
}

fn recipe(photo_id: PhotoId, ev: f64) -> NewRecipe {
    NewRecipe {
        photo_id,
        schema_version: 1,
        engine_version: "1.0.0".into(),
        recipe: json!({ "normalize": { "ev": ev } }),
        edited: false,
    }
}

/// Recipe chỉnh tay, phân biệt với nhau bằng `a`.
fn by_hand(photo_id: PhotoId, a: i32) -> NewRecipe {
    NewRecipe {
        recipe: json!({ "a": a }),
        edited: true,
        ..recipe(photo_id, 0.0)
    }
}

/// Id ảnh của từng cảnh, theo thứ tự đọc ra.
fn members(scenes: &[Scene]) -> Vec<Vec<i64>> {
    scenes
        .iter()
        .map(|s| s.photos.iter().map(|p| p.photo_id.0).collect())
        .collect()
}

#[tokio::test]
async fn scenes_come_back_in_capture_order() {
    let (_t, cat, ids) = setup(5).await;
    let mut locked = scene(&ids[3..]);
    locked.locked = true;
    locked.user_ev = 0.3;
    cat.replace_scenes(&[], &[scene(&ids[..3]), locked.clone()], &[], "Cân", MINUTE)
        .await
        .unwrap();
    let got = cat.scenes().await.unwrap();
    // Ảnh cuối danh sách chụp sớm nhất.
    assert_eq!(members(&got), [[5, 4].to_vec(), [3, 2, 1].to_vec()]);
    let mut expected = locked;
    expected.photos.reverse();
    assert_eq!(got[0], expected);
}

/// Cảnh và recipe đi cùng nhau: ảnh lạ làm hỏng cả giao dịch, không để lại nửa thay đổi.
#[tokio::test]
async fn a_failed_change_leaves_everything_as_before() {
    let (_t, cat, ids) = setup(4).await;
    cat.replace_scenes(&[], &[scene(&ids)], &[recipe(ids[0], 1.0)], "Cân", MINUTE)
        .await
        .unwrap();
    let before = cat.scenes().await.unwrap();

    let ghost = [ids[1], PhotoId(999)];
    let err = cat
        .replace_scenes(&[ids[0].0], &[scene(&ghost)], &[recipe(ids[0], 2.0)], "Cân", MINUTE)
        .await;
    assert!(matches!(err, Err(CatalogError::Missing("photo"))), "{err:?}");
    let err = cat
        .replace_scenes(&[ids[0].0], &[], &[recipe(PhotoId(999), 2.0)], "Cân", MINUTE)
        .await;
    assert!(matches!(err, Err(CatalogError::Missing("photo"))), "{err:?}");

    assert_eq!(cat.scenes().await.unwrap(), before);
    let stored = cat.recipe(ids[0]).await.unwrap().expect("có recipe").recipe;
    assert_eq!(stored, json!({ "normalize": { "ev": 1.0 } }));
}

/// Chuyển ảnh sang cảnh khác không để ảnh nằm ở hai nơi, và cảnh bị lấy hết ảnh thì biến mất.
#[tokio::test]
async fn a_photo_belongs_to_one_scene() {
    let (_t, cat, ids) = setup(4).await;
    cat.replace_scenes(&[], &[scene(&ids[..2]), scene(&ids[2..])], &[], "Cân", MINUTE)
        .await
        .unwrap();
    // Gộp mà chỉ khai báo xoá cảnh thứ nhất.
    cat.replace_scenes(&[ids[0].0], &[scene(&ids)], &[], "Gộp", MINUTE)
        .await
        .unwrap();
    assert_eq!(members(&cat.scenes().await.unwrap()), [[4, 3, 2, 1]]);
    // Hàng của cảnh thứ hai đã được dọn, nên id của nó dùng lại được.
    cat.replace_scenes(&[ids[0].0], &[scene(&ids[..2]), scene(&ids[2..])], &[], "Tách", MINUTE)
        .await
        .unwrap();
    assert_eq!(members(&cat.scenes().await.unwrap()), [[4, 3], [2, 1]]);
}

/// Ảnh cùng cảnh, trừ ảnh đã loại; ảnh không thuộc cảnh nào thì không có ai cùng cảnh.
#[tokio::test]
async fn scene_members_leave_rejected_photos_out() {
    let (_t, cat, ids) = setup(5).await;
    let scenes = [scene(&ids[..3]), scene(&ids[3..4])];
    cat.replace_scenes(&[], &scenes, &[], "Cân", MINUTE).await.unwrap();
    cat.set_flag(&ids[1..2], Flag::Reject, FlagSource::User).await.unwrap();
    let mut members = cat.scene_members(ids[0]).await.unwrap();
    members.sort();
    assert_eq!(members, [ids[0], ids[2]]);
    assert_eq!(cat.scene_members(ids[3]).await.unwrap(), ids[3..4]);
    assert!(cat.scene_members(ids[4]).await.unwrap().is_empty());
}

/// Kéo thanh trượt lưu nhiều lần liền nhau chỉ để lại một mục lịch sử; nhãn khác thì thêm mục mới.
#[tokio::test]
async fn repeated_saves_share_one_history_entry() {
    let (_t, cat, ids) = setup(2).await;
    cat.save_recipe(&by_hand(ids[0], 0), "Chỉnh tay").await.unwrap();
    for ev in [0.1, 0.2, 0.3] {
        cat.replace_scenes(&[], &[], &[recipe(ids[0], ev), recipe(ids[1], ev)], "Cân", MINUTE)
            .await
            .unwrap();
    }
    let labels = |h: Vec<pa_catalog::HistoryEntry>| h.into_iter().map(|e| e.label).collect::<Vec<_>>();
    assert_eq!(labels(cat.history(ids[0]).await.unwrap()), ["Chỉnh tay", "Cân"]);
    assert_eq!(labels(cat.history(ids[1]).await.unwrap()), ["Cân"]);
    assert_eq!(
        cat.history_recipe(ids[0], 2).await.unwrap(),
        json!({ "normalize": { "ev": 0.3 } })
    );

    // Chỉnh tay xen giữa: lần cân sau là một mục riêng.
    cat.save_recipe(&by_hand(ids[0], 1), "Chỉnh tay").await.unwrap();
    cat.save_recipes(&[recipe(ids[0], 0.4)], "Cân", Some(MINUTE))
        .await
        .unwrap();
    cat.save_recipes(&[recipe(ids[0], 0.5)], "Cân", None).await.unwrap();
    assert_eq!(
        labels(cat.history(ids[0]).await.unwrap()),
        ["Chỉnh tay", "Cân", "Chỉnh tay", "Cân", "Cân"]
    );
    let all = cat.recipes().await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], (ids[0], json!({ "normalize": { "ev": 0.5 } })));
}
