WITH cpu AS (
    SELECT count(*) AS total, min(ts_ns) AS lo, max(ts_ns) AS hi,
           count(*) FILTER (WHERE stack_root='truncated') AS truncated
    FROM cpu_sample
), evidence AS (
    SELECT (SELECT value FROM run_meta WHERE key='cpu_status') AS status,
           (SELECT value FROM run_meta WHERE key='cpu_enabled') AS enabled,
           (SELECT value FROM run_meta WHERE key='cpu_requested_hz') AS hz,
           (SELECT value FROM run_meta WHERE key='cpu_samples_evicted') AS evicted,
           (SELECT value FROM run_meta WHERE key='cpu_evicted_through_ns') AS through_ns,
           (SELECT value FROM run_meta WHERE key='cpu_samples_dropped') AS dropped,
           (SELECT value FROM run_meta WHERE key='snapshot_ns') AS cut,
           (SELECT value FROM run_meta WHERE key='start_ns') AS start,
           (SELECT value FROM run_meta WHERE key='fallback_reason') AS reason,
           (SELECT value FROM run_meta WHERE key='recorder_bytes') AS budget,
           (SELECT value FROM run_meta WHERE key='recorder_charged_bytes') AS charged
)
SELECT coalesce(
    total=(SELECT value FROM run_meta WHERE key='samples_total')
    AND truncated=(SELECT value FROM run_meta WHERE key='stacks_truncated')
    AND lo IS (SELECT value FROM run_meta WHERE key='cpu_first_ns')
    AND hi IS (SELECT value FROM run_meta WHERE key='cpu_last_ns')
    AND charged BETWEEN 1 AND budget
    AND (SELECT value FROM run_meta WHERE key='freq_hz')=coalesce(hz,0)*enabled
    AND (SELECT value FROM run_meta WHERE key='primary_event')=CASE enabled WHEN 1 THEN 'cpu-clock' ELSE 'runtime' END
    AND (SELECT value FROM run_meta WHERE key='samples_lost')=coalesce(dropped,0)
    AND CASE WHEN status='disabled' THEN enabled=0 AND total=0 AND hz IS NULL AND evicted IS NULL AND dropped IS NULL
        ELSE hz>0 AND cut BETWEEN start AND (SELECT value FROM run_meta WHERE key='cpu_pin_ns')
        AND (SELECT value FROM run_meta WHERE key='cpu_recorder_bytes')=budget/2
        AND charged>=budget/2 AND dropped>=0 AND evicted>=0 AND (evicted=0)=(through_ns IS NULL)
        AND CASE status
            WHEN 'unavailable' THEN enabled=0 AND reason<>'' AND total=0
            WHEN 'empty' THEN enabled=1 AND total=0 AND dropped=0 AND reason=''
            WHEN 'sampled' THEN enabled=1 AND total>0 AND dropped=0 AND reason=''
            WHEN 'partial' THEN enabled=1 AND (dropped>0 OR reason<>'')
            ELSE 0 END
        END
    AND NOT EXISTS (
        SELECT 1 FROM cpu_sample s LEFT JOIN thread t ON t.id=s.thread_id
        LEFT JOIN callsite c ON c.id=s.callsite_id LEFT JOIN frame f ON f.id=c.frame_id
        LEFT JOIN mapping m ON m.id=f.mapping_id
        WHERE t.id IS NULL OR t.end_ns IS NULL OR s.ts_ns NOT BETWEEN t.start_ns AND t.end_ns
           OR f.id IS NULL OR s.ts_ns NOT BETWEEN start AND cut OR s.event<>'cpu-clock'
           OR (f.mapping_id IS NOT NULL AND (m.end_ns IS NULL OR s.ts_ns NOT BETWEEN m.start_ns AND m.end_ns))
    ),0)
FROM cpu,evidence
