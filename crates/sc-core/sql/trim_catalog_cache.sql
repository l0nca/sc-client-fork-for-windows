-- Keep the most recent prefix that fits an integer payload-byte budget.
WITH recency AS (
    SELECT kind, entity_id,
        SUM(payload_bytes) OVER (
            ORDER BY last_used DESC, kind, entity_id
            ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW
        ) AS used_bytes
    FROM catalog_cache
)
DELETE FROM catalog_cache
WHERE typeof(:byte_budget) = 'integer'
  AND :byte_budget >= 0
  AND (kind, entity_id) IN (
      SELECT kind, entity_id FROM recency WHERE used_bytes > :byte_budget
  );
