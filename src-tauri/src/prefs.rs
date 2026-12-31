use rusqlite::{params, Connection};
use sc_core::official::StreamQuality;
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
    pub stream_quality: StreamQuality,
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
        match version {
            0 => transaction.execute_batch(include_str!("../schema.sql"))?,
            1 | 2 => {}
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        if version < 2 {
            transaction.execute_batch(
                "ALTER TABLE preview_preferences ADD COLUMN stream_quality TEXT NOT NULL
                 DEFAULT 'standard' CHECK (stream_quality IN ('standard', 'high'));
                 PRAGMA user_version = 2;",
            )?;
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
                "SELECT width, height, compact, stream_quality FROM preview_preferences WHERE singleton = 1",
                [],
                |row| {
                    Ok(Layout {
                        width: row.get(0)?,
                        height: row.get(1)?,
                        compact: row.get(2)?,
                        stream_quality: StreamQuality::from_preference(&row.get::<_, String>(3)?),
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

    fn set_quality(&self, quality: StreamQuality) -> Result<(), String> {
        self.connection()?
            .execute(
                "UPDATE preview_preferences SET stream_quality = ?1 WHERE singleton = 1",
                [quality.preference()],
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
    Quality { quality: StreamQuality },
}

#[tauri::command]
pub fn preview_preferences(
    action: LayoutAction,
    preferences: tauri::State<'_, Preferences>,
) -> Result<Layout, String> {
    match action {
        LayoutAction::Read {} => {}
        LayoutAction::Sidebar { compact } => preferences.set_sidebar(compact)?,
        LayoutAction::Quality { quality } => preferences.set_quality(quality)?,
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
        assert_eq!(
            prefs.layout().unwrap().stream_quality,
            StreamQuality::Standard
        );
        assert!(!prefs.layout().unwrap().compact);
        prefs.set_sidebar(true).unwrap();
        prefs.set_quality(StreamQuality::High).unwrap();
        prefs.save_size(870.0, 590.0).unwrap();
        prefs.save_size(10.0, 10.0).unwrap();
        let layout = prefs.layout().unwrap();
        assert!(layout.compact);
        assert_eq!(layout.stream_quality, StreamQuality::High);
        assert_eq!((layout.width, layout.height), (870.0, 590.0));
    }

    #[test]
    fn old_preferences_keep_their_layout_after_quality_is_added() {
        let database = Connection::open_in_memory().unwrap();
        database
            .execute_batch(include_str!("../schema.sql"))
            .unwrap();
        database
            .execute_batch("UPDATE preview_preferences SET compact=1, width=900 WHERE singleton=1;")
            .unwrap();
        let preferences = Preferences::new(database).unwrap();
        let settings = preferences.layout().unwrap();
        assert!(settings.compact);
        assert_eq!(settings.width, 900.0);
        assert_eq!(settings.stream_quality, StreamQuality::Standard);
    }
}
