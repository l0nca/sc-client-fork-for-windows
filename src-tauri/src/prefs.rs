use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::Mutex};

pub struct Preferences {
    database: Mutex<Connection>,
}

#[derive(Debug, Serialize)]
pub struct Layout {
    pub width: f64,
    pub height: f64,
    pub compact: bool,
}

impl Preferences {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(Self::new(Connection::open(path)?)?)
    }

    fn new(mut database: Connection) -> rusqlite::Result<Self> {
        let transaction = database.transaction()?;
        let version: i32 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            transaction.execute_batch(include_str!("../schema.sql"))?;
        } else if version != 1 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        transaction.commit()?;
        Ok(Self {
            database: Mutex::new(database),
        })
    }

    fn connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.database
            .lock()
            .map_err(|_| "Settings unavailable".into())
    }

    pub fn layout(&self) -> Result<Layout, String> {
        self.connection()?
            .query_row(
                "SELECT width, height, compact FROM preview_preferences WHERE singleton = 1",
                [],
                |row| {
                    Ok(Layout {
                        width: row.get(0)?,
                        height: row.get(1)?,
                        compact: row.get(2)?,
                    })
                },
            )
            .map_err(|error| error.to_string())
    }

    pub fn save_size(&self, width: f64, height: f64) -> Result<(), String> {
        if !(660.0..=2400.0).contains(&width) || !(500.0..=1600.0).contains(&height) {
            return Ok(());
        }
        self.connection()?
            .execute(
                "UPDATE preview_preferences SET width = ?1, height = ?2 WHERE singleton = 1",
                params![width, height],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn set_sidebar(&self, compact: bool) -> Result<(), String> {
        self.connection()?
            .execute(
                "UPDATE preview_preferences SET compact = ?1 WHERE singleton = 1",
                [compact],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayoutAction {
    Read {},
    Sidebar { compact: bool },
}

#[tauri::command]
pub fn preview_preferences(
    action: LayoutAction,
    preferences: tauri::State<'_, Preferences>,
) -> Result<Layout, String> {
    if let LayoutAction::Sidebar { compact } = action {
        preferences.set_sidebar(compact)?;
    }
    preferences.layout()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_migration_and_mutates_only_the_requested_field() {
        let prefs = Preferences::new(Connection::open_in_memory().unwrap()).unwrap();
        assert_eq!(prefs.layout().unwrap().width, 1080.0);
        assert!(!prefs.layout().unwrap().compact);
        prefs.set_sidebar(true).unwrap();
        prefs.save_size(870.0, 590.0).unwrap();
        prefs.save_size(10.0, 10.0).unwrap();
        let layout = prefs.layout().unwrap();
        assert!(layout.compact);
        assert_eq!((layout.width, layout.height), (870.0, 590.0));
    }
}
