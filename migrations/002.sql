CREATE TABLE IF NOT EXISTS leanhop_members(
  token_hash TEXT PRIMARY KEY, team TEXT NOT NULL, member TEXT NOT NULL,
  active BOOLEAN NOT NULL DEFAULT false, UNIQUE(team, member)
);
CREATE TABLE IF NOT EXISTS leanhop_shares(
  team TEXT NOT NULL, member TEXT NOT NULL, work TEXT NOT NULL,
  summary JSONB NOT NULL, PRIMARY KEY(team, work),
  FOREIGN KEY(team,member) REFERENCES leanhop_members(team,member) ON DELETE CASCADE
);
