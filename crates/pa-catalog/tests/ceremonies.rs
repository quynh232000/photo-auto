//! Test nhãn phần lễ của ảnh trên SQLite thật.

use pa_catalog::{Catalog, NewPhoto, PhotoId};
use std::path::Path;

/// Đặt, đổi, bỏ nhãn; có một ảnh sai thì không ảnh nào đổi.
#[tokio::test]
async fn labels_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án"), "p").await.unwrap();
    let source = cat.add_source(Path::new("E:/Ảnh")).await.unwrap();
    let photos: Vec<NewPhoto> = (0..3)
        .map(|i| NewPhoto {
            source_path: format!("E:/Ảnh/{i}.ARW"),
            orientation: 1,
            ..Default::default()
        })
        .collect();
    let ids = cat.upsert_photos(source, &photos).await.unwrap();

    cat.set_photo_ceremony(&ids, Some("vu-quy")).await.unwrap();
    cat.set_photo_ceremony(&ids[1..2], Some("ruoc-dau")).await.unwrap();
    cat.set_photo_ceremony(&ids[2..], None).await.unwrap();
    let expected = [(ids[0], "vu-quy".to_string()), (ids[1], "ruoc-dau".to_string())];
    assert_eq!(cat.photo_ceremonies().await.unwrap(), expected.clone().into());

    let broken = cat.set_photo_ceremony(&[ids[0], PhotoId(999)], Some("khac")).await;
    assert!(broken.is_err());
    assert_eq!(cat.photo_ceremonies().await.unwrap(), expected.into());
}
