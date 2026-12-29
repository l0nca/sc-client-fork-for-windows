//! Ports for an official provider and a future secure token store.

use crate::UserId;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStatus {
    Unauthorized,
    Authorized { user_id: UserId },
}

pub trait SessionProvider {
    fn status(&self) -> SessionStatus;
}

/// Credential supplied by an official authorization provider.
#[derive(Clone)]
pub struct OfficialToken(String);

impl std::fmt::Debug for OfficialToken {
    /// The token is a secret; never print its value.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("OfficialToken")
            .field(&"<redacted>")
            .finish()
    }
}

impl OfficialToken {
    pub fn from_official_provider(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("token store unavailable")]
pub struct TokenStoreUnavailable;

pub trait TokenStore {
    fn load(&self) -> Result<Option<OfficialToken>, TokenStoreUnavailable>;
    fn save(&mut self, token: OfficialToken) -> Result<(), TokenStoreUnavailable>;
    fn clear(&mut self) -> Result<(), TokenStoreUnavailable>;
}
