INSERT INTO leanhop_shares (team, member, work, summary)
VALUES ($1, $2, $3, $4)
ON CONFLICT (team, work) DO UPDATE
    SET summary = EXCLUDED.summary
    WHERE leanhop_shares.member = EXCLUDED.member
