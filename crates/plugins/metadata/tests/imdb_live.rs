//! Live check for the IMDb provider (network, so `#[ignore]`d):
//! `cargo test -p stilla-plugin-metadata --test imdb_live -- --ignored`

use std::time::Duration;

use stilla_plugin_api::services::{MetaQuery, MetadataProvider, ServiceCtx};
use stilla_plugin_metadata::Imdb;

#[tokio::test]
#[ignore = "hits the network; run with -- --ignored"]
async fn brazil_1985_is_found() {
    let ctx = ServiceCtx::new(
        None,
        "en",
        Some(std::env::temp_dir().join("stilla-mdctest")),
    );
    let imdb = Imdb;

    let cands = imdb
        .search(
            &ctx,
            &MetaQuery {
                kind: "movie".into(),
                title: "Brazil".into(),
                year: Some(1985),
                ..Default::default()
            },
        )
        .await
        .expect("imdb search");
    let top = cands
        .iter()
        .find(|c| c.title == "Brazil" && c.year == Some(1985))
        .expect("Brazil (1985) among candidates");
    assert!(top.id.starts_with("tt"), "{}", top.id);

    let d = imdb.details(&ctx, "movie", &top.id).await.expect("details");
    assert_eq!(d.title, "Brazil");
    assert_eq!(d.year, Some(1985));
    assert!(d.poster.is_some(), "poster");
    assert!(
        d.overview.len() > 40,
        "summary from Wikipedia: {:?}",
        d.overview
    );
    assert!(!d.people.is_empty(), "credits: {:?}", d.people);
    assert!(d.url.is_some(), "link (Wikipedia article or IMDb page)");
}
