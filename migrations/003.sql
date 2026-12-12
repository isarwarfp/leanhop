-- A caller-supplied ID identifies one invocation within one task. Its receipt
-- and all corresponding events are committed or rolled back together.
CREATE TABLE IF NOT EXISTS leanhop_captures (
  task TEXT NOT NULL,
  capture_id TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  PRIMARY KEY (task, capture_id)
);
