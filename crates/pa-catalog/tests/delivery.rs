//! Test ngoại lệ của bước soát lỗi trước khi giao trên SQLite thật.

use pa_catalog::{Catalog, DeliveryException, NewPhoto, PhotoId};
use std::path::Path;

/// Cặp ảnh không phụ thuộc thứ tự, ghi lại không nhân đôi, ghi lỗi thì không ghi mục nào.
#[tokio::test]
async fn exceptions_round_trip() {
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

    let pair = DeliveryException::pair("duplicate", ids[2], ids[0]);
    let single = DeliveryException::single("tone", ids[1]);
    cat.add_delivery_exceptions(&[pair.clone(), single.clone()])
        .await
        .unwrap();
    let again = DeliveryException::pair("duplicate", ids[0], ids[2]);
    cat.add_delivery_exceptions(&[again]).await.unwrap();
    assert_eq!(cat.delivery_exceptions().await.unwrap(), [pair, single].into());

    let good = DeliveryException::single("tone", ids[0]);
    let missing = DeliveryException::single("tone", PhotoId(999));
    assert!(cat.add_delivery_exceptions(&[good, missing]).await.is_err());
    assert_eq!(cat.clear_delivery_exceptions().await.unwrap(), 2);
    assert!(cat.delivery_exceptions().await.unwrap().is_empty());
}
