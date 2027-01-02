//! Test tích hợp của `pa-catalog` trên file SQLite thật trong thư mục tạm (tên có dấu tiếng
//! Việt để kiểm tra đường dẫn Unicode).

use pa_catalog::{
    Catalog, CatalogError, ColorLabel, Flag, FlagSource, HistoryChange, NewAnalysis, NewPhoto, NewRecipe, Page,
    PhotoFilter, PhotoId,
};
use serde_json::json;
use std::path::PathBuf;

/// Thư mục dự án tạm (bị xoá khi `TempDir` bị drop).
fn project_dir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Dự án cưới Hà Nội");
    (tmp, dir)
}

/// Ảnh giả lập với thời điểm chụp `t` (Unix giây).
fn photo(name: &str, t: Option<i64>) -> NewPhoto {
    NewPhoto {
        source_path: format!("E:/Ảnh/{name}.ARW"),
        file_hash: format!("hash-{name}"),
        file_size: 25_000_000,
        camera_make: "Sony".into(),
        camera_model: "ILCE-7M3".into(),
        capture_time: t,
        width: 6024,
        height: 4024,
        orientation: 1,
        ..Default::default()
    }
}

const ALL: Page = Page { offset: 0, limit: 100 };

/// Recipe chỉnh tay cho một ảnh, với engine màu `engine`.
fn recipe(photo_id: PhotoId, engine: &str, recipe: serde_json::Value) -> NewRecipe {
    NewRecipe {
        photo_id,
        schema_version: 1,
        engine_version: engine.into(),
        recipe,
        edited: true,
    }
}

#[tokio::test]
async fn create_open_and_project() {
    let (_tmp, dir) = project_dir();
    assert!(matches!(Catalog::open(&dir).await, Err(CatalogError::NotFound(_))));

    let cat = Catalog::create(&dir, "Cưới A&B").await.unwrap();
    assert!(cat.paths().thumbs.is_dir() && cat.paths().masks.is_dir());
    assert_eq!(cat.project().await.unwrap().name, "Cưới A&B");
    cat.rename_project("Cưới C&D").await.unwrap();
    cat.close().await;

    assert!(matches!(
        Catalog::create(&dir, "x").await,
        Err(CatalogError::AlreadyExists(_))
    ));
    let cat = Catalog::open(&dir).await.unwrap();
    assert_eq!(cat.project().await.unwrap().name, "Cưới C&D");
}

#[tokio::test]
async fn import_is_idempotent_and_keeps_user_state() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    assert_eq!(cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap(), src);
    assert_eq!(cat.sources().await.unwrap().len(), 1);

    let ids = cat
        .upsert_photos(src, &[photo("b", Some(200)), photo("a", Some(100)), photo("c", None)])
        .await
        .unwrap();
    cat.set_flag(&ids[..1], Flag::Pick, FlagSource::User).await.unwrap();
    cat.set_rating(&ids[..1], 9).await.unwrap();

    // Nhập lại cùng file (vd. quét lại thư mục): id giữ nguyên, cờ/sao không mất.
    let mut again = photo("b", Some(200));
    again.file_hash = "hash-b-v2".into();
    let ids2 = cat.upsert_photos(src, &[again]).await.unwrap();
    assert_eq!(ids2[0], ids[0]);
    let p = cat.photo(ids[0]).await.unwrap();
    assert_eq!((p.flag, p.rating, p.file_hash.as_str()), (Flag::Pick, 5, "hash-b-v2"));

    // Thứ tự lưới: theo thời điểm chụp, ảnh thiếu thời điểm ở cuối.
    let names: Vec<_> = cat
        .list_photos(&PhotoFilter::default(), ALL)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.source_path)
        .collect();
    assert_eq!(names, ["E:/Ảnh/a.ARW", "E:/Ảnh/b.ARW", "E:/Ảnh/c.ARW"]);
    assert_eq!(cat.count_photos(&PhotoFilter::default()).await.unwrap(), 3);
}

#[tokio::test]
async fn filters_and_ai_does_not_override_user() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let ids = cat
        .upsert_photos(src, &(0..6).map(|i| photo(&i.to_string(), Some(i))).collect::<Vec<_>>())
        .await
        .unwrap();

    cat.set_flag(&ids[0..2], Flag::Reject, FlagSource::User).await.unwrap();
    // AI muốn Pick ảnh 0..4: chỉ đổi được ảnh 2, 3 (0, 1 do người dùng đã đặt).
    assert_eq!(cat.set_flag(&ids[0..4], Flag::Pick, FlagSource::Ai).await.unwrap(), 2);
    // AI đổi lại ý kiến của chính nó thì được.
    assert_eq!(cat.set_flag(&ids[2..3], Flag::None, FlagSource::Ai).await.unwrap(), 1);

    cat.set_rating(&ids[3..6], 4).await.unwrap();
    cat.set_color_label(&ids[5..6], ColorLabel::Green).await.unwrap();

    let count = |f: PhotoFilter| {
        let cat = cat.clone();
        async move { cat.count_photos(&f).await.unwrap() }
    };
    assert_eq!(
        count(PhotoFilter {
            flag: Some(Flag::Reject),
            ..Default::default()
        })
        .await,
        2
    );
    assert_eq!(
        count(PhotoFilter {
            flag: Some(Flag::Pick),
            ..Default::default()
        })
        .await,
        1
    );
    assert_eq!(
        count(PhotoFilter {
            min_rating: Some(4),
            ..Default::default()
        })
        .await,
        3
    );
    assert_eq!(
        count(PhotoFilter {
            min_rating: Some(4),
            color_label: Some(ColorLabel::Green),
            ..Default::default()
        })
        .await,
        1
    );

    let page = cat
        .list_photos(&PhotoFilter::default(), Page { offset: 2, limit: 2 })
        .await
        .unwrap();
    assert_eq!(page.iter().map(|p| p.id).collect::<Vec<_>>(), ids[2..4]);
}

#[tokio::test]
async fn recipes_and_history() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let id = cat.upsert_photos(src, &[photo("a", Some(1))]).await.unwrap()[0];

    assert!(cat.recipe(id).await.unwrap().is_none());
    let r1 = json!({ "basic": { "exposure": 0.3 } });
    let r2 = json!({ "basic": { "exposure": 0.3, "contrast": 20 } });
    let (first, second) = (recipe(id, "0.1.0", r1.clone()), recipe(id, "0.1.0", r2.clone()));
    assert_eq!(cat.save_recipe(&first, "Phơi sáng +0,3").await.unwrap(), 1);
    assert_eq!(cat.save_recipe(&second, "Tương phản +20").await.unwrap(), 2);

    let cur = cat.recipe(id).await.unwrap().unwrap();
    assert_eq!((cur.recipe, cur.schema_version), (r2, 1));
    let labels: Vec<_> = cat.history(id).await.unwrap().into_iter().map(|h| h.label).collect();
    assert_eq!(labels, ["Phơi sáng +0,3", "Tương phản +20"]);
    assert_eq!(cat.history_recipe(id, 1).await.unwrap(), r1);

    assert!(matches!(
        cat.save_recipe(&recipe(PhotoId(999), "0.1.0", r1), "x").await,
        Err(CatalogError::Missing("photo"))
    ));
    assert!(matches!(
        cat.photo(PhotoId(999)).await,
        Err(CatalogError::Missing("photo"))
    ));
}

/// Đọc nhiều ảnh một lần, và so mỗi mục lịch sử của một lượt ghi với mục ngay trước nó.
#[tokio::test]
async fn many_recipes_and_their_changes_are_read_at_once() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos = ["a", "b", "c"].map(|name| photo(name, Some(1)));
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    let row = |photo_id, v: i32| recipe(photo_id, "2.0.0", json!({ "v": v }));
    cat.save_recipe(&row(ids[0], 1), "Tay").await.unwrap();

    let rows = [row(ids[1], 20), row(ids[0], 10)];
    let entries = cat.save_recipes(&rows, "Hàng loạt", None).await.unwrap();
    assert_eq!(entries, [1, 2]);
    cat.save_recipe(&row(ids[0], 99), "Tay").await.unwrap();

    let found = cat.recipes_of(&[ids[2], ids[1], ids[0], PhotoId(999)]).await.unwrap();
    assert_eq!(found.len(), 2, "ảnh chưa có recipe không có trong kết quả");
    assert_eq!(found[&ids[0]].recipe, json!({ "v": 99 }));
    assert_eq!(found[&ids[1]].recipe, json!({ "v": 20 }));

    let changes = cat
        .history_changes(&[(ids[1], 1), (ids[0], 2), (ids[2], 1)])
        .await
        .unwrap();
    let change = |photo_id, before: Option<i32>, after: i32| HistoryChange {
        photo_id,
        after: json!({ "v": after }),
        before: before.map(|v| json!({ "v": v })),
    };
    assert_eq!(changes, [change(ids[0], Some(1), 10), change(ids[1], None, 20)]);
}

/// Đếm theo recipe hiện tại của từng ảnh, không tính các mốc lịch sử.
#[tokio::test]
async fn recipes_are_counted_by_engine() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    assert!(cat.recipe_engines().await.unwrap().is_empty());

    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos = ["a", "b", "c"].map(|name| photo(name, Some(1)));
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    for &id in &ids {
        cat.save_recipe(&recipe(id, "1.0.0", json!({})), "Cân").await.unwrap();
    }
    let moved = recipe(ids[1], "2.0.0", json!({}));
    cat.save_recipe(&moved, "Chuyển").await.unwrap();
    assert_eq!(
        cat.recipe_engines().await.unwrap(),
        [("1.0.0".to_string(), 2), ("2.0.0".to_string(), 1)]
    );
}

/// Dấu "đã chỉnh" theo recipe mới nhất của ảnh, lọc và đếm được cả hai phía; ảnh chưa có recipe là chưa chỉnh.
#[tokio::test]
async fn edited_photos_are_marked_and_filtered() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos = ["a", "b", "c"].map(|name| photo(name, Some(1)));
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    let by_hand = |id| recipe(id, "2.0.0", json!({ "basic": { "exposure": 1 } }));
    let balanced = |id| NewRecipe {
        edited: false,
        ..by_hand(id)
    };
    let of = async |edited: Option<bool>| {
        let filter = PhotoFilter {
            edited,
            ..PhotoFilter::default()
        };
        let found = cat.list_photos(&filter, ALL).await.unwrap();
        assert_eq!(cat.count_photos(&filter).await.unwrap(), found.len() as i64);
        found.into_iter().map(|p| (p.id, p.edited)).collect::<Vec<_>>()
    };

    cat.save_recipes(&[by_hand(ids[0]), balanced(ids[1])], "Lô", None)
        .await
        .unwrap();
    assert_eq!(of(None).await, [(ids[0], true), (ids[1], false), (ids[2], false)]);
    assert_eq!(of(Some(true)).await, [(ids[0], true)]);
    assert_eq!(of(Some(false)).await, [(ids[1], false), (ids[2], false)]);

    // Dán chỉnh sửa vào ảnh này, đưa ảnh kia về chưa chỉnh.
    cat.save_recipes(&[balanced(ids[0]), by_hand(ids[1])], "Lô", None)
        .await
        .unwrap();
    assert_eq!(of(Some(true)).await, [(ids[1], true)]);
    assert!(cat.photo(ids[1]).await.unwrap().edited);
}

/// Dự án có recipe lưu trước khi có dấu "đã chỉnh": liệt kê được để tính bổ sung, và không đè dấu của lần lưu mới hơn.
#[tokio::test]
async fn old_recipes_are_marked_once() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos = ["a", "b"].map(|name| photo(name, Some(1)));
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    let new = |id| recipe(id, "2.0.0", json!({ "v": 1 }));
    cat.save_recipes(&[new(ids[0]), new(ids[1])], "Lô", None).await.unwrap();
    assert!(cat.unmarked_recipes().await.unwrap().is_empty());

    let db = sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&cat.paths().db))
        .await
        .unwrap();
    sqlx::query("UPDATE edit_recipe SET edited = NULL")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    let old = cat.unmarked_recipes().await.unwrap();
    assert_eq!(old, [(ids[0], json!({ "v": 1 })), (ids[1], json!({ "v": 1 }))]);
    assert!(
        !cat.photo(ids[0]).await.unwrap().edited,
        "chưa tính thì coi như chưa chỉnh"
    );

    let reset = NewRecipe {
        edited: false,
        ..new(ids[1])
    };
    cat.save_recipe(&reset, "Đặt lại").await.unwrap();
    cat.mark_recipes(&[(ids[0], true), (ids[1], true)]).await.unwrap();
    assert!(cat.photo(ids[0]).await.unwrap().edited);
    assert!(!cat.photo(ids[1]).await.unwrap().edited, "lần lưu sau đã có dấu riêng");
    assert!(cat.unmarked_recipes().await.unwrap().is_empty());
}

#[tokio::test]
async fn photos_without_recipe_and_settings() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let ids = cat
        .upsert_photos(src, &[photo("a", Some(1)), photo("b", Some(2))])
        .await
        .unwrap();
    let new = recipe(ids[0], "0.1.0", json!({}));
    cat.save_recipe(&new, "x").await.unwrap();
    assert_eq!(
        cat.photos_without_recipe().await.unwrap(),
        [(ids[1], "E:/Ảnh/b.ARW".to_string())]
    );

    assert_eq!(cat.setting::<bool>("sidecar.autoWrite").await.unwrap(), None);
    cat.set_setting("sidecar.autoWrite", &true).await.unwrap();
    cat.set_setting("ghi chú", "Cưới A&B").await.unwrap();
    cat.close().await;
    // Thiết lập bền qua lần mở lại; đọc sai kiểu báo lỗi JSON thay vì trả giá trị rác.
    let cat = Catalog::open(&dir).await.unwrap();
    assert_eq!(cat.setting::<bool>("sidecar.autoWrite").await.unwrap(), Some(true));
    assert_eq!(
        cat.setting::<String>("ghi chú").await.unwrap().as_deref(),
        Some("Cưới A&B")
    );
    assert!(matches!(
        cat.setting::<bool>("ghi chú").await,
        Err(CatalogError::Json(_))
    ));
}

#[tokio::test]
async fn analyses_upsert_missing_and_progress() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let ids = cat
        .upsert_photos(src, &[photo("a", Some(1)), photo("b", Some(2))])
        .await
        .unwrap();
    let keys = [("faces", "yunet@1"), ("embedding", "clip@1")];
    let all = PhotoFilter::default();
    assert_eq!(cat.analysis_progress(&keys, &all).await.unwrap(), (0, 2));
    assert_eq!(cat.photos_missing_analysis(&keys, &all).await.unwrap().len(), 2);

    let item = |photo: PhotoId, kind: &str, model: &str, hash: &str| NewAnalysis {
        photo_id: photo,
        kind: kind.into(),
        model_ref: model.into(),
        input_hash: hash.into(),
        payload: json!({ "n": 1 }),
        data: Some(vec![1, 2, 3]),
    };
    cat.save_analyses(&[
        item(ids[0], "faces", "yunet@1", "hash-a"),
        item(ids[0], "embedding", "clip@1", "hash-a"),
        // Ảnh b: embedding có nhưng băm đầu vào cũ, nên vẫn thiếu.
        item(ids[1], "faces", "yunet@1", "hash-b"),
        item(ids[1], "embedding", "clip@1", "hash-cũ"),
    ])
    .await
    .unwrap();
    assert_eq!(cat.analysis_progress(&keys, &all).await.unwrap(), (1, 2));
    assert_eq!(
        cat.photos_missing_analysis(&keys, &all).await.unwrap(),
        [(ids[1], "hash-b".to_string())]
    );
    assert_eq!(cat.analyses_of_kind("embedding", "clip@1").await.unwrap().len(), 1);

    // Ảnh bị loại không tính là còn thiếu khi bộ lọc bỏ nó.
    cat.set_flag(&ids[1..], Flag::Reject, FlagSource::User).await.unwrap();
    let kept = PhotoFilter {
        exclude_flag: Some(Flag::Reject),
        ..Default::default()
    };
    assert_eq!(cat.analysis_progress(&keys, &kept).await.unwrap(), (1, 1));
    assert_eq!(cat.photos_missing_analysis(&keys, &kept).await.unwrap(), []);

    // Ghi lại thay hàng cũ (không thêm hàng); model khác là hàng riêng.
    let mut fixed = item(ids[1], "embedding", "clip@1", "hash-b");
    fixed.payload = json!({ "n": 2 });
    cat.save_analyses(&[fixed, item(ids[1], "embedding", "clip@2", "hash-b")])
        .await
        .unwrap();
    assert_eq!(cat.analysis_progress(&keys, &all).await.unwrap(), (2, 2));

    // Xoá hẳn một loại: loại khác còn nguyên, và nội dung cũ không còn nằm trong file.
    let secret = NewAnalysis {
        data: Some(b"vector-khuon-mat".to_vec()),
        ..item(ids[0], "identity", "face@1", "hash-a")
    };
    cat.save_analyses(&[secret]).await.unwrap();
    assert_eq!(cat.erase_analyses("identity").await.unwrap(), 1);
    assert_eq!(cat.erase_analyses("identity").await.unwrap(), 0);
    assert_eq!(cat.analysis_progress(&keys, &all).await.unwrap(), (2, 2));
    for file in ["catalog.db", "catalog.db-wal"] {
        let bytes = std::fs::read(dir.join(file)).unwrap_or_default();
        assert!(!bytes.windows(16).any(|w| w == b"vector-khuon-mat"), "{file}");
    }
    let b = cat.analyses(ids[1]).await.unwrap();
    assert_eq!(b.len(), 3);
    assert_eq!(b[0].payload, json!({ "n": 2 }));
    assert_eq!(b[0].data.as_deref(), Some(&[1u8, 2, 3][..]));

    assert!(matches!(
        cat.save_analyses(&[item(PhotoId(999), "faces", "yunet@1", "x")]).await,
        Err(CatalogError::Missing("photo"))
    ));
}

/// Nhập trước khi có cột serial: đọc bổ sung chỉ ghi vào ảnh còn thiếu; hai máy cùng dòng tách được nhau.
#[tokio::test]
async fn body_serial_is_filled_once_and_separates_bodies() {
    let (_tmp, dir) = project_dir();
    let cat = Catalog::create(&dir, "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let mut known = photo("b", Some(2));
    known.body_serial = Some("222".into());
    let ids = cat.upsert_photos(src, &[photo("a", Some(1)), known]).await.unwrap();
    assert_eq!(
        cat.photos_without_serial().await.unwrap(),
        [(ids[0], "E:/Ảnh/a.ARW".to_string())]
    );

    cat.set_body_serials(&[(ids[0], "111".into()), (ids[1], "sai".into())])
        .await
        .unwrap();
    assert!(cat.photos_without_serial().await.unwrap().is_empty());
    let (a, b) = (cat.photo(ids[0]).await.unwrap(), cat.photo(ids[1]).await.unwrap());
    assert_eq!(
        (a.body_serial.as_deref(), b.body_serial.as_deref()),
        (Some("111"), Some("222"))
    );
    assert_ne!(a.camera_key(), b.camera_key());
}
