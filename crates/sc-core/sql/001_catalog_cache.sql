BEGIN IMMEDIATE;

CREATE TABLE catalog_cache (
    kind TEXT NOT NULL CHECK (kind IN ('track', 'user', 'playlist')),
    entity_id TEXT NOT NULL CHECK (length(entity_id) > 0),
    payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
    last_used INTEGER NOT NULL CHECK (last_used >= 0),
    payload_bytes INTEGER GENERATED ALWAYS AS (length(CAST(payload AS BLOB))) STORED,
    PRIMARY KEY (kind, entity_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX catalog_cache_recency ON catalog_cache (last_used DESC, kind, entity_id);

PRAGMA user_version = 1;
COMMIT;
