WITH exposure AS (
    SELECT interval_id, count(DISTINCT request_id) AS requests, u64_sum(duration_ns) AS attributed_ns
    FROM request_stage_span WHERE interval_id IS NOT NULL GROUP BY interval_id
)
SELECT i.id AS interval_id, i.stage, i.entity_kind, i.entity_id,
       i.duration_ns AS wall_ns, CASE WHEN i.boundary IS NULL THEN i.bytes END AS bytes,
       e.requests AS attributed_requests, e.attributed_ns, i.boundary
FROM stage_interval i LEFT JOIN exposure e ON e.interval_id=i.id
WHERE i.stage <> 'request'
ORDER BY i.duration_ns DESC, i.id
