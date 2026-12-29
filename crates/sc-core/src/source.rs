//! Source selection for the native metadata catalog.
//!
//! A future authorized adapter implements the existing Catalog and
//! SessionProvider ports. The public site is a separate player and is not a
//! catalog source. This build registers no official adapter.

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
            // Official needs credentials in the environment; without them the
            // source stays unavailable and the UI keeps the demo catalog.
            CatalogSource::Official => match crate::official::OfficialConfig::from_env() {
                Ok(_) => Ok(Self {
                    active: CatalogSource::Official,
                    official_available: true,
                }),
                Err(_) => Err(SourceError::OfficialUnavailable),
            },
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
