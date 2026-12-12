-- Project and category are explicit boundaries. Only merged work contributes.
-- A check that failed more than once counts as one affected task.
WITH eligible AS (
    SELECT task FROM leanhop_events
    WHERE record->>'kind' = 'task.started'
      AND record->'data'->>'repo' = $1
      AND record->'data'->>'category' = $2
), outcomes AS (
    SELECT task,
        bool_or(record->>'kind' = 'check.finished'
            AND record->'data'->>'result' = 'fail') AS failed,
        bool_or((record->>'kind' = 'requirement.recorded'
            AND record->'data'->>'reason' = 'scope_change')
          OR (record->>'kind' = 'prompt.submitted'
            AND record->'data'->>'classification' = 'scope_change')) AS changed
    FROM leanhop_events JOIN eligible USING (task)
    GROUP BY task
    HAVING bool_or(record->>'kind' = 'pr.merged')
       AND NOT bool_or(record->>'kind' = 'task.classified')
)
SELECT count(*), count(*) FILTER (WHERE failed), count(*) FILTER (WHERE changed)
FROM outcomes
