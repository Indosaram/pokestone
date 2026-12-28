-- Pokestone Meta Quest System Expansion Schema (006_quest_system.sql)
-- Adds career stats aggregation, weekly quests & bonus chests, Trainer Journey
-- story chains, permanent achievement claims, weekly reroll tracking, and
-- dynamic quest parameter storage on challenge_quests.

ALTER TABLE challenge_quests ADD COLUMN params_json TEXT NOT NULL DEFAULT '{}';

CREATE TABLE IF NOT EXISTS account_career_stats (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    matches_played INTEGER NOT NULL DEFAULT 0 CHECK (matches_played >= 0),
    matches_won INTEGER NOT NULL DEFAULT 0 CHECK (matches_won >= 0),
    pvp_matches_played INTEGER NOT NULL DEFAULT 0 CHECK (pvp_matches_played >= 0),
    pvp_matches_won INTEGER NOT NULL DEFAULT 0 CHECK (pvp_matches_won >= 0),
    ranked_matches_played INTEGER NOT NULL DEFAULT 0 CHECK (ranked_matches_played >= 0),
    ranked_matches_won INTEGER NOT NULL DEFAULT 0 CHECK (ranked_matches_won >= 0),
    arena_matches_played INTEGER NOT NULL DEFAULT 0 CHECK (arena_matches_played >= 0),
    evolutions_total INTEGER NOT NULL DEFAULT 0 CHECK (evolutions_total >= 0),
    type_bursts_total INTEGER NOT NULL DEFAULT 0 CHECK (type_bursts_total >= 0),
    super_effective_total INTEGER NOT NULL DEFAULT 0 CHECK (super_effective_total >= 0),
    type_guards_total INTEGER NOT NULL DEFAULT 0 CHECK (type_guards_total >= 0),
    spells_cast_total INTEGER NOT NULL DEFAULT 0 CHECK (spells_cast_total >= 0),
    minions_played_total INTEGER NOT NULL DEFAULT 0 CHECK (minions_played_total >= 0),
    secrets_triggered_total INTEGER NOT NULL DEFAULT 0 CHECK (secrets_triggered_total >= 0),
    weapons_equipped_total INTEGER NOT NULL DEFAULT 0 CHECK (weapons_equipped_total >= 0),
    hero_damage_total INTEGER NOT NULL DEFAULT 0 CHECK (hero_damage_total >= 0),
    healing_done_total INTEGER NOT NULL DEFAULT 0 CHECK (healing_done_total >= 0),
    armor_gained_total INTEGER NOT NULL DEFAULT 0 CHECK (armor_gained_total >= 0),
    hero_powers_used_total INTEGER NOT NULL DEFAULT 0 CHECK (hero_powers_used_total >= 0),
    minions_destroyed_total INTEGER NOT NULL DEFAULT 0 CHECK (minions_destroyed_total >= 0),
    packs_opened_total INTEGER NOT NULL DEFAULT 0 CHECK (packs_opened_total >= 0),
    cards_crafted_total INTEGER NOT NULL DEFAULT 0 CHECK (cards_crafted_total >= 0),
    decks_created_total INTEGER NOT NULL DEFAULT 0 CHECK (decks_created_total >= 0),
    class_wins_json TEXT NOT NULL DEFAULT '{}',
    class_played_json TEXT NOT NULL DEFAULT '{}',
    backfilled INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS weekly_quests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    slot_index INTEGER NOT NULL CHECK (slot_index >= 0 AND slot_index < 3),
    quest_type TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    target_count INTEGER NOT NULL CHECK (target_count > 0),
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold INTEGER NOT NULL DEFAULT 0 CHECK (reward_gold >= 0),
    reward_dust INTEGER NOT NULL DEFAULT 0 CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT,
    completed INTEGER NOT NULL DEFAULT 0,
    claimed INTEGER NOT NULL DEFAULT 0,
    claimed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (account_id, week_key, slot_index)
);

CREATE INDEX IF NOT EXISTS idx_weekly_quests_account_week
    ON weekly_quests(account_id, week_key);

CREATE TABLE IF NOT EXISTS weekly_chest_claims (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    reward_gold INTEGER NOT NULL CHECK (reward_gold >= 0),
    reward_dust INTEGER NOT NULL CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT NOT NULL,
    claimed_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, week_key)
);

CREATE TABLE IF NOT EXISTS story_quest_progress (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_id TEXT NOT NULL,
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    target_count INTEGER NOT NULL CHECK (target_count > 0),
    completed INTEGER NOT NULL DEFAULT 0,
    claimed INTEGER NOT NULL DEFAULT 0,
    claimed_at INTEGER,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, quest_id)
);

CREATE INDEX IF NOT EXISTS idx_story_quest_progress_account
    ON story_quest_progress(account_id, claimed);

CREATE TABLE IF NOT EXISTS achievement_claims (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    achievement_id TEXT NOT NULL,
    reward_gold INTEGER NOT NULL DEFAULT 0 CHECK (reward_gold >= 0),
    reward_dust INTEGER NOT NULL DEFAULT 0 CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT,
    reward_cosmetic_id TEXT,
    claimed_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, achievement_id)
);

CREATE TABLE IF NOT EXISTS weekly_economy_usage (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    weekly_rerolls_used INTEGER NOT NULL DEFAULT 0 CHECK (weekly_rerolls_used >= 0),
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, week_key)
);
