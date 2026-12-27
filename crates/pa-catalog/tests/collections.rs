//! Test bộ sưu tập trên SQLite thật: tạo, thêm, bỏ, xoá, lọc lưới.

use pa_catalog::{Catalog, CatalogError, NewPhoto, PhotoFilter, PhotoId};
use std::path::Path;

/// Vòng đời một bộ sưu tập: ảnh không bị nhân đôi, xoá bộ sưu tập không xoá ảnh, lọc lưới đúng ảnh kể cả khi
/// đang thu gọn nhóm.
#[tokio::test]
async fn collection_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án"), "p").await.unwrap();
    let source = cat.add_source(Path::new("E:/Ảnh")).await.unwrap();
    let photos: Vec<NewPhoto> = (0..4)
        .map(|i| NewPhoto {
            source_path: format!("E:/Ảnh/{i}.ARW"),
            orientation: 1,
            ..Default::default()
        })
        .collect();
    let ids = cat.upsert_photos(source, &photos).await.unwrap();

    let id = cat
        .create_collection("Khách chọn", &[ids[2], ids[0], ids[0], PhotoId(999)])
        .await
        .unwrap();
    assert!(matches!(
        cat.create_collection("Khách chọn", &[]).await,
        Err(CatalogError::DuplicateName(_))
    ));
    assert_eq!(cat.add_to_collection(id, &[ids[0], ids[3]]).await.unwrap(), 1);
    assert_eq!(cat.remove_from_collection(id, &[ids[2], ids[1]]).await.unwrap(), 1);

    let all = cat.collections().await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].name.as_str(), all[0].photo_count), ("Khách chọn", 2));
    let filter = PhotoFilter {
        collection_id: Some(id),
        collapse_bursts: true,
        ..Default::default()
    };
    let listed: Vec<PhotoId> = cat.photos(&filter).await.unwrap().iter().map(|p| p.id).collect();
    assert_eq!(listed, [ids[0], ids[3]]);

    assert!(cat.delete_collection(id).await.unwrap());
    assert!(!cat.delete_collection(id).await.unwrap());
    assert_eq!(cat.count_photos(&PhotoFilter::default()).await.unwrap(), 4);
    assert!(cat.add_to_collection(id, &ids).await.is_err());
}
