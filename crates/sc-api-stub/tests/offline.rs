use std::{collections::HashSet, process::Command};

use sc_api_stub::{Section, StubCatalog};
use sc_core::{Catalog, CatalogError, PageRequest, MAX_PAGE_SIZE};

#[test]
fn fixtures_have_consistent_synthetic_references_and_menu() {
    let stub = StubCatalog::from_fixtures().unwrap();
    let all = PageRequest::new(0, MAX_PAGE_SIZE).unwrap();
    let tracks = stub.tracks(all).unwrap();
    let users = stub.users(all).unwrap();
    let playlists = stub.playlists(all).unwrap();
    let track_ids: HashSet<_> = tracks.items.iter().map(|track| &track.id).collect();
    let user_ids: HashSet<_> = users.items.iter().map(|user| &user.id).collect();
    let playlist_ids: HashSet<_> = playlists
        .items
        .iter()
        .map(|playlist| &playlist.id)
        .collect();
    assert_eq!(track_ids.len(), tracks.items.len());
    assert_eq!(user_ids.len(), users.items.len());
    assert_eq!(playlist_ids.len(), playlists.items.len());
    assert!(tracks.items.iter().all(|track| {
        track.id.0.starts_with("fixture-")
            && track.duration_ms > 0
            && user_ids.contains(&track.creator_id)
    }));
    assert!(user_ids.iter().all(|id| id.0.starts_with("fixture-")));
    assert!(playlists.items.iter().all(|playlist| {
        playlist.id.0.starts_with("fixture-")
            && user_ids.contains(&playlist.owner_id)
            && playlist.track_ids.iter().all(|id| track_ids.contains(id))
    }));

    let sections: Vec<_> = stub.menu().iter().map(|entry| entry.section).collect();
    assert_eq!(
        sections,
        [
            Section::Home,
            Section::Feed,
            Section::Library,
            Section::Search,
            Section::Profile,
            Section::Messages,
            Section::Notifications,
            Section::Settings,
        ]
    );
    assert!(stub
        .menu()
        .iter()
        .all(|entry| !entry.label.trim().is_empty()));
}

#[test]
fn page_boundaries_are_stable_for_all_collections() {
    let stub = StubCatalog::from_fixtures().unwrap();
    let first = PageRequest::new(0, 2).unwrap();
    let second = PageRequest::new(2, 2).unwrap();
    let tracks = stub.tracks(first).unwrap();
    assert_eq!(tracks.next_offset, Some(2));
    assert_eq!(tracks.items[0].id.0, "fixture-track-01");

    let last = stub.tracks(second).unwrap();
    assert_eq!(last.items.len(), 1);
    assert_eq!(last.items[0].id.0, "fixture-track-03");
    assert_eq!(last.next_offset, None);
    assert_eq!(stub.users(first).unwrap().next_offset, None);
    assert_eq!(
        stub.users(PageRequest::new(0, 1).unwrap())
            .unwrap()
            .next_offset,
        Some(1)
    );
    assert_eq!(stub.playlists(first).unwrap().items.len(), 1);
    assert_eq!(stub.playlists(first).unwrap().next_offset, None);

    for offset in [3, usize::MAX] {
        let page = stub.tracks(PageRequest::new(offset, 2).unwrap()).unwrap();
        assert!(page.items.is_empty());
        assert_eq!(page.next_offset, None);
    }
}

#[test]
fn invalid_sizes_and_scripted_errors_are_typed() {
    for size in [0, MAX_PAGE_SIZE + 1, usize::MAX] {
        assert_eq!(
            PageRequest::new(0, size),
            Err(CatalogError::InvalidPageSize)
        );
    }
    let page = PageRequest::new(0, 1).unwrap();
    for error in [
        CatalogError::SignInRequired,
        CatalogError::RateLimited,
        CatalogError::Unavailable,
    ] {
        let stub = StubCatalog::from_fixtures().unwrap().with_error(error);
        assert_eq!(stub.tracks(page), Err(error));
        assert_eq!(stub.users(page), Err(error));
        assert_eq!(stub.playlists(page), Err(error));
    }
}

#[test]
fn actual_smoke_binary_browses_fixture_pages() {
    let output = Command::new(env!("CARGO_BIN_EXE_sc-api-stub"))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let contents = String::from_utf8(output.stdout).unwrap();
    assert!(contents.contains("synthetic fixtures"));
    assert!(contents.contains("Session: Unauthorized"));
    assert!(contents.contains("Synthetic search matches: 2"));
    assert!(contents.contains("Tracks on first page: 2; next offset: Some(2)"));
    assert!(contents.contains("Tracks on next page: 1; next offset: None"));
}

#[test]
fn metadata_rejects_unknown_fixture_fields() {
    let unexpected = r#"{"id":"fixture-user-01","display_name":"Synthetic","unexpected":true}"#;
    assert!(serde_json::from_str::<sc_core::User>(unexpected).is_err());
}

#[test]
fn search_lowercases_and_paginates_before_returning_typed_hits() {
    use sc_core::SearchHit;

    let stub = StubCatalog::from_fixtures().unwrap();
    let hits = stub
        .search("  эХо  ", PageRequest::new(0, 1).unwrap())
        .unwrap();
    assert!(
        matches!(hits.items.as_slice(), [SearchHit::Track(track)] if track.id.0 == "fixture-track-03")
    );
    assert_eq!(hits.next_offset, Some(1));

    let next = stub.search("ЭХО", PageRequest::new(1, 1).unwrap()).unwrap();
    assert!(
        matches!(next.items.as_slice(), [SearchHit::User(user)] if user.id.0 == "fixture-user-02")
    );
    assert_eq!(next.next_offset, None);

    let request = PageRequest::new(0, MAX_PAGE_SIZE).unwrap();
    assert!(matches!(
        stub.search("Assortment", request).unwrap().items.as_slice(),
        [SearchHit::Playlist(_)]
    ));
    for query in [" ", "missing synthetic title"] {
        assert!(stub.search(query, request).unwrap().items.is_empty());
    }
}

#[test]
fn typed_lookup_preserves_playlist_track_order_and_reports_missing_ids() {
    use sc_core::{PlaylistId, TrackId, UserId};

    let stub = StubCatalog::from_fixtures().unwrap();
    let playlist = stub
        .playlist(&PlaylistId("fixture-playlist-01".into()))
        .unwrap();
    let ids: Vec<_> = playlist.track_ids.iter().map(|id| id.0.as_str()).collect();
    assert_eq!(ids, ["fixture-track-02", "fixture-track-01"]);
    for id in &playlist.track_ids {
        let track = stub.track(id).unwrap();
        assert_eq!(track.id, *id);
        assert_eq!(stub.user(&track.creator_id).unwrap().id, track.creator_id);
    }

    let missing = "fixture-missing";
    assert_eq!(
        stub.track(&TrackId(missing.into())),
        Err(CatalogError::NotFound)
    );
    assert_eq!(
        stub.user(&UserId(missing.into())),
        Err(CatalogError::NotFound)
    );
    assert_eq!(
        stub.playlist(&PlaylistId(missing.into())),
        Err(CatalogError::NotFound)
    );
}

#[test]
fn only_the_simulated_network_error_gets_one_retry() {
    let page = PageRequest::new(0, 1).unwrap();
    let recovered = StubCatalog::from_fixtures()
        .unwrap()
        .with_scripted_errors([CatalogError::Network]);
    assert_eq!(recovered.tracks(page).unwrap().items.len(), 1);
    assert_eq!(recovered.attempts(), 2);

    let failed = StubCatalog::from_fixtures()
        .unwrap()
        .with_scripted_errors([CatalogError::Network; 3]);
    assert_eq!(failed.tracks(page), Err(CatalogError::Network));
    assert_eq!(failed.attempts(), 2);

    for error in [
        CatalogError::Auth,
        CatalogError::RateLimit,
        CatalogError::NotFound,
        CatalogError::Unavailable,
    ] {
        let stub = StubCatalog::from_fixtures()
            .unwrap()
            .with_scripted_errors([error, CatalogError::Network]);
        assert_eq!(stub.search("fixture", page), Err(error));
        assert_eq!(stub.attempts(), 1);
    }
}

#[test]
fn offline_session_stays_unauthorized_with_a_separate_memory_store() {
    use sc_api_stub::session::{MemoryTokenStore, OfflineSession};
    use sc_core::{
        session::{OfficialToken, SessionProvider, SessionStatus, TokenStore},
        AuthorizationUnavailable, OfficialAuthorization,
    };

    let provider = OfflineSession;
    let mut store = MemoryTokenStore::default();
    assert_eq!(provider.status(), SessionStatus::Unauthorized);
    assert_eq!(provider.begin_sign_in(), Err(AuthorizationUnavailable));
    assert!(store.load().unwrap().is_none());
    store
        .save(OfficialToken::from_official_provider(
            "fixture-credential".into(),
        ))
        .unwrap();
    assert_eq!(
        store.load().unwrap().unwrap().expose(),
        "fixture-credential"
    );
    assert_eq!(provider.status(), SessionStatus::Unauthorized);
    store.clear().unwrap();
    assert!(store.load().unwrap().is_none());
}
