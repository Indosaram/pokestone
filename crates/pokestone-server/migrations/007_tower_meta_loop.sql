-- Pokestone Tower Meta-Progression Loop Schema (007_tower_meta_loop.sql)
-- Adds permanent per-species `card_mastery` (Candy, starter cost reductions,
-- Tower passive unlocks, Tower Ribbons & clear counts) and Battle Tower starter/luck/reroll columns.

ALTER TABLE tower_runs ADD COLUMN starters_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tower_runs ADD COLUMN luck_score INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tower_runs ADD COLUMN rerolls_remaining INTEGER NOT NULL DEFAULT 1;

CREATE TABLE IF NOT EXISTS card_mastery (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    card_id TEXT NOT NULL,
    candy INTEGER NOT NULL DEFAULT 0 CHECK (candy >= 0),
    cost_reductions INTEGER NOT NULL DEFAULT 0 CHECK (cost_reductions >= 0 AND cost_reductions <= 2),
    passive_unlocked INTEGER NOT NULL DEFAULT 0,
    tower_ribbon INTEGER NOT NULL DEFAULT 0,
    tower_clears INTEGER NOT NULL DEFAULT 0 CHECK (tower_clears >= 0),
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, card_id)
);

CREATE INDEX IF NOT EXISTS idx_card_mastery_account
    ON card_mastery(account_id, tower_ribbon DESC, candy DESC);
