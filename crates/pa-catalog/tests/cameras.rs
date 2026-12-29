//! Test thân máy và chỉnh lệch giờ: cả máy luôn mang một độ lệch, kể cả ảnh nhập thêm hoặc đọc serial sau.

use pa_catalog::{CameraId, Catalog, NewPhoto, PhotoFilter, PhotoId, SourceId};

fn photo(name: &str, serial: Option<&str>, t: i64) -> NewPhoto {
    NewPhoto {
        source_path: format!("E:/Ảnh/{name}.ARW"),
        camera_make: "Sony".into(),
        camera_model: "ILCE-7M3".into(),
        body_serial: serial.map(Into::into),
        capture_time: Some(t),
        orientation: 1,
        ..Default::default()
    }
}

fn body(serial: &str) -> CameraId {
    CameraId {
        make: "Sony".into(),
        model: "ILCE-7M3".into(),
        serial: serial.into(),
    }
}

async fn catalog() -> (tempfile::TempDir, Catalog, SourceId) {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án"), "p").await.unwrap();
    let src = cat.add_source(tmp.path()).await.unwrap();
    (tmp, cat, src)
}

async fn time(cat: &Catalog, id: PhotoId) -> Option<i64> {
    cat.photo(id).await.unwrap().capture_time
}

#[tokio::test]
async fn offset_reorders_and_never_accumulates() {
    let (_tmp, cat, src) = catalog().await;
    let ids = cat
        .upsert_photos(src, &[photo("a", Some("1"), 100), photo("b", Some("2"), 50)])
        .await
        .unwrap();
    for _ in 0..2 {
        cat.set_camera_clocks(&[(body("2"), 60)]).await.unwrap();
        assert_eq!(time(&cat, ids[1]).await, Some(110));
    }
    let order: Vec<_> = cat.photos(&PhotoFilter::default()).await.unwrap();
    assert_eq!(order.iter().map(|p| p.id).collect::<Vec<_>>(), ids);

    // Nhập lại cùng file, hoặc thêm ảnh mới của máy đã chỉnh, vẫn theo độ lệch của máy.
    let more = cat
        .upsert_photos(src, &[photo("b", Some("2"), 50), photo("c", Some("2"), 70)])
        .await
        .unwrap();
    assert_eq!(
        (time(&cat, more[0]).await, time(&cat, more[1]).await),
        (Some(110), Some(130))
    );

    let cameras = cat.cameras().await.unwrap();
    let second = &cameras[0];
    assert_eq!((&second.id, second.photo_count), (&body("2"), 2));
    assert_eq!((second.first_time, second.last_time, second.offset_s), (110, 130, 60));

    cat.set_camera_clocks(&[(body("2"), 0)]).await.unwrap();
    assert_eq!(time(&cat, ids[1]).await, Some(50));
}

/// Chỉnh giờ khi chưa đọc serial, rồi serial tới sau: ảnh nhập vào máy đã có thì theo máy đó.
#[tokio::test]
async fn late_serials_keep_one_offset_per_body() {
    let (_tmp, cat, src) = catalog().await;
    let ids = cat
        .upsert_photos(
            src,
            &[
                photo("a", None, 10),
                photo("b", None, 20),
                photo("c", None, 30),
                photo("d", Some("1"), 40),
            ],
        )
        .await
        .unwrap();
    cat.set_camera_clocks(&[(body(""), 60)]).await.unwrap();
    assert_eq!(time(&cat, ids[3]).await, Some(40));
    cat.set_body_serials(&[(ids[0], "1".into()), (ids[1], "2".into()), (ids[2], "2".into())])
        .await
        .unwrap();
    let mut offsets: Vec<_> = cat
        .cameras()
        .await
        .unwrap()
        .into_iter()
        .map(|c| (c.id.serial, c.first_time, c.last_time, c.offset_s))
        .collect();
    offsets.sort();
    assert_eq!(offsets, [("1".into(), 10, 40, 0), ("2".into(), 80, 90, 60)]);
}
