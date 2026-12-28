-- Pokestone Meta Progression Schema (002_meta_progression.sql)
-- Adds Pocket Dust crafting currency, Class Pack tickets, Pokédex milestones,
-- Pokemon League (8 Gyms + Champion + Hall of Fame), Roguelike Battle Tower runs
-- (with Endless Floor 8+ support), and PvP Ranked tiers/leaderboard columns.

ALTER TABLE accounts ADD COLUMN dust INTEGER NOT NULL DEFAULT 0 CHECK (dust >= 0);
ALTER TABLE accounts ADD COLUMN ranked_rp INTEGER NOT NULL DEFAULT 1000 CHECK (ranked_rp >= 0);
ALTER TABLE accounts ADD COLUMN ranked_peak_rp INTEGER NOT NULL DEFAULT 1000 CHECK (ranked_peak_rp >= 0);
ALTER TABLE accounts ADD COLUMN ranked_wins INTEGER NOT NULL DEFAULT 0 CHECK (ranked_wins >= 0);
ALTER TABLE accounts ADD COLUMN ranked_losses INTEGER NOT NULL DEFAULT 0 CHECK (ranked_losses >= 0);
ALTER TABLE accounts ADD COLUMN ranked_win_streak INTEGER NOT NULL DEFAULT 0 CHECK (ranked_win_streak >= 0);
ALTER TABLE accounts ADD COLUMN last_quest_reroll_at INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS account_class_packs (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    count INTEGER NOT NULL DEFAULT 0 CHECK (count >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, hero_class)
);

CREATE TABLE IF NOT EXISTS pokedex_claims (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    milestone_id TEXT NOT NULL,
    claimed_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, milestone_id)
);

CREATE TABLE IF NOT EXISTS league_progress (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    boss_id TEXT NOT NULL,
    difficulty TEXT NOT NULL,
    clear_count INTEGER NOT NULL DEFAULT 0 CHECK (clear_count >= 0),
    first_cleared_at INTEGER NOT NULL,
    last_cleared_at INTEGER NOT NULL,
    best_turns INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, boss_id, difficulty)
);

CREATE INDEX IF NOT EXISTS idx_league_progress_account
    ON league_progress(account_id, difficulty);

CREATE TABLE IF NOT EXISTS league_hall_of_fame (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    difficulty TEXT NOT NULL,
    hero_class TEXT NOT NULL,
    deck_name TEXT NOT NULL,
    deck_cards_json TEXT NOT NULL,
    turns INTEGER NOT NULL,
    cleared_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_league_hof_account
    ON league_hall_of_fame(account_id, cleared_at DESC);

CREATE TABLE IF NOT EXISTS tower_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    status TEXT NOT NULL,
    floor INTEGER NOT NULL DEFAULT 1 CHECK (floor >= 1),
    highest_floor_cleared INTEGER NOT NULL DEFAULT 0 CHECK (highest_floor_cleared >= 0),
    endless_mode INTEGER NOT NULL DEFAULT 0,
    deck_json TEXT NOT NULL,
    relics_json TEXT NOT NULL,
    pending_draft_json TEXT,
    wins INTEGER NOT NULL DEFAULT 0,
    seed INTEGER NOT NULL,
    reward_gold INTEGER NOT NULL DEFAULT 0,
    reward_dust INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_tower_runs_account_status
    ON tower_runs(account_id, status, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_tower_runs_leaderboard
    ON tower_runs(highest_floor_cleared DESC, wins DESC, updated_at DESC);

CREATE TABLE IF NOT EXISTS ranked_tier_claims (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    tier_id TEXT NOT NULL,
    claimed_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, tier_id)
);

CREATE TABLE IF NOT EXISTS challenge_quests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_type TEXT NOT NULL,
    target_count INTEGER NOT NULL CHECK (target_count > 0),
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold INTEGER NOT NULL DEFAULT 80 CHECK (reward_gold >= 0),
    reward_dust INTEGER NOT NULL DEFAULT 40 CHECK (reward_dust >= 0),
    completed INTEGER NOT NULL DEFAULT 0,
    claimed INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_challenge_quests_account
    ON challenge_quests(account_id, claimed);
