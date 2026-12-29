use crate::auth;
use sc_core::source::{CatalogSource, SourceError, SourceStatus};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceAction {
    Read {},
    Select { source: CatalogSource },
}

/// Which token the official adapter expects, for the settings screen.
#[derive(Serialize)]
pub struct TokenHelp {
    /// Name of the environment variable holding the access token.
    token_var: &'static str,
    /// Name of the variable holding the paired refresh token.
    refresh_var: &'static str,
    /// What the access token actually is.
    token_kind: &'static str,
    /// Whether a refresh token is present in the environment.
    refresh_present: bool,
}

#[tauri::command]
pub fn token_help() -> TokenHelp {
    TokenHelp {
        token_var: "SC_OAUTH_TOKEN",
        refresh_var: "SC_OAUTH_REFRESH_TOKEN",
        token_kind: "web session access token: localStorage['OAuth.2.'].access_token on soundcloud.com, sent as 'Authorization: OAuth <token>'",
        refresh_present: std::env::var("SC_OAUTH_REFRESH_TOKEN")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false),
    }
}

#[tauri::command]
pub fn preview_source(action: SourceAction) -> Result<SourceStatus, SourceError> {
    match action {
        SourceAction::Read {} => Ok(SourceStatus::current()),
        SourceAction::Select { source: CatalogSource::Official } => {
            // Authorize once, keep the session, then report the switch.
            match auth::load() {
                Ok(catalog) => {
                    auth::store(catalog);
                    Ok(SourceStatus {
                        active: CatalogSource::Official,
                        official_available: true,
                    })
                }
                Err(_) => Err(SourceError::OfficialUnavailable),
            }
        }
        SourceAction::Select { source: CatalogSource::Demo } => SourceStatus::select(CatalogSource::Demo),
    }
}

/// Renew the stored session token; false means re-login is required.
#[tauri::command]
pub fn renew_token() -> bool {
    auth::renew()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_selection_remains_blocked_and_demo_is_unchanged() {
        assert_eq!(
            preview_source(SourceAction::Select {
                source: CatalogSource::Official
            }),
            Err(SourceError::OfficialUnavailable)
        );
        let status = preview_source(SourceAction::Read {}).unwrap();
        assert_eq!(status.active, CatalogSource::Demo);
        assert!(!status.official_available);
    }
}
