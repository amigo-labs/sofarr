//! The jobs of the server write at the same time. A method that reads before it writes has
//! to wait for another writer like every other one, not fail with "database is locked".

use std::path::PathBuf;
use std::time::Duration;

use sofarr_db::{Availability, Db, FileRef, MediaRef, MovieFile, NewBlock, NewMovie, SubtitleKind};

/// A database file of its own: only there do several connections compete.
async fn library(name: &str) -> (Db, i64, PathBuf) {
    let dir = std::env::temp_dir().join(format!("sofarr-db-writes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let db = Db::open(&dir.join("sofarr.db")).await.expect("open");
    let movie = db
        .upsert_movie(
            &NewMovie {
                tmdb_id: 1,
                imdb_id: None,
                title: "Film".to_owned(),
                original_title: None,
                title_de: None,
                year: None,
                runtime_minutes: 90,
                original_language: None,
                monitored: true,
                quality_profile_id: 1,
                path: "/m".to_owned(),
                radarr_id: None,
                alternative_titles: vec![],
                availability: Availability::default(),
                tags: vec![],
            },
            jiff::Timestamp::UNIX_EPOCH,
        )
        .await
        .expect("movie");
    let file = MovieFile {
        relative_path: "a.mkv".to_owned(),
        size: 10,
        quality: "WEBDL-1080p".to_owned(),
        revision_version: 1,
        revision_real: 0,
        release_group: None,
        scene_name: None,
        custom_format_score: 0,
    };
    db.set_file(movie, &file, jiff::Timestamp::UNIX_EPOCH)
        .await
        .expect("file");
    (db, movie, dir)
}

/// Another job in the middle of a write that ends a moment later.
async fn other_writer(db: &Db) -> tokio::task::JoinHandle<()> {
    let mut tx = db.pool().begin().await.expect("begin");
    sqlx::query("INSERT INTO settings (key, value) VALUES ('other', '1')")
        .execute(&mut *tx)
        .await
        .expect("write");
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        tx.commit().await.expect("commit");
    })
}

#[tokio::test]
async fn storing_subtitle_needs_waits_for_another_writer() {
    let (db, movie, dir) = library("needs").await;
    let file = FileRef::Movie(movie);
    let other = other_writer(&db).await;
    db.set_subtitle_needs(file, &[("de".to_owned(), SubtitleKind::Normal)])
        .await
        .expect("waits instead of failing");
    other.await.expect("other writer");
    assert_eq!(db.subtitle_needs(Some(file)).await.expect("needs").len(), 1);
    db.pool().close().await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn blocklisting_waits_for_another_writer() {
    let (db, movie, dir) = library("block").await;
    let block = NewBlock {
        media: MediaRef::Movie(movie),
        title: "Film.2020-A".to_owned(),
        normalized_title: "film 2020 a".to_owned(),
        guid: "g1".to_owned(),
        indexer: "idx".to_owned(),
        reason: "FAILURE/PAR".to_owned(),
    };
    let other = other_writer(&db).await;
    let added = db
        .add_block(&block, jiff::Timestamp::UNIX_EPOCH)
        .await
        .expect("waits instead of failing");
    other.await.expect("other writer");
    assert!(added);
    db.pool().close().await;
    let _ = std::fs::remove_dir_all(dir);
}
