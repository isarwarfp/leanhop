CREATE TABLE IF NOT EXISTS leanhop_events (
  ordinal BIGSERIAL PRIMARY KEY,
  task TEXT NOT NULL, event_id TEXT NOT NULL,
  source TEXT NOT NULL, stream TEXT NOT NULL, seq BIGINT NOT NULL,
  record JSONB NOT NULL, sealed BYTEA,
  UNIQUE (task, event_id), UNIQUE (task, source, stream, seq)
);
CREATE INDEX IF NOT EXISTS leanhop_task_order ON leanhop_events(task, ordinal);
CREATE TABLE IF NOT EXISTS leanhop_deleted (
 task TEXT PRIMARY KEY, deleted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
-- Competing CLI starts or editors must not silently replace the task baseline.
CREATE UNIQUE INDEX IF NOT EXISTS leanhop_one_start
  ON leanhop_events(task) WHERE record->>'kind'='task.started';
CREATE UNIQUE INDEX IF NOT EXISTS leanhop_requirement_revision
  ON leanhop_events(task, (record->'data'->>'revision'))
  WHERE record->>'kind'='requirement.recorded';
