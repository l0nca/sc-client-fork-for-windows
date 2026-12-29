//! Token authorization for the official catalog, loaded from the process
//! environment. The Tauri binary does not read `.env` by itself, so the
//! launcher (or the shell) has to export the variables first.

use sc_core::official::OfficialCatalog;
use std::sync::{Mutex, OnceLock};

static CATALOG: OnceLock<Mutex<Option<OfficialCatalog>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<OfficialCatalog>> {
    CATALOG.get_or_init(|| Mutex::new(None))
}

/// Build the official catalog from the environment, or report why not.
pub fn load() -> Result<OfficialCatalog, String> {
    OfficialCatalog::from_env().map_err(|error| error.to_string())
}

/// Remember a catalog so later commands can reuse the same session.
pub fn store(catalog: OfficialCatalog) {
    *slot().lock().expect("catalog slot poisoned") = Some(catalog);
}

/// The stored catalog, if authorization succeeded earlier.
pub fn get() -> Option<OfficialCatalog> {
    slot().lock().expect("catalog slot poisoned").as_ref().map(|catalog| {
        // OfficialCatalog holds a Mutex, so clone the credentials instead.
        OfficialCatalog::new(catalog.config().clone())
    })
}

/// Try to refresh the stored session; returns false when it cannot renew.
pub fn renew() -> bool {
    match get() {
        Some(catalog) => catalog.renew().is_ok(),
        None => false,
    }
}