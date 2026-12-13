-- Never fetch the sealed column, prompt records, patch keys or chat content.
WITH candidates AS (
    SELECT task FROM leanhop_events s
     WHERE task <> $1 AND record->>'kind' = 'task.started'
       AND record->'data'->>'repo' = $2 AND COALESCE(record->'data'->>'category',record->'data'->'classification'->>'category') = $3
       AND EXISTS (SELECT 1 FROM leanhop_events m WHERE m.task=s.task AND m.record->>'kind'='pr.merged')
     ORDER BY COALESCE(record->>'at',record->>'received')::timestamptz DESC, task
     LIMIT 50
)
SELECT record FROM leanhop_events
 WHERE (task=$1 OR task IN (SELECT task FROM candidates))
   AND record->>'kind' IN ('task.started','task.classified','pr.merged','review.recorded',
                           'check.finished','suggestion.decided','suggestion.applied')
 LIMIT 10001
