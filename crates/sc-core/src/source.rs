//! Source selection for the native metadata catalog.
//!
//! Offline defaults. The desktop shell owns any connected account and
//! commits selection after validating its initial snapshot.

use crate::{session::SessionProvider, session::SessionStatus, CatalogError, UserId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSource {
    Demo,
    Official,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SourceStatus {
    pub active: CatalogSource,
    pub official_available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize)]
#[serde(rename_all = "snake_case")]
#[error("Official native catalog is unavailable")]
pub enum SourceError {
    OfficialUnavailable,
}

impl SourceStatus {
    pub const fn current() -> Self {
        Self {
            active: CatalogSource::Demo,
            official_available: false,
        }
    }

    pub fn select(source: CatalogSource) -> Result<Self, SourceError> {
        match source {
            CatalogSource::Demo => Ok(Self::current()),
            CatalogSource::Official => Err(SourceError::OfficialUnavailable),
        }
    }
}

/// Require an authorized session before accessing a private metadata operation.
/// Callers still have to enforce permissions for the individual operation.
pub fn require_catalog_session(session: &dyn SessionProvider) -> Result<UserId, CatalogError> {
    match session.status() {
        SessionStatus::Unauthorized => Err(CatalogError::Auth),
        SessionStatus::Authorized { user_id } => Ok(user_id),
    }
}
