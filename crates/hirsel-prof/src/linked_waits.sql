WITH RECURSIVE
requests AS (
    SELECT id, entity_id, start_ns, end_ns, boundary,
           count(*) OVER (PARTITION BY entity_id) AS uses
    FROM stage_interval WHERE stage = 'request' AND entity_kind = 'request'
),
related(root, kind, entity) AS (
    SELECT id, 'request', entity_id FROM requests
    UNION
    SELECT r.id, l.member_kind, l.member_id
    FROM requests r JOIN entity_link l
      ON l.container_kind = 'request' AND l.container_id = r.entity_id
    UNION
    SELECT x.root, l.container_kind, l.container_id
    FROM related x JOIN entity_link l
      ON l.member_kind = x.kind AND l.member_id = x.entity
    WHERE l.container_kind <> 'request'
),
linked AS (
    SELECT x.root, i.id, i.stage, i.start_ns, i.end_ns, i.boundary
    FROM related x JOIN stage_interval i
      ON i.entity_kind = x.kind AND i.entity_id = x.entity
    WHERE i.stage <> 'request'
),
evidence AS (
    SELECT r.*,
           CASE WHEN r.boundary IS NOT NULL THEN r.boundary
                WHEN r.uses > 1 THEN 'reused_request_id'
                WHEN coalesce((SELECT value FROM run_meta WHERE key='runtime_trace_complete'), 0) <> 1
                  OR (SELECT value FROM run_meta WHERE key='runtime_workers_expected') IS NULL
                  OR EXISTS (SELECT 1 FROM loss_ledger WHERE source IN ('stream','footer'))
                    THEN 'unknown_coverage'
                WHEN EXISTS (SELECT 1 FROM linked l WHERE l.root=r.id AND l.boundary IS NOT NULL)
                    THEN 'incomplete_dependency'
                WHEN EXISTS (SELECT 1 FROM runtime_gap g
                             WHERE g.category IN ('joins','unknown') AND g.first_ns <= r.end_ns)
                    THEN 'possible_missing_link'
                ELSE 'observed' END AS status
    FROM requests r
),
waits AS (
    SELECT r.id AS root, r.entity_id AS request_id, r.status, l.id AS interval_id,
           l.stage, l.boundary, l.end_ns,
           CASE WHEN l.id IS NOT NULL AND r.boundary IS NULL AND l.boundary IS NULL AND r.uses = 1
                THEN u64_elapsed(min(r.end_ns,l.end_ns), max(r.start_ns,l.start_ns)) END AS overlap_ns,
           max(l.end_ns) OVER (PARTITION BY r.id, l.stage) AS last_ns
    FROM evidence r LEFT JOIN linked l
      ON l.root=r.id AND l.stage IN ('head_queue','seal_wait','cut_wait','release_wait')
     AND (l.start_ns IS NULL OR r.end_ns IS NULL OR l.start_ns < r.end_ns)
     AND (l.end_ns IS NULL OR r.start_ns IS NULL OR l.end_ns > r.start_ns)
)
SELECT request_id, status, interval_id, stage, boundary, overlap_ns,
       CASE WHEN status='observed' AND end_ns IS NOT NULL THEN u64_elapsed(last_ns,end_ns) END AS slack_ns,
       CASE WHEN status='observed' AND end_ns IS NOT NULL
            THEN count(*) FILTER (WHERE end_ns=last_ns) OVER (PARTITION BY root,stage) END AS latest_count
FROM waits ORDER BY request_id, root, stage, end_ns, interval_id
