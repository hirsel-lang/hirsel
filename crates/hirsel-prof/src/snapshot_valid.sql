WITH coverage AS (
    SELECT count(*) FILTER (WHERE sequence >= 0) AS detailed,
           count(*) FILTER (WHERE pooled) AS pools,
           coalesce(sum(attempted),0) AS attempts,
           coalesce(sum(retained),0) AS retained,
           coalesce(sum(dropped),0) AS dropped,
           coalesce(sum(omitted),0) AS omitted,
           coalesce(sum(evicted),0) AS evicted,
           min(retained_first_ns) AS first_ns,
           max(retained_last_ns) AS last_ns
    FROM worker_coverage
)
SELECT coalesce(
    (SELECT value FROM run_meta WHERE key='runtime_trace_complete') = 1
    AND (SELECT value FROM run_meta WHERE key='snapshot_trigger') IN ('manual','threshold','exit')
    AND (SELECT value FROM run_meta WHERE key='runtime_workers_expected') =
        (SELECT value FROM run_meta WHERE key='runtime_workers_observed')
    AND (SELECT value FROM run_meta WHERE key='runtime_workers_observed') =
        detailed + (SELECT value FROM run_meta WHERE key='runtime_workers_pooled')
    AND (SELECT value FROM run_meta WHERE key='runtime_workers_observed') =
        (SELECT value FROM run_meta WHERE key='runtime_workers_active') +
        (SELECT value FROM run_meta WHERE key='runtime_workers_retired')
    AND pools = ((SELECT value FROM run_meta WHERE key='runtime_workers_pooled') > 0)
    AND attempts = (SELECT value FROM run_meta WHERE key='runtime_events_attempted')
    AND retained = (SELECT value FROM run_meta WHERE key='runtime_events_retained')
    AND evicted = (SELECT value FROM run_meta WHERE key='runtime_events_evicted')
    AND dropped = (SELECT value FROM run_meta WHERE key='runtime_events_dropped')
    AND omitted = (SELECT value FROM run_meta WHERE key='runtime_events_omitted')
    AND dropped + omitted = (SELECT value FROM run_meta WHERE key='runtime_events_lost')
    AND first_ns IS (SELECT value FROM run_meta WHERE key='retained_first_ns')
    AND last_ns IS (SELECT value FROM run_meta WHERE key='retained_last_ns')
    AND NOT EXISTS (
        SELECT 1 FROM worker_coverage w
        WHERE w.unlocated <> 0 OR w.evicted <> (
            SELECT coalesce(sum(g.count),0) FROM runtime_gap g
            WHERE g.sequence=w.sequence AND g.tid=w.tid AND g.cause='evicted'
        )
    )
    AND NOT EXISTS (
        SELECT 1 FROM runtime_gap g LEFT JOIN runtime_loss_footer f
          ON f.sequence=g.sequence AND f.tid=g.tid
        WHERE f.sequence IS NULL OR g.last_ns > f.observed_ns
    ), 0)
FROM coverage
