INSERT INTO leanhop_events (task, event_id, source, stream, seq, record, sealed)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT DO NOTHING
