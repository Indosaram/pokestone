-- Pokestone Expansion Schema (003_expansions.sql)
-- Adds Daily Seed Battle Tower & Shiny Forge columns, Monthly Ranked Seasons & rewards,
-- Unlockable Cosmetics (Titles & Card Backs), and 30-Card Draft Arena runs.

ALTER TABLE accounts ADD COLUMN equipped_title TEXT NOT NULL DEFAULT '';
ALTER TABLE accounts ADD COLUMN equipped_card_back TEXT NOT NULL DEFAULT 'classic';
ALTER TABLE accounts ADD COLUMN ranked_season_id TEXT NOT NULL DEFAULT '';

ALTER TABLE tower_runs ADD COLUMN run_kind TEXT NOT NULL DEFAULT 'standard';
ALTER TABLE tower_runs ADD COLUMN daily_key TEXT;
ALTER TABLE tower_runs ADD COLUMN shiny_indices_json TEXT NOT NULL DEFAULT '[]';

CREATE INDEX IF NOT EXISTS idx_tower_runs_daily_leaderboard
    ON tower_runs(run_kind, daily_key, highest_floor_cleared DESC, wins DESC, updated_at ASC);

CREATE TABLE IF NOT EXISTS ranked_season_history (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    season_id TEXT NOT NULL,
    final_rp INTEGER NOT NULL,
    peak_rp INTEGER NOT NULL,
    final_tier_id TEXT NOT NULL,
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    reward_claimed INTEGER NOT NULL DEFAULT 0,
    archived_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, season_id)
);

CREATE TABLE IF NOT EXISTS account_cosmetics (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    item_id TEXT NOT NULL,
    unlocked_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, kind, item_id)
);

CREATE TABLE IF NOT EXISTS arena_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    status TEXT NOT NULL,
    draft_step INTEGER NOT NULL DEFAULT 0,
    choices_json TEXT NOT NULL DEFAULT '[]',
    deck_json TEXT NOT NULL DEFAULT '[]',
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    seed INTEGER NOT NULL,
    reward_gold INTEGER NOT NULL DEFAULT 0,
    reward_dust INTEGER NOT NULL DEFAULT 0,
    reward_class_packs INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_arena_runs_account_status
    ON arena_runs(account_id, status, updated_at DESC);
