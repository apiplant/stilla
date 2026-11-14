//! Against a real Postgres: set STILLA_TEST_DATABASE_URL (skipped otherwise).

use stilla_core::VfsPath;
use stilla_db::{EventRow, StillaDb};
use uuid::Uuid;

async fn db() -> Option<StillaDb> {
    let url = std::env::var("STILLA_TEST_DATABASE_URL").ok()?;
    let db = StillaDb::new(apiplant_db::Db::connect(&url, 2).await.unwrap());
    db.migrate().await.unwrap();
    Some(db)
}

#[tokio::test]
async fn events_with_and_without_optional_fields() {
    let Some(db) = db().await else { return };
    let org = Uuid::new_v4();
    let path = VfsPath::parse("/a.txt").unwrap();
    db.record_event(
        org,
        EventRow {
            kind: "create",
            to: Some(&path),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    db.record_event(
        org,
        EventRow {
            file_id: Some(Uuid::new_v4()),
            kind: "modify",
            to: Some(&path),
            version_id: Some(7),
            user: Some(Uuid::new_v4()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn every_combination_of_optional_event_fields() {
    let Some(db) = db().await else { return };
    let org = Uuid::new_v4();
    let path = VfsPath::parse("/a.txt").unwrap();
    for mask in 0..32u32 {
        let row = EventRow {
            file_id: (mask & 1 != 0).then(Uuid::new_v4),
            kind: "x",
            from: (mask & 2 != 0).then_some(&path),
            to: (mask & 4 != 0).then_some(&path),
            version_id: (mask & 8 != 0).then_some(3),
            user: (mask & 16 != 0).then(Uuid::new_v4),
        };
        if let Err(e) = db.record_event(org, row).await {
            panic!("mask {mask:05b}: {e}");
        }
    }
}
