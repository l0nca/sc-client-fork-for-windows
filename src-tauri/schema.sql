CREATE TABLE IF NOT EXISTS preview_preferences (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    width REAL NOT NULL CHECK (width BETWEEN 660 AND 2400),
    height REAL NOT NULL CHECK (height BETWEEN 500 AND 1600),
    compact INTEGER NOT NULL CHECK (compact IN (0, 1))
) STRICT;
INSERT INTO preview_preferences VALUES (1, 1080, 720, 0)
    ON CONFLICT(singleton) DO NOTHING;
PRAGMA user_version = 1;
