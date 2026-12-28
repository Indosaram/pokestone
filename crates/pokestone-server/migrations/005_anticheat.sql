-- Pokestone Anti-Cheat & Telemetry Schema (005_anticheat.sql)
-- Adds account trust/risk tracking, deterministic match replays for AI agreement auditing,
-- behavioral anti-cheat signals, daily economy caps, and match audit logs for win-trading detection.

CREATE TABLE IF NOT EXISTS account_trust (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    trust_state TEXT NOT NULL DEFAULT 'clean',
    risk_score INTEGER NOT NULL DEFAULT 0,
    ai_zscore_x100 INTEGER NOT NULL DEFAULT 0,
    flagged_reason TEXT NOT NULL DEFAULT '',
    last_ip_hash TEXT NOT NULL DEFAULT '',
    last_subnet_hash TEXT NOT NULL DEFAULT '',
    last_analyzed_at INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_account_trust_state
    ON account_trust(trust_state, risk_score DESC);

CREATE TABLE IF NOT EXISTS match_replays (
    match_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    seed INTEGER NOT NULL,
    p1_account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    p2_account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    p1_class TEXT NOT NULL,
    p2_class TEXT NOT NULL,
    p1_deck_json TEXT NOT NULL,
    p2_deck_json TEXT NOT NULL,
    modifiers_json TEXT NOT NULL DEFAULT '{}',
    actions_json TEXT NOT NULL DEFAULT '[]',
    analyzed INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_match_replays_p1
    ON match_replays(p1_account_id, analyzed, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_match_replays_p2
    ON match_replays(p2_account_id, analyzed, created_at DESC);

CREATE TABLE IF NOT EXISTS anticheat_signals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    match_id TEXT,
    signal_type TEXT NOT NULL,
    severity INTEGER NOT NULL DEFAULT 0,
    detail_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_anticheat_signals_account
    ON anticheat_signals(account_id, created_at DESC);

CREATE TABLE IF NOT EXISTS daily_economy_usage (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    day_key TEXT NOT NULL,
    match_gold_earned INTEGER NOT NULL DEFAULT 0,
    match_dust_earned INTEGER NOT NULL DEFAULT 0,
    daily_quests_completed INTEGER NOT NULL DEFAULT 0,
    arena_runs_rewarded INTEGER NOT NULL DEFAULT 0,
    quest_rerolls_used INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, day_key)
);

CREATE TABLE IF NOT EXISTS match_audit (
    match_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    p1_account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    p2_account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    winner_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    end_reason TEXT NOT NULL DEFAULT 'normal',
    turns INTEGER NOT NULL DEFAULT 0,
    duration_secs INTEGER NOT NULL DEFAULT 0,
    p1_ip_hash TEXT NOT NULL DEFAULT '',
    p2_ip_hash TEXT NOT NULL DEFAULT '',
    p1_subnet_hash TEXT NOT NULL DEFAULT '',
    p2_subnet_hash TEXT NOT NULL DEFAULT '',
    p1_actions INTEGER NOT NULL DEFAULT 0,
    p2_actions INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_match_audit_p1
    ON match_audit(p1_account_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_match_audit_p2
    ON match_audit(p2_account_id, created_at DESC);
