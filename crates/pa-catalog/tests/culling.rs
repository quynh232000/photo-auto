//! Test kết quả culling trên SQLite thật: bất biến "người dùng thắng AI", thu gọn nhóm, lọc theo
//! điểm, và chủ sở hữu cờ khi nhập lại.

use pa_catalog::{
    AppliedFlags, Catalog, CatalogError, Flag, FlagSource, NewBurst, NewPhoto, NewScore, Page, PhotoFilter, PhotoId,
};
use serde_json::json;

const ALL: Page = Page { offset: 0, limit: 100 };

/// Catalog tạm có `n` ảnh chụp cách nhau 1 giây.
async fn setup(n: i64) -> (tempfile::TempDir, Catalog, Vec<PhotoId>) {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án cưới"), "p").await.unwrap();
    let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
    let photos: Vec<NewPhoto> = (0..n)
        .map(|i| NewPhoto {
            source_path: format!("E:/Ảnh/{i}.ARW"),
            file_hash: format!("h{i}"),
            capture_time: Some(i),
            orientation: 1,
            ..Default::default()
        })
        .collect();
    let ids = cat.upsert_photos(src, &photos).await.unwrap();
    (tmp, cat, ids)
}

fn score(id: PhotoId, overall: f64, suggestion: Flag) -> NewScore {
    NewScore {
        photo_id: id,
        overall,
        suggestion,
        detail: json!({ "reasons": ["good_single"] }),
    }
}

async fn flags(cat: &Catalog) -> Vec<(Flag, FlagSource)> {
    let l = cat.list_photos(&PhotoFilter::default(), ALL).await.unwrap();
    l.iter().map(|p| (p.flag, p.flag_source)).collect()
}

/// Nhóm 0..3 (tốt nhất: 1), ảnh lẻ 3 (giữ) và 4 (loại).
fn sample(ids: &[PhotoId]) -> (Vec<NewBurst>, Vec<NewScore>) {
    (
        vec![NewBurst {
            members: ids[..3].to_vec(),
            best: ids[1],
        }],
        vec![
            score(ids[0], 0.5, Flag::None),
            score(ids[1], 0.9, Flag::Pick),
            score(ids[2], 0.6, Flag::None),
            score(ids[3], 0.8, Flag::Pick),
            score(ids[4], 0.1, Flag::Reject),
        ],
    )
}

#[tokio::test]
async fn applies_suggestions_and_reads_back() {
    let (_t, cat, ids) = setup(5).await;
    let (b, s) = sample(&ids);
    assert_eq!(
        cat.replace_culling(&b, &s, "x@1").await.unwrap(),
        AppliedFlags { picked: 2, rejected: 1 }
    );
    use Flag::{None, Pick, Reject};
    let got: Vec<Flag> = flags(&cat).await.into_iter().map(|f| f.0).collect();
    assert_eq!(got, [None, Pick, None, Pick, Reject]);

    let rows = cat.scores().await.unwrap();
    assert_eq!(rows.len(), 5);
    assert_eq!(
        (rows[1].burst_id, rows[1].burst_size, rows[1].is_best),
        (Some(ids[0].0), 3, true)
    );
    assert_eq!(
        (rows[3].burst_id, rows[3].burst_size, rows[3].is_best),
        (Option::None, 0, false)
    );
    let members = cat.burst_photos(ids[0].0).await.unwrap();
    assert_eq!(members.iter().map(|p| p.id).collect::<Vec<_>>(), ids[..3]);

    // Chạy lại với kết quả khác: cờ AI cũ được gỡ.
    let r = cat
        .replace_culling(&[], &[score(ids[0], 0.7, Pick)], "x@1")
        .await
        .unwrap();
    assert_eq!(r, AppliedFlags { picked: 1, rejected: 0 });
    assert_eq!(
        cat.count_photos(&PhotoFilter {
            flag: Some(None),
            ..Default::default()
        })
        .await
        .unwrap(),
        4
    );
    assert!(cat.burst_photos(ids[0].0).await.unwrap().is_empty());
    assert_eq!(cat.clear_ai_flags().await.unwrap(), 1);
    assert_eq!(cat.scores().await.unwrap().len(), 1);
}

#[tokio::test]
async fn user_decisions_always_win() {
    let (_t, cat, ids) = setup(5).await;
    // Người dùng Pick ảnh 0 trong nhóm, bỏ cờ ảnh 3, và tự giữ ảnh 4 mà AI muốn loại.
    cat.set_flag(&ids[0..1], Flag::Pick, FlagSource::User).await.unwrap();
    cat.set_flag(&ids[3..4], Flag::None, FlagSource::User).await.unwrap();
    cat.set_flag(&ids[4..5], Flag::Pick, FlagSource::User).await.unwrap();
    let (b, s) = sample(&ids);
    let r = cat.replace_culling(&b, &s, "x@1").await.unwrap();
    assert_eq!(r, AppliedFlags { picked: 0, rejected: 0 });
    let user = |f| (f, FlagSource::User);
    let ai = (Flag::None, FlagSource::Ai);
    assert_eq!(
        flags(&cat).await,
        [user(Flag::Pick), ai, ai, user(Flag::None), user(Flag::Pick)]
    );
    assert_eq!(cat.clear_ai_flags().await.unwrap(), 0);
}

#[tokio::test]
async fn collapse_and_score_filters() {
    let (_t, cat, ids) = setup(6).await;
    let (b, s) = sample(&ids);
    cat.replace_culling(&b, &s, "x@1").await.unwrap();
    let list = |f: PhotoFilter| {
        let cat = cat.clone();
        async move {
            let l = cat.list_photos(&f, ALL).await.unwrap();
            assert_eq!(cat.count_photos(&f).await.unwrap(), l.len() as i64);
            l.into_iter().map(|p| p.id).collect::<Vec<_>>()
        }
    };
    let collapsed = PhotoFilter {
        collapse_bursts: true,
        ..Default::default()
    };
    // Ảnh 5 chưa chấm vẫn hiện.
    assert_eq!(list(collapsed.clone()).await, [ids[1], ids[3], ids[4], ids[5]]);
    cat.set_flag(&ids[2..3], Flag::Pick, FlagSource::User).await.unwrap();
    assert_eq!(list(collapsed.clone()).await, ids[1..]);
    // Lọc đích danh cờ thì không thu gọn.
    let none = PhotoFilter {
        flag: Some(Flag::None),
        ..collapsed
    };
    assert_eq!(list(none).await, [ids[0], ids[5]]);
    assert_eq!(
        list(PhotoFilter {
            min_score: Some(0.8),
            ..Default::default()
        })
        .await,
        [ids[1], ids[3]]
    );
}

#[tokio::test]
async fn unknown_photo_keeps_previous_result() {
    let (_t, cat, ids) = setup(5).await;
    let (b, s) = sample(&ids);
    cat.replace_culling(&b, &s, "x@1").await.unwrap();
    let e = cat
        .replace_culling(&[], &[score(PhotoId(999), 0.5, Flag::Pick)], "x@1")
        .await;
    assert!(matches!(e, Err(CatalogError::Missing("photo"))), "{e:?}");
    assert_eq!(cat.scores().await.unwrap().len(), 5);
    assert_eq!(flags(&cat).await[1].0, Flag::Pick);
}

#[tokio::test]
async fn reimport_keeps_flag_owner() {
    let (_t, cat, ids) = setup(2).await;
    assert_eq!(flags(&cat).await, [(Flag::None, FlagSource::Ai); 2]);
    cat.set_flag(&ids[..1], Flag::None, FlagSource::User).await.unwrap();
    let src = cat.sources().await.unwrap()[0].id;
    let again = NewPhoto {
        source_path: "E:/Ảnh/0.ARW".into(),
        orientation: 1,
        ..Default::default()
    };
    cat.upsert_photos(src, &[again]).await.unwrap();
    let mut owners: Vec<_> = flags(&cat).await.into_iter().map(|f| f.1 == FlagSource::User).collect();
    owners.sort_unstable();
    assert_eq!(owners, [false, true]);
}
