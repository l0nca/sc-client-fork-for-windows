//! Live check against the real account. Skipped unless SC_CLIENT_ID and
//! SC_OAUTH_TOKEN are present (TZ §5.2: live tests stay outside CI).

use sc_core::{
    official::OfficialCatalog, session::SessionProvider, Catalog, CatalogError, PageRequest,
    TrackId,
};

fn config() -> Option<OfficialCatalog> {
    match OfficialCatalog::from_env() {
        Ok(catalog) => Some(catalog),
        Err(CatalogError::Auth) => None,
        Err(other) => panic!("unexpected error: {other}"),
    }
}

#[test]
fn live_session_is_authorized() {
    let Some(catalog) = config() else {
        eprintln!("skipped: no SC_CLIENT_ID/SC_OAUTH_TOKEN");
        return;
    };
    assert!(matches!(
        catalog.config().status(),
        sc_core::session::SessionStatus::Authorized { .. }
    ));
}

#[test]
fn live_search_returns_tracks() {
    let Some(catalog) = config() else {
        eprintln!("skipped: no SC_CLIENT_ID/SC_OAUTH_TOKEN");
        return;
    };
    let page = catalog
        .search("boards of canada", PageRequest::new(0, 5).unwrap())
        .expect("search");
    assert!(!page.items.is_empty(), "search returned nothing");
}

#[test]
fn live_refresh_reports_honestly() {
    let Some(catalog) = config() else {
        eprintln!("skipped: no SC_CLIENT_ID/SC_OAUTH_TOKEN");
        return;
    };
    // The web client id is not an OAuth2 client, so invalid_grant is expected;
    // the adapter must surface it instead of pretending the token renewed.
    let result = catalog.renew();
    assert!(result.is_err(), "web client id unexpectedly refreshed");
    assert!(matches!(result, Err(CatalogError::Unavailable)));
    // The session must still work after a failed refresh.
    assert!(matches!(
        catalog.config().status(),
        sc_core::session::SessionStatus::Authorized { .. }
    ));
}

#[test]
fn live_stream_url_resolves() {
    let Some(catalog) = config() else {
        eprintln!("skipped: no SC_CLIENT_ID/SC_OAUTH_TOKEN");
        return;
    };
    let page = catalog
        .search("boards of canada", PageRequest::new(0, 1).unwrap())
        .expect("search");
    let hit = &page.items[0];
    let id = match hit {
        sc_core::SearchHit::Track(track) => track.id.clone(),
        other => panic!("expected a track, got {other:?}"),
    };
    let url = catalog
        .stream_url(&TrackId(id.0.clone()))
        .expect("stream url");
    assert!(
        url.starts_with("https://api-v2.soundcloud.com/media/"),
        "{url}"
    );
}
