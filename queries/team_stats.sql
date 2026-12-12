SELECT jsonb_build_object(
    'category', summary->>'category',
    'members', count(DISTINCT member),
    'tasks', count(*),
    'merged', count(*) FILTER (WHERE summary->>'merged' = 'true'),
    'mean_hops', round(avg((summary->>'hops')::numeric), 1),
    'median_tokens', percentile_cont(0.5) WITHIN GROUP (ORDER BY (summary->>'tokens')::float),
    'measured', count(summary->>'tokens'),
    'checks', sum((summary->>'checks')::numeric),
    'passed', sum((summary->>'passed')::numeric)
)
FROM leanhop_shares
WHERE team = $1
GROUP BY summary->>'category'
HAVING count(DISTINCT member) >= $2
ORDER BY summary->>'category'
