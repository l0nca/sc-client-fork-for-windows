.bail on
.read crates/sc-core/sql/001_catalog_cache.sql
CREATE TEMP TABLE assertions (ok INTEGER NOT NULL CHECK (ok = 1));

INSERT INTO assertions SELECT user_version = 1 FROM pragma_user_version;
INSERT INTO catalog_cache(kind, entity_id, payload, last_used) VALUES
    ('track', 'fixture-a', '{"id":"fixture-a"}', 1),
    ('track', 'fixture-b', '{"id":"fixture-b"}', 2),
    ('track', 'fixture-c', '{"id":"fixture-c"}', 3);

-- Simulate a cache hit making the oldest entry the most recent.
UPDATE catalog_cache SET last_used = 4 WHERE kind = 'track' AND entity_id = 'fixture-a';
.parameter init
.parameter set :byte_budget 36
.read crates/sc-core/sql/trim_catalog_cache.sql
INSERT INTO assertions SELECT count(*) = 2 AND sum(payload_bytes) = 36 FROM catalog_cache;
INSERT INTO assertions SELECT count(*) = 0 FROM catalog_cache WHERE entity_id = 'fixture-b';

INSERT INTO catalog_cache(kind, entity_id, payload, last_used)
    VALUES ('user', 'fixture-u', '{"name":"Эхо"}', 5);
INSERT INTO assertions SELECT payload_bytes = 17 FROM catalog_cache WHERE entity_id = 'fixture-u';
INSERT OR IGNORE INTO catalog_cache(kind, entity_id, payload, last_used)
    VALUES ('playlist', 'fixture-invalid', '[]', 6);
INSERT INTO assertions SELECT count(*) = 3 FROM catalog_cache;

.parameter set :byte_budget -1
.read crates/sc-core/sql/trim_catalog_cache.sql
INSERT INTO assertions SELECT count(*) = 3 FROM catalog_cache;

.parameter set :byte_budget 0
.read crates/sc-core/sql/trim_catalog_cache.sql
INSERT INTO assertions SELECT count(*) = 0 FROM catalog_cache;

SELECT 'SQLite cache: migration, LRU, byte accounting and budget checks passed';
