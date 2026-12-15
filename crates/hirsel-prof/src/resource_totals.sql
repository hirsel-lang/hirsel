SELECT 'cpu' AS resource, event AS basis, count(*) AS observations, u64_sum(period) AS cost
FROM cpu_sample GROUP BY event
UNION ALL
SELECT 'allocations', allocation_kind, count(*), u64_sum(observed_count)
FROM mem_alloc_agg GROUP BY allocation_kind
UNION ALL
SELECT 'allocated_bytes', allocation_kind, count(*), u64_sum(observed_bytes)
FROM mem_alloc_agg GROUP BY allocation_kind
UNION ALL
SELECT 'counter', counter, count(*), u64_sum(value)
FROM runtime_counter GROUP BY counter
UNION ALL
SELECT 'wall_ns', stage, count(*), u64_sum(duration_ns)
FROM stage_interval WHERE stage <> 'request' AND boundary IS NULL GROUP BY stage
UNION ALL
SELECT 'attributed_wait_ns', stage, count(*), u64_sum(duration_ns)
FROM request_stage_span WHERE stage IN ('head_queue','seal_wait','cut_wait','release_wait')
GROUP BY stage
ORDER BY resource, basis
