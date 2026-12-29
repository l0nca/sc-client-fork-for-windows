//! Synthetic session and credential storage used by offline tests.

use sc_core::{
    session::{OfficialToken, SessionProvider, SessionStatus, TokenStore, TokenStoreUnavailable},
    AuthorizationUnavailable, OfficialAuthorization,
};

#[derive(Default)]
pub struct OfflineSession;

impl SessionProvider for OfflineSession {
    fn status(&self) -> SessionStatus {
        SessionStatus::Unauthorized
    }
}

impl OfficialAuthorization for OfflineSession {
    fn begin_sign_in(&self) -> Result<(), AuthorizationUnavailable> {
        Err(AuthorizationUnavailable)
    }
}

#[derive(Default)]
pub struct MemoryTokenStore {
    token: Option<OfficialToken>,
}

impl TokenStore for MemoryTokenStore {
    fn load(&self) -> Result<Option<OfficialToken>, TokenStoreUnavailable> {
        Ok(self.token.clone())
    }

    fn save(&mut self, token: OfficialToken) -> Result<(), TokenStoreUnavailable> {
        self.token = Some(token);
        Ok(())
    }

    fn clear(&mut self) -> Result<(), TokenStoreUnavailable> {
        self.token = None;
        Ok(())
    }
}
