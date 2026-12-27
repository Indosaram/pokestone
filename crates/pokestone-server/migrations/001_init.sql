-- Pokestone Server Initial Schema (001_init.sql)
-- Configured for SQLite WAL mode with foreign keys enabled.

CREATE TABLE IF NOT EXISTS accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    public_id TEXT NOT NULL UNIQUE,
    nickname TEXT NOT NULL,
    starter_class TEXT NOT NULL,
    salt TEXT NOT NULL,
    secret_hash TEXT NOT NULL,
    gold INTEGER NOT NULL DEFAULT 0 CHECK (gold >= 0),
    welcome_packs_remaining INTEGER NOT NULL DEFAULT 8 CHECK (welcome_packs_remaining >= 0),
    pity_counter INTEGER NOT NULL DEFAULT 0 CHECK (pity_counter >= 0),
    created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_accounts_public_id ON accounts(public_id);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_account_id ON sessions(account_id);
CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions(expires_at);

CREATE TABLE IF NOT EXISTS collection (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    card_id TEXT NOT NULL,
    normal_count INTEGER NOT NULL DEFAULT 0 CHECK (normal_count >= 0),
    golden_count INTEGER NOT NULL DEFAULT 0 CHECK (golden_count >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, card_id)
);

CREATE TABLE IF NOT EXISTS decks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    hero_class TEXT NOT NULL,
    cards_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_decks_account_id ON decks(account_id);

CREATE TABLE IF NOT EXISTS pack_openings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    idempotency_key TEXT NOT NULL,
    pack_type TEXT NOT NULL,
    gold_spent INTEGER NOT NULL DEFAULT 0 CHECK (gold_spent >= 0),
    gold_refunded INTEGER NOT NULL DEFAULT 0 CHECK (gold_refunded >= 0),
    cards_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (account_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS idx_pack_openings_account_id ON pack_openings(account_id);

CREATE TABLE IF NOT EXISTS matches (
    id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    player1_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    player2_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    winner_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    turns INTEGER NOT NULL DEFAULT 0,
    duration_secs INTEGER NOT NULL DEFAULT 0,
    battlefield TEXT NOT NULL DEFAULT 'random',
    status TEXT NOT NULL DEFAULT 'in_progress',
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_matches_player1_id ON matches(player1_id);
CREATE INDEX IF NOT EXISTS idx_matches_player2_id ON matches(player2_id);

CREATE TABLE IF NOT EXISTS quests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_type TEXT NOT NULL,
    target_count INTEGER NOT NULL CHECK (target_count > 0),
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold INTEGER NOT NULL DEFAULT 100 CHECK (reward_gold >= 0),
    completed INTEGER NOT NULL DEFAULT 0,
    claimed INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_quests_account_id ON quests(account_id);

CREATE TABLE IF NOT EXISTS match_reward_settlements (
    match_id TEXT NOT NULL,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    mode TEXT NOT NULL,
    won INTEGER NOT NULL,
    turns_played INTEGER NOT NULL,
    duration_secs INTEGER NOT NULL,
    eligible INTEGER NOT NULL,
    match_gold INTEGER NOT NULL DEFAULT 0,
    quest_gold INTEGER NOT NULL DEFAULT 0,
    total_gold_awarded INTEGER NOT NULL DEFAULT 0,
    new_gold_balance INTEGER NOT NULL DEFAULT 0,
    settlement_json TEXT NOT NULL,
    settled_at INTEGER NOT NULL,
    PRIMARY KEY (match_id, account_id)
);

CREATE INDEX IF NOT EXISTS idx_match_reward_settlements_account_id
    ON match_reward_settlements(account_id);

