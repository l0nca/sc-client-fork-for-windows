//! Checks the Phase 1 SQL against the bundled SQLite used by the shell.

use rusqlite::{params, Connection};

#[test]
fn fixture_metadata_round_trips_and_lru_keeps_recent_entity() {
    use sc_core::{Catalog, PageRequest};

    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!(
        "../../crates/sc-core/sql/001_catalog_cache.sql"
    ))
    .unwrap();
    let tracks = sc_api_stub::StubCatalog::from_fixtures()
        .unwrap()
        .tracks(PageRequest::new(0, 2).unwrap())
        .unwrap()
        .items;
    for (touch, track) in tracks.iter().enumerate() {
        db.execute(
            "INSERT INTO catalog_cache(kind, entity_id, payload, last_used) VALUES ('track', ?1, ?2, ?3)",
            params![track.id.0, serde_json::to_string(track).unwrap(), touch as i64],
        ).unwrap();
    }
    let budget = serde_json::to_string(&tracks[1]).unwrap().len() as i64;
    db.execute(
        include_str!("../../crates/sc-core/sql/trim_catalog_cache.sql"),
        &[(":byte_budget", &budget)],
    )
    .unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM catalog_cache", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);
    let json: String = db
        .query_row("SELECT payload FROM catalog_cache", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        serde_json::from_str::<sc_core::Track>(&json).unwrap(),
        tracks[1]
    );
}
