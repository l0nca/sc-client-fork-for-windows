use sc_api_stub::StubCatalog;
use sc_core::session::{SessionProvider, SessionStatus};
use sc_core::source::require_catalog_session;
use sc_core::{Catalog, CatalogError, Page, PageRequest, Track, UserId};

struct MockAuthorizer(SessionStatus);

impl SessionProvider for MockAuthorizer {
    fn status(&self) -> SessionStatus {
        self.0.clone()
    }
}

fn private_tracks(
    authorizer: &dyn SessionProvider,
    transport: &dyn Catalog,
) -> Result<Page<Track>, CatalogError> {
    require_catalog_session(authorizer)?;
    transport.tracks(PageRequest::new(0, 2)?)
}

#[test]
fn denied_mock_session_does_not_call_catalog() {
    let transport = StubCatalog::from_fixtures().unwrap();
    let authorizer = MockAuthorizer(SessionStatus::Unauthorized);
    assert_eq!(
        private_tracks(&authorizer, &transport),
        Err(CatalogError::Auth)
    );
    assert_eq!(transport.attempts(), 0);
}

#[test]
fn authorized_mock_reports_rate_limit_and_bounded_network_failure() {
    let authorizer = MockAuthorizer(SessionStatus::Authorized {
        user_id: UserId("fixture-user-01".into()),
    });
    for (error, attempts) in [(CatalogError::RateLimit, 1), (CatalogError::Network, 2)] {
        let transport = StubCatalog::from_fixtures().unwrap().with_error(error);
        assert_eq!(private_tracks(&authorizer, &transport), Err(error));
        assert_eq!(transport.attempts(), attempts);
    }
    let transport = StubCatalog::from_fixtures().unwrap();
    assert_eq!(
        private_tracks(&authorizer, &transport).unwrap().items.len(),
        2
    );
}
