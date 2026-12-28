-- Pokestone Server PostgreSQL Schema (001_init.sql)
-- Equivalent to SQLite migrations 001_init + 002_meta_progression + 003_expansions.
-- Uses BIGINT/BIGSERIAL throughout so integer types align cleanly with Rust i64.

CREATE TABLE IF NOT EXISTS accounts (
    id BIGSERIAL PRIMARY KEY,
    public_id TEXT NOT NULL UNIQUE,
    nickname TEXT NOT NULL,
    starter_class TEXT NOT NULL,
    salt TEXT NOT NULL,
    secret_hash TEXT NOT NULL,
    gold BIGINT NOT NULL DEFAULT 0 CHECK (gold >= 0),
    welcome_packs_remaining BIGINT NOT NULL DEFAULT 8 CHECK (welcome_packs_remaining >= 0),
    pity_counter BIGINT NOT NULL DEFAULT 0 CHECK (pity_counter >= 0),
    created_at BIGINT NOT NULL,
    dust BIGINT NOT NULL DEFAULT 0 CHECK (dust >= 0),
    ranked_rp BIGINT NOT NULL DEFAULT 1000 CHECK (ranked_rp >= 0),
    ranked_peak_rp BIGINT NOT NULL DEFAULT 1000 CHECK (ranked_peak_rp >= 0),
    ranked_wins BIGINT NOT NULL DEFAULT 0 CHECK (ranked_wins >= 0),
    ranked_losses BIGINT NOT NULL DEFAULT 0 CHECK (ranked_losses >= 0),
    ranked_win_streak BIGINT NOT NULL DEFAULT 0 CHECK (ranked_win_streak >= 0),
    last_quest_reroll_at BIGINT NOT NULL DEFAULT 0,
    equipped_title TEXT NOT NULL DEFAULT '',
    equipped_card_back TEXT NOT NULL DEFAULT 'classic',
    ranked_season_id TEXT NOT NULL DEFAULT '',
    equipped_partner_dex_id BIGINT NOT NULL DEFAULT 0,
    equipped_partner_shiny BIGINT NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_accounts_public_id ON accounts(public_id);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    expires_at BIGINT NOT NULL,
    created_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_account_id ON sessions(account_id);
CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions(expires_at);

CREATE TABLE IF NOT EXISTS collection (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    card_id TEXT NOT NULL,
    normal_count BIGINT NOT NULL DEFAULT 0 CHECK (normal_count >= 0),
    golden_count BIGINT NOT NULL DEFAULT 0 CHECK (golden_count >= 0),
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, card_id)
);

CREATE TABLE IF NOT EXISTS decks (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    hero_class TEXT NOT NULL,
    cards_json TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_decks_account_id ON decks(account_id);

CREATE TABLE IF NOT EXISTS pack_openings (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    idempotency_key TEXT NOT NULL,
    pack_type TEXT NOT NULL,
    gold_spent BIGINT NOT NULL DEFAULT 0 CHECK (gold_spent >= 0),
    gold_refunded BIGINT NOT NULL DEFAULT 0 CHECK (gold_refunded >= 0),
    cards_json TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    UNIQUE (account_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS idx_pack_openings_account_id ON pack_openings(account_id);

CREATE TABLE IF NOT EXISTS matches (
    id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    player1_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    player2_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    winner_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    turns BIGINT NOT NULL DEFAULT 0,
    duration_secs BIGINT NOT NULL DEFAULT 0,
    battlefield TEXT NOT NULL DEFAULT 'random',
    status TEXT NOT NULL DEFAULT 'in_progress',
    created_at BIGINT NOT NULL,
    finished_at BIGINT
);

CREATE INDEX IF NOT EXISTS idx_matches_player1_id ON matches(player1_id);
CREATE INDEX IF NOT EXISTS idx_matches_player2_id ON matches(player2_id);

CREATE TABLE IF NOT EXISTS quests (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_type TEXT NOT NULL,
    target_count BIGINT NOT NULL CHECK (target_count > 0),
    progress BIGINT NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold BIGINT NOT NULL DEFAULT 100 CHECK (reward_gold >= 0),
    completed BIGINT NOT NULL DEFAULT 0,
    claimed BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_quests_account_id ON quests(account_id);

CREATE TABLE IF NOT EXISTS match_reward_settlements (
    match_id TEXT NOT NULL,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    mode TEXT NOT NULL,
    won BIGINT NOT NULL,
    turns_played BIGINT NOT NULL,
    duration_secs BIGINT NOT NULL,
    eligible BIGINT NOT NULL,
    match_gold BIGINT NOT NULL DEFAULT 0,
    quest_gold BIGINT NOT NULL DEFAULT 0,
    total_gold_awarded BIGINT NOT NULL DEFAULT 0,
    new_gold_balance BIGINT NOT NULL DEFAULT 0,
    settlement_json TEXT NOT NULL,
    settled_at BIGINT NOT NULL,
    PRIMARY KEY (match_id, account_id)
);

CREATE INDEX IF NOT EXISTS idx_match_reward_settlements_account_id
    ON match_reward_settlements(account_id);

CREATE TABLE IF NOT EXISTS account_class_packs (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    count BIGINT NOT NULL DEFAULT 0 CHECK (count >= 0),
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, hero_class)
);

CREATE TABLE IF NOT EXISTS pokedex_claims (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    milestone_id TEXT NOT NULL,
    claimed_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, milestone_id)
);

CREATE TABLE IF NOT EXISTS league_progress (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    boss_id TEXT NOT NULL,
    difficulty TEXT NOT NULL,
    clear_count BIGINT NOT NULL DEFAULT 0 CHECK (clear_count >= 0),
    first_cleared_at BIGINT NOT NULL,
    last_cleared_at BIGINT NOT NULL,
    best_turns BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, boss_id, difficulty)
);

CREATE INDEX IF NOT EXISTS idx_league_progress_account
    ON league_progress(account_id, difficulty);

CREATE TABLE IF NOT EXISTS league_hall_of_fame (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    difficulty TEXT NOT NULL,
    hero_class TEXT NOT NULL,
    deck_name TEXT NOT NULL,
    deck_cards_json TEXT NOT NULL,
    turns BIGINT NOT NULL,
    cleared_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_league_hof_account
    ON league_hall_of_fame(account_id, cleared_at DESC);

CREATE TABLE IF NOT EXISTS tower_runs (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    status TEXT NOT NULL,
    floor BIGINT NOT NULL DEFAULT 1 CHECK (floor >= 1),
    highest_floor_cleared BIGINT NOT NULL DEFAULT 0 CHECK (highest_floor_cleared >= 0),
    endless_mode BIGINT NOT NULL DEFAULT 0,
    deck_json TEXT NOT NULL,
    relics_json TEXT NOT NULL,
    pending_draft_json TEXT,
    wins BIGINT NOT NULL DEFAULT 0,
    seed BIGINT NOT NULL,
    reward_gold BIGINT NOT NULL DEFAULT 0,
    reward_dust BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    finished_at BIGINT,
    run_kind TEXT NOT NULL DEFAULT 'standard',
    daily_key TEXT,
    shiny_indices_json TEXT NOT NULL DEFAULT '[]',
    starters_json TEXT NOT NULL DEFAULT '[]',
    luck_score BIGINT NOT NULL DEFAULT 0,
    rerolls_remaining BIGINT NOT NULL DEFAULT 1
);

CREATE INDEX IF NOT EXISTS idx_tower_runs_account_status
    ON tower_runs(account_id, status, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_tower_runs_leaderboard
    ON tower_runs(highest_floor_cleared DESC, wins DESC, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_tower_runs_daily_leaderboard
    ON tower_runs(run_kind, daily_key, highest_floor_cleared DESC, wins DESC, updated_at ASC);

CREATE TABLE IF NOT EXISTS ranked_tier_claims (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    tier_id TEXT NOT NULL,
    claimed_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, tier_id)
);

CREATE TABLE IF NOT EXISTS challenge_quests (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_type TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    target_count BIGINT NOT NULL CHECK (target_count > 0),
    progress BIGINT NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold BIGINT NOT NULL DEFAULT 80 CHECK (reward_gold >= 0),
    reward_dust BIGINT NOT NULL DEFAULT 40 CHECK (reward_dust >= 0),
    completed BIGINT NOT NULL DEFAULT 0,
    claimed BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_challenge_quests_account
    ON challenge_quests(account_id, claimed);

CREATE TABLE IF NOT EXISTS ranked_season_history (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    season_id TEXT NOT NULL,
    final_rp BIGINT NOT NULL,
    peak_rp BIGINT NOT NULL,
    final_tier_id TEXT NOT NULL,
    wins BIGINT NOT NULL DEFAULT 0,
    losses BIGINT NOT NULL DEFAULT 0,
    reward_claimed BIGINT NOT NULL DEFAULT 0,
    archived_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, season_id)
);

CREATE TABLE IF NOT EXISTS account_cosmetics (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    item_id TEXT NOT NULL,
    unlocked_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, kind, item_id)
);

CREATE TABLE IF NOT EXISTS arena_runs (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    hero_class TEXT NOT NULL,
    status TEXT NOT NULL,
    draft_step BIGINT NOT NULL DEFAULT 0,
    choices_json TEXT NOT NULL DEFAULT '[]',
    deck_json TEXT NOT NULL DEFAULT '[]',
    wins BIGINT NOT NULL DEFAULT 0,
    losses BIGINT NOT NULL DEFAULT 0,
    seed BIGINT NOT NULL,
    reward_gold BIGINT NOT NULL DEFAULT 0,
    reward_dust BIGINT NOT NULL DEFAULT 0,
    reward_class_packs BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    finished_at BIGINT
);

CREATE INDEX IF NOT EXISTS idx_arena_runs_account_status
    ON arena_runs(account_id, status, updated_at DESC);

CREATE TABLE IF NOT EXISTS account_trust (
    account_id BIGINT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    trust_state TEXT NOT NULL DEFAULT 'clean',
    risk_score BIGINT NOT NULL DEFAULT 0,
    ai_zscore_x100 BIGINT NOT NULL DEFAULT 0,
    flagged_reason TEXT NOT NULL DEFAULT '',
    last_ip_hash TEXT NOT NULL DEFAULT '',
    last_subnet_hash TEXT NOT NULL DEFAULT '',
    last_analyzed_at BIGINT NOT NULL DEFAULT 0,
    updated_at BIGINT NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_account_trust_state
    ON account_trust(trust_state, risk_score DESC);

CREATE TABLE IF NOT EXISTS match_replays (
    match_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    seed BIGINT NOT NULL,
    p1_account_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    p2_account_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    p1_class TEXT NOT NULL,
    p2_class TEXT NOT NULL,
    p1_deck_json TEXT NOT NULL,
    p2_deck_json TEXT NOT NULL,
    modifiers_json TEXT NOT NULL DEFAULT '{}',
    actions_json TEXT NOT NULL DEFAULT '[]',
    analyzed BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_match_replays_p1
    ON match_replays(p1_account_id, analyzed, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_match_replays_p2
    ON match_replays(p2_account_id, analyzed, created_at DESC);

CREATE TABLE IF NOT EXISTS anticheat_signals (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    match_id TEXT,
    signal_type TEXT NOT NULL,
    severity BIGINT NOT NULL DEFAULT 0,
    detail_json TEXT NOT NULL DEFAULT '{}',
    created_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_anticheat_signals_account
    ON anticheat_signals(account_id, created_at DESC);

CREATE TABLE IF NOT EXISTS daily_economy_usage (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    day_key TEXT NOT NULL,
    match_gold_earned BIGINT NOT NULL DEFAULT 0,
    match_dust_earned BIGINT NOT NULL DEFAULT 0,
    daily_quests_completed BIGINT NOT NULL DEFAULT 0,
    arena_runs_rewarded BIGINT NOT NULL DEFAULT 0,
    quest_rerolls_used BIGINT NOT NULL DEFAULT 0,
    updated_at BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, day_key)
);

CREATE TABLE IF NOT EXISTS match_audit (
    match_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    p1_account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    p2_account_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    winner_id BIGINT REFERENCES accounts(id) ON DELETE SET NULL,
    end_reason TEXT NOT NULL DEFAULT 'normal',
    turns BIGINT NOT NULL DEFAULT 0,
    duration_secs BIGINT NOT NULL DEFAULT 0,
    p1_ip_hash TEXT NOT NULL DEFAULT '',
    p2_ip_hash TEXT NOT NULL DEFAULT '',
    p1_subnet_hash TEXT NOT NULL DEFAULT '',
    p2_subnet_hash TEXT NOT NULL DEFAULT '',
    p1_actions BIGINT NOT NULL DEFAULT 0,
    p2_actions BIGINT NOT NULL DEFAULT 0,
    created_at BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_match_audit_p1
    ON match_audit(p1_account_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_match_audit_p2
    ON match_audit(p2_account_id, created_at DESC);

CREATE TABLE IF NOT EXISTS account_career_stats (
    account_id BIGINT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    matches_played BIGINT NOT NULL DEFAULT 0 CHECK (matches_played >= 0),
    matches_won BIGINT NOT NULL DEFAULT 0 CHECK (matches_won >= 0),
    pvp_matches_played BIGINT NOT NULL DEFAULT 0 CHECK (pvp_matches_played >= 0),
    pvp_matches_won BIGINT NOT NULL DEFAULT 0 CHECK (pvp_matches_won >= 0),
    ranked_matches_played BIGINT NOT NULL DEFAULT 0 CHECK (ranked_matches_played >= 0),
    ranked_matches_won BIGINT NOT NULL DEFAULT 0 CHECK (ranked_matches_won >= 0),
    arena_matches_played BIGINT NOT NULL DEFAULT 0 CHECK (arena_matches_played >= 0),
    evolutions_total BIGINT NOT NULL DEFAULT 0 CHECK (evolutions_total >= 0),
    type_bursts_total BIGINT NOT NULL DEFAULT 0 CHECK (type_bursts_total >= 0),
    super_effective_total BIGINT NOT NULL DEFAULT 0 CHECK (super_effective_total >= 0),
    type_guards_total BIGINT NOT NULL DEFAULT 0 CHECK (type_guards_total >= 0),
    spells_cast_total BIGINT NOT NULL DEFAULT 0 CHECK (spells_cast_total >= 0),
    minions_played_total BIGINT NOT NULL DEFAULT 0 CHECK (minions_played_total >= 0),
    secrets_triggered_total BIGINT NOT NULL DEFAULT 0 CHECK (secrets_triggered_total >= 0),
    weapons_equipped_total BIGINT NOT NULL DEFAULT 0 CHECK (weapons_equipped_total >= 0),
    hero_damage_total BIGINT NOT NULL DEFAULT 0 CHECK (hero_damage_total >= 0),
    healing_done_total BIGINT NOT NULL DEFAULT 0 CHECK (healing_done_total >= 0),
    armor_gained_total BIGINT NOT NULL DEFAULT 0 CHECK (armor_gained_total >= 0),
    hero_powers_used_total BIGINT NOT NULL DEFAULT 0 CHECK (hero_powers_used_total >= 0),
    minions_destroyed_total BIGINT NOT NULL DEFAULT 0 CHECK (minions_destroyed_total >= 0),
    packs_opened_total BIGINT NOT NULL DEFAULT 0 CHECK (packs_opened_total >= 0),
    cards_crafted_total BIGINT NOT NULL DEFAULT 0 CHECK (cards_crafted_total >= 0),
    decks_created_total BIGINT NOT NULL DEFAULT 0 CHECK (decks_created_total >= 0),
    class_wins_json TEXT NOT NULL DEFAULT '{}',
    class_played_json TEXT NOT NULL DEFAULT '{}',
    backfilled BIGINT NOT NULL DEFAULT 0,
    updated_at BIGINT NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS weekly_quests (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    slot_index BIGINT NOT NULL CHECK (slot_index >= 0 AND slot_index < 3),
    quest_type TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    target_count BIGINT NOT NULL CHECK (target_count > 0),
    progress BIGINT NOT NULL DEFAULT 0 CHECK (progress >= 0),
    reward_gold BIGINT NOT NULL DEFAULT 0 CHECK (reward_gold >= 0),
    reward_dust BIGINT NOT NULL DEFAULT 0 CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT,
    completed BIGINT NOT NULL DEFAULT 0,
    claimed BIGINT NOT NULL DEFAULT 0,
    claimed_at BIGINT,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    UNIQUE (account_id, week_key, slot_index)
);

CREATE INDEX IF NOT EXISTS idx_weekly_quests_account_week
    ON weekly_quests(account_id, week_key);

CREATE TABLE IF NOT EXISTS weekly_chest_claims (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    reward_gold BIGINT NOT NULL CHECK (reward_gold >= 0),
    reward_dust BIGINT NOT NULL CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT NOT NULL,
    claimed_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, week_key)
);

CREATE TABLE IF NOT EXISTS story_quest_progress (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    quest_id TEXT NOT NULL,
    progress BIGINT NOT NULL DEFAULT 0 CHECK (progress >= 0),
    target_count BIGINT NOT NULL CHECK (target_count > 0),
    completed BIGINT NOT NULL DEFAULT 0,
    claimed BIGINT NOT NULL DEFAULT 0,
    claimed_at BIGINT,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, quest_id)
);

CREATE INDEX IF NOT EXISTS idx_story_quest_progress_account
    ON story_quest_progress(account_id, claimed);

CREATE TABLE IF NOT EXISTS achievement_claims (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    achievement_id TEXT NOT NULL,
    reward_gold BIGINT NOT NULL DEFAULT 0 CHECK (reward_gold >= 0),
    reward_dust BIGINT NOT NULL DEFAULT 0 CHECK (reward_dust >= 0),
    reward_class_pack_class TEXT,
    reward_cosmetic_id TEXT,
    claimed_at BIGINT NOT NULL,
    PRIMARY KEY (account_id, achievement_id)
);

CREATE TABLE IF NOT EXISTS weekly_economy_usage (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    week_key TEXT NOT NULL,
    weekly_rerolls_used BIGINT NOT NULL DEFAULT 0 CHECK (weekly_rerolls_used >= 0),
    updated_at BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, week_key)
);

CREATE TABLE IF NOT EXISTS card_mastery (
    account_id BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    card_id TEXT NOT NULL,
    candy BIGINT NOT NULL DEFAULT 0 CHECK (candy >= 0),
    cost_reductions BIGINT NOT NULL DEFAULT 0 CHECK (cost_reductions >= 0 AND cost_reductions <= 2),
    passive_unlocked BIGINT NOT NULL DEFAULT 0,
    tower_ribbon BIGINT NOT NULL DEFAULT 0,
    tower_clears BIGINT NOT NULL DEFAULT 0 CHECK (tower_clears >= 0),
    updated_at BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, card_id)
);

CREATE INDEX IF NOT EXISTS idx_card_mastery_account
    ON card_mastery(account_id, tower_ribbon DESC, candy DESC);
