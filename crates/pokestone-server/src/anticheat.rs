//! 5-Layer Anti-Cheat Engine for `pokestone-server`.
//!
//! Combines:
//! - Layer 1/2 policy configuration (`AntiCheatConfig`), privacy-preserving IP/subnet hashing,
//!   and stateless SHA-256 Proof-of-Work challenge helpers for bot-resistant registration.
//! - Layer 3 live server-clock behavioral telemetry (`MatchTelemetryTracker`) cross-checking
//!   state nonces, APM bursts, think-time vs choice complexity, inter-action entropy,
//!   session endurance, and corroborating client input metadata.
//! - Layer 4 deterministic match replay persistence & background AI-agreement analyzer
//!   (`pokestone_core::ai::rank_actions`) computing complex-branch Z-scores and
//!   post-tab-blur Top-1 spike correlations.
//! - Layer 5 win-trading graph detection, rolling 14-day decayed `risk_score`,
//!   `trust_state` transitions (`clean` -> `watch` -> `shadow_restricted` -> `banned`),
//!   and token-gated admin audit endpoints (`/api/admin/anticheat/*`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::ai::rank_actions;
use pokestone_core::{
    CardDatabase, CardFinish, GameAction, GameEngine, GamePhase, MatchModifiers, PlayerId,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::mpsc;

use crate::db::{Db, DbError, DbQuery, OptionalExt};
use crate::db_params;
use crate::decks::parse_hero_class;
use crate::economy::MatchMode;
use crate::tower::today_daily_key;
use crate::ws::protocol::{ActionClientMeta, MatchEndReason};
use crate::AppState;

/// Canonical account trust tiers managed by Layer 5.
pub const TRUST_CLEAN: &str = "clean";
pub const TRUST_WATCH: &str = "watch";
pub const TRUST_SHADOW_RESTRICTED: &str = "shadow_restricted";
pub const TRUST_PENDING_WAVE_BAN: &str = "pending_wave_ban";
pub const TRUST_BANNED: &str = "banned";

/// Risk score thresholds for automatic trust transitions.
pub const RISK_THRESHOLD_WATCH: i64 = 50;
pub const RISK_THRESHOLD_SHADOW: i64 = 120;
pub const RISK_THRESHOLD_WAVE_BAN: i64 = 250;

const SIGNAL_WINDOW_SECS: i64 = 14 * 24 * 60 * 60;
const POW_CHALLENGE_TTL_SECS: i64 = 5 * 60;

/// Tunable 5-layer anti-cheat policy configuration (supports prod & test overrides).
#[derive(Debug, Clone)]
pub struct AntiCheatConfig {
    /// Require the latest server-issued `state_nonce` on `GameAction` (except `Concede`).
    pub require_state_nonce: bool,
    /// Hard burst cap: maximum non-Concede `GameAction`s allowed per 1s per seat (`0` = telemetry only).
    pub max_actions_per_sec: usize,
    /// Maximum incoming WebSocket JSON frames allowed per 2s window per connection.
    pub ws_max_frames_per_2s: usize,
    /// Maximum incoming WebSocket frame/message size in bytes (16KB default).
    pub ws_max_message_bytes: usize,
    /// Maximum concurrent WebSocket connections allowed per account.
    pub max_ws_conns_per_account: usize,
    /// Maximum authenticated REST requests per minute per IP/session on rate-limited API routes (`0` = disabled).
    pub api_max_requests_per_min: usize,
    /// TTL in seconds for in-memory leaderboard cache (`0` = disabled).
    pub leaderboard_cache_ttl_secs: u64,
    /// Telemetry threshold (ms) below which consecutive non-trivial actions are flagged as inhuman speed.
    pub inhuman_interval_ms: u64,
    /// Minimum meaningful gameplay actions (PlayCard/Evolve/Attack/UseHeroPower/ActivateTypeGuard)
    /// required by a player for match rewards to pass anti-farm checks.
    pub min_meaningful_actions_for_reward: u32,
    /// Maximum base match gold earned per account per UTC day.
    pub daily_match_gold_cap: i64,
    /// Maximum repeatable daily quests completed per account per UTC day.
    pub daily_quest_completions_cap: i64,
    /// Maximum challenge quest rerolls allowed per account per UTC day.
    pub daily_quest_reroll_cap: i64,
    /// Maximum weekly quest rerolls allowed per account per ISO week.
    pub weekly_quest_reroll_cap: i64,
    /// Minimum seconds between consecutive challenge quest rerolls.
    pub quest_reroll_cooldown_secs: u64,
    /// Maximum rewarded free Draft Arena runs per account per UTC day.
    pub daily_arena_reward_cap: i64,
    /// Maximum saved decks per account.
    pub max_decks_per_account: i64,
    /// Minimum legitimate completed matches required before entering Ranked PvP queue.
    pub min_matches_for_ranked: i64,
    /// Block Ranked PvP pairing between accounts sharing the same IP or subnet hash.
    pub block_same_ip_ranked: bool,
    /// Cooldown window (secs) preventing Ranked PvP rematches against the same opponent.
    pub recent_opponent_cooldown_secs: i64,
    /// Leading zero bits required for `POST /api/auth/register` PoW challenge (`0` = disabled).
    pub register_pow_bits: u8,
    /// Optional Bearer token enabling `/api/admin/anticheat/*` routes (`None` = routes return 404).
    pub admin_token: Option<String>,
    /// Server-side secret used for stateless PoW signatures and salted IP/subnet hashes.
    pub hmac_secret: [u8; 32],
}

impl Default for AntiCheatConfig {
    fn default() -> Self {
        let mut hmac_secret = [0u8; 32];
        OsRng.fill_bytes(&mut hmac_secret);
        Self {
            require_state_nonce: true,
            max_actions_per_sec: 0,
            ws_max_frames_per_2s: 200,
            ws_max_message_bytes: 16 * 1024,
            max_ws_conns_per_account: 2,
            api_max_requests_per_min: 0,
            leaderboard_cache_ttl_secs: 0,
            inhuman_interval_ms: 150,
            min_meaningful_actions_for_reward: 0,
            daily_match_gold_cap: 600,
            daily_quest_completions_cap: 6,
            daily_quest_reroll_cap: 2,
            weekly_quest_reroll_cap: 2,
            quest_reroll_cooldown_secs: 0,
            daily_arena_reward_cap: 5,
            max_decks_per_account: 27,
            min_matches_for_ranked: 0,
            block_same_ip_ranked: false,
            recent_opponent_cooldown_secs: 0,
            register_pow_bits: 0,
            admin_token: None,
            hmac_secret,
        }
    }
}

impl AntiCheatConfig {
    /// Strict production defaults suitable for live public deployment.
    pub fn production() -> Self {
        Self {
            require_state_nonce: true,
            max_actions_per_sec: 8,
            ws_max_frames_per_2s: 25,
            ws_max_message_bytes: 16 * 1024,
            max_ws_conns_per_account: 2,
            api_max_requests_per_min: 120,
            leaderboard_cache_ttl_secs: 15,
            inhuman_interval_ms: 150,
            min_meaningful_actions_for_reward: 2,
            daily_match_gold_cap: 600,
            daily_quest_completions_cap: 6,
            daily_quest_reroll_cap: 2,
            weekly_quest_reroll_cap: 2,
            quest_reroll_cooldown_secs: 30,
            daily_arena_reward_cap: 5,
            max_decks_per_account: 27,
            min_matches_for_ranked: 3,
            block_same_ip_ranked: true,
            recent_opponent_cooldown_secs: 30 * 60,
            register_pow_bits: 0,
            admin_token: None,
            ..Self::default()
        }
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Computes privacy-preserving salted hashes for both exact IP and coarse subnet (`/24` or `/48`).
pub fn hash_ip_and_subnet(secret: &[u8; 32], ip_raw: &str) -> (String, String) {
    let trimmed = ip_raw.trim();
    let subnet = match trimmed.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            let o = v4.octets();
            format!("v4:{}.{}.{}.0/24", o[0], o[1], o[2])
        }
        Ok(IpAddr::V6(v6)) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                let o = v4.octets();
                format!("v4:{}.{}.{}.0/24", o[0], o[1], o[2])
            } else {
                let s = v6.segments();
                format!("v6:{:x}:{:x}:{:x}::/48", s[0], s[1], s[2])
            }
        }
        Err(_) => format!("raw:{trimmed}"),
    };

    let mut h_ip = Sha256::new();
    h_ip.update(b"pokestone:ip:v1:");
    h_ip.update(secret);
    h_ip.update(trimmed.as_bytes());
    let ip_hash = hex::encode(&h_ip.finalize()[..16]);

    let mut h_sub = Sha256::new();
    h_sub.update(b"pokestone:subnet:v1:");
    h_sub.update(secret);
    h_sub.update(subnet.as_bytes());
    let subnet_hash = hex::encode(&h_sub.finalize()[..16]);

    (ip_hash, subnet_hash)
}

// ============================================================================
// Layer 2: Stateless Registration Proof-of-Work Challenge
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowChallengeResponse {
    pub challenge: String,
    pub difficulty_bits: u8,
    pub expires_at: i64,
}

fn sign_pow_payload(secret: &[u8; 32], payload: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"pokestone:pow:sig:v1:");
    h.update(secret);
    h.update(payload.as_bytes());
    hex::encode(&h.finalize()[..16])
}

/// Generates a stateless signed PoW challenge token (`<expires_at>.<rand_hex>.<sig_hex>`).
pub fn issue_pow_challenge(secret: &[u8; 32], difficulty_bits: u8) -> PowChallengeResponse {
    let now = unix_now_secs();
    let expires_at = now + POW_CHALLENGE_TTL_SECS;
    let mut rand_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut rand_bytes);
    let payload = format!("{expires_at}.{}.{}", difficulty_bits, hex::encode(rand_bytes));
    let sig = sign_pow_payload(secret, &payload);
    PowChallengeResponse {
        challenge: format!("{payload}.{sig}"),
        difficulty_bits,
        expires_at,
    }
}

/// Counts leading zero bits in a 32-byte digest.
pub fn leading_zero_bits(digest: &[u8]) -> u8 {
    let mut count = 0u8;
    for &byte in digest {
        if byte == 0 {
            count = count.saturating_add(8);
        } else {
            count = count.saturating_add(byte.leading_zeros() as u8);
            break;
        }
    }
    count
}

/// Verifies a client-solved registration PoW challenge against signature, expiry, and difficulty.
pub fn verify_pow_solution(
    secret: &[u8; 32],
    required_bits: u8,
    challenge: &str,
    nonce: &str,
) -> bool {
    if required_bits == 0 {
        return true;
    }
    let parts: Vec<&str> = challenge.trim().split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    let Ok(expires_at) = parts[0].parse::<i64>() else {
        return false;
    };
    let Ok(issued_bits) = parts[1].parse::<u8>() else {
        return false;
    };
    if issued_bits < required_bits || unix_now_secs() > expires_at {
        return false;
    }
    let payload = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    let expected_sig = sign_pow_payload(secret, &payload);
    if !bool::from(expected_sig.as_bytes().ct_eq(parts[3].as_bytes())) {
        return false;
    }

    let mut h = Sha256::new();
    h.update(challenge.trim().as_bytes());
    h.update(b":");
    h.update(nonce.trim().as_bytes());
    let digest = h.finalize();
    leading_zero_bits(&digest) >= required_bits
}

/// `GET /api/auth/challenge`: returns an optional registration Proof-of-Work challenge.
pub async fn pow_challenge_handler(State(state): State<AppState>) -> Json<PowChallengeResponse> {
    let bits = state.config.anticheat.register_pow_bits;
    Json(issue_pow_challenge(&state.config.anticheat.hmac_secret, bits))
}

// ============================================================================
// Layer 1: Daily Economy Usage Tracking
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct DailyUsage {
    pub match_gold_earned: i64,
    pub match_dust_earned: i64,
    pub daily_quests_completed: i64,
    pub arena_runs_rewarded: i64,
    pub quest_rerolls_used: i64,
}

pub fn load_daily_usage<C: DbQuery>(
    conn: &C,
    account_id: i64,
    day_key: &str,
) -> Result<DailyUsage, DbError> {
    let row: Option<(i64, i64, i64, i64, i64)> = conn
        .query_row(
            "SELECT match_gold_earned, match_dust_earned, daily_quests_completed,
                    arena_runs_rewarded, quest_rerolls_used
             FROM daily_economy_usage
             WHERE account_id = ?1 AND day_key = ?2;",
            db_params![account_id, day_key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    Ok(match row {
        Some((mg, md, dq, ar, qr)) => DailyUsage {
            match_gold_earned: mg,
            match_dust_earned: md,
            daily_quests_completed: dq,
            arena_runs_rewarded: ar,
            quest_rerolls_used: qr,
        },
        None => DailyUsage::default(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn add_daily_usage<C: DbQuery>(
    conn: &C,
    account_id: i64,
    day_key: &str,
    match_gold_delta: i64,
    match_dust_delta: i64,
    daily_quests_delta: i64,
    arena_runs_delta: i64,
    quest_rerolls_delta: i64,
    now: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO daily_economy_usage (
            account_id, day_key, match_gold_earned, match_dust_earned,
            daily_quests_completed, arena_runs_rewarded, quest_rerolls_used, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(account_id, day_key) DO UPDATE SET
            match_gold_earned = daily_economy_usage.match_gold_earned + excluded.match_gold_earned,
            match_dust_earned = daily_economy_usage.match_dust_earned + excluded.match_dust_earned,
            daily_quests_completed = daily_economy_usage.daily_quests_completed + excluded.daily_quests_completed,
            arena_runs_rewarded = daily_economy_usage.arena_runs_rewarded + excluded.arena_runs_rewarded,
            quest_rerolls_used = daily_economy_usage.quest_rerolls_used + excluded.quest_rerolls_used,
            updated_at = excluded.updated_at;",
        db_params![
            account_id,
            day_key,
            match_gold_delta,
            match_dust_delta,
            daily_quests_delta,
            arena_runs_delta,
            quest_rerolls_delta,
            now
        ],
    )?;
    Ok(())
}

// ============================================================================
// Layer 3: Live Server-Clock Match Telemetry & Replay Recording
// ============================================================================

/// Single action recorded inside a match for deterministic replay & behavioral analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedMatchAction {
    pub seq: u32,
    pub player: PlayerId,
    pub turn: u32,
    pub server_elapsed_ms: u64,
    pub valid_action_count: usize,
    pub system_generated: bool,
    pub action: GameAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_meta: Option<ActionClientMeta>,
}

/// Validation result when a human submits `ClientMessage::GameAction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionCheckResult {
    Allowed,
    StaleNonce { expected: u64 },
    ApmRateLimited,
}

#[derive(Debug, Clone)]
struct SeatTelemetry {
    meaningful_actions: u32,
    total_human_actions: u32,
    recent_action_times: VecDeque<Instant>,
    last_prompt_at: Instant,
    last_valid_count: usize,
    stale_nonce_attempts: u32,
    apm_burst_hits: u32,
    /// `(elapsed_ms, valid_action_count, is_nontrivial)`
    timings: Vec<(u64, usize, bool)>,
    missing_meta_count: u32,
    untrusted_meta_count: u32,
    impossible_drag_count: u32,
}

impl SeatTelemetry {
    fn new(now: Instant) -> Self {
        Self {
            meaningful_actions: 0,
            total_human_actions: 0,
            recent_action_times: VecDeque::new(),
            last_prompt_at: now,
            last_valid_count: 1,
            stale_nonce_attempts: 0,
            apm_burst_hits: 0,
            timings: Vec::new(),
            missing_meta_count: 0,
            untrusted_meta_count: 0,
            impossible_drag_count: 0,
        }
    }
}

/// Per-match authoritative tracker owned by `run_match_actor`.
pub struct MatchTelemetryTracker {
    state_nonce: u64,
    next_seq: u32,
    seats: [SeatTelemetry; 2],
    recorded: Vec<RecordedMatchAction>,
    config: AntiCheatConfig,
}

impl MatchTelemetryTracker {
    pub fn new(config: AntiCheatConfig) -> Self {
        let now = Instant::now();
        Self {
            state_nonce: 1,
            next_seq: 1,
            seats: [SeatTelemetry::new(now), SeatTelemetry::new(now)],
            recorded: Vec::with_capacity(64),
            config,
        }
    }

    pub fn current_nonce(&self) -> u64 {
        self.state_nonce
    }

    /// Advances the authoritative `state_nonce` and updates prompt timestamps for each seat.
    pub fn on_state_broadcast(&mut self, valid_counts: [usize; 2]) -> u64 {
        self.state_nonce = self.state_nonce.saturating_add(1);
        let now = Instant::now();
        for idx in 0..2 {
            if valid_counts[idx] > 0 {
                self.seats[idx].last_prompt_at = now;
                self.seats[idx].last_valid_count = valid_counts[idx];
            }
        }
        self.state_nonce
    }

    pub fn set_initial_prompts(&mut self, valid_counts: [usize; 2]) {
        let now = Instant::now();
        for idx in 0..2 {
            self.seats[idx].last_prompt_at = now;
            self.seats[idx].last_valid_count = valid_counts[idx].max(1);
        }
    }

    /// Validates `state_nonce` and APM burst limits BEFORE applying a human action.
    pub fn check_human_action(
        &mut self,
        seat: PlayerId,
        action: &GameAction,
        provided_nonce: Option<u64>,
    ) -> ActionCheckResult {
        // Players can always concede even if their state nonce is out of sync.
        if matches!(action, GameAction::Concede { .. }) {
            return ActionCheckResult::Allowed;
        }

        if self.config.require_state_nonce {
            let nonce_ok = match provided_nonce {
                Some(n) if n == self.state_nonce => true,
                // Mulligan is concurrent across both seats, so an in-flight Mulligan with
                // an earlier nonce (>= 1) remains valid; GameEngine enforces one-shot mulligan.
                Some(n)
                    if matches!(action, GameAction::Mulligan { .. })
                        && n >= 1
                        && n <= self.state_nonce =>
                {
                    true
                }
                _ => false,
            };
            if !nonce_ok {
                self.seats[seat.index()].stale_nonce_attempts =
                    self.seats[seat.index()].stale_nonce_attempts.saturating_add(1);
                return ActionCheckResult::StaleNonce {
                    expected: self.state_nonce,
                };
            }
        }

        if self.config.max_actions_per_sec > 0 {
            let now = Instant::now();
            let window = Duration::from_secs(1);
            let q = &mut self.seats[seat.index()].recent_action_times;
            while let Some(&oldest) = q.front() {
                if now.saturating_duration_since(oldest) >= window {
                    q.pop_front();
                } else {
                    break;
                }
            }
            if q.len() >= self.config.max_actions_per_sec {
                self.seats[seat.index()].apm_burst_hits =
                    self.seats[seat.index()].apm_burst_hits.saturating_add(1);
                return ActionCheckResult::ApmRateLimited;
            }
            q.push_back(now);
        }

        ActionCheckResult::Allowed
    }

    /// Records a successfully applied action (human or AI/system) for replay & behavioral scoring.
    pub fn record_applied_action(
        &mut self,
        seat: PlayerId,
        turn: u32,
        action: &GameAction,
        system_generated: bool,
        client_meta: Option<ActionClientMeta>,
    ) {
        let now = Instant::now();
        let st = &mut self.seats[seat.index()];
        let elapsed_ms = now.saturating_duration_since(st.last_prompt_at).as_millis() as u64;
        let valid_count = st.last_valid_count;

        if !system_generated {
            st.total_human_actions = st.total_human_actions.saturating_add(1);
            if is_meaningful_action(action) {
                st.meaningful_actions = st.meaningful_actions.saturating_add(1);
            }
            let is_nontrivial = !matches!(
                action,
                GameAction::Mulligan { .. } | GameAction::Concede { .. }
            );
            st.timings.push((elapsed_ms, valid_count, is_nontrivial));

            if is_nontrivial {
                match &client_meta {
                    None => st.missing_meta_count = st.missing_meta_count.saturating_add(1),
                    Some(meta) => {
                        if meta.is_trusted == Some(false) {
                            st.untrusted_meta_count = st.untrusted_meta_count.saturating_add(1);
                        }
                        if meta.input_mode.eq_ignore_ascii_case("drag")
                            && meta.gesture_ms.unwrap_or(0) == 0
                            && meta.pointer_samples.unwrap_or(0) == 0
                        {
                            st.impossible_drag_count = st.impossible_drag_count.saturating_add(1);
                        }
                    }
                }
            }
        }

        self.recorded.push(RecordedMatchAction {
            seq: self.next_seq,
            player: seat,
            turn,
            server_elapsed_ms: elapsed_ms,
            valid_action_count: valid_count,
            system_generated,
            action: action.clone(),
            client_meta,
        });
        self.next_seq = self.next_seq.saturating_add(1);
    }

    pub fn meaningful_actions(&self, seat: PlayerId) -> u32 {
        self.seats[seat.index()].meaningful_actions
    }

    pub fn recorded_actions(&self) -> &[RecordedMatchAction] {
        &self.recorded
    }

    /// Evaluates behavioral anti-cheat signals for a human seat at match end.
    pub fn collect_seat_signals(
        &self,
        seat: PlayerId,
        mode: MatchMode,
    ) -> Vec<(String, i64, serde_json::Value)> {
        let st = &self.seats[seat.index()];
        let mut signals = Vec::new();

        if st.apm_burst_hits >= 2 {
            signals.push((
                "inhuman_apm_burst".to_string(),
                35,
                serde_json::json!({ "hits": st.apm_burst_hits }),
            ));
        }

        if st.stale_nonce_attempts >= 4 {
            signals.push((
                "stale_nonce_flood".to_string(),
                25,
                serde_json::json!({ "attempts": st.stale_nonce_attempts }),
            ));
        }

        let nontrivial: Vec<(u64, usize)> = st
            .timings
            .iter()
            .filter(|&&(_, _, nt)| nt)
            .map(|&(ms, vc, _)| (ms, vc))
            .collect();

        if nontrivial.len() >= 6 {
            let fast_count = nontrivial
                .iter()
                .filter(|&&(ms, _)| ms < self.config.inhuman_interval_ms)
                .count();
            let fast_ratio = fast_count as f64 / nontrivial.len() as f64;
            if fast_count >= 5 && fast_ratio >= 0.65 {
                signals.push((
                    "inhuman_speed_burst".to_string(),
                    45,
                    serde_json::json!({
                        "fast_count": fast_count,
                        "total": nontrivial.len(),
                        "threshold_ms": self.config.inhuman_interval_ms
                    }),
                ));
            }

            // Think-time variance & uniformity check (detects constant-sleep bots).
            let mean = nontrivial.iter().map(|&(ms, _)| ms as f64).sum::<f64>()
                / nontrivial.len() as f64;
            if mean >= 200.0 && nontrivial.len() >= 10 {
                let var = nontrivial
                    .iter()
                    .map(|&(ms, _)| {
                        let d = ms as f64 - mean;
                        d * d
                    })
                    .sum::<f64>()
                    / nontrivial.len() as f64;
                let cv = var.sqrt() / mean;
                if cv < 0.08 {
                    signals.push((
                        "uniform_think_time".to_string(),
                        35,
                        serde_json::json!({ "mean_ms": mean.round(), "cv": (cv * 1000.0).round() / 1000.0 }),
                    ));
                }
            }

            // Complexity vs think-time correlation (humans think noticeably longer on >=10 choices than <=3).
            let simple: Vec<u64> = nontrivial
                .iter()
                .filter(|&&(_, vc)| vc <= 3)
                .map(|&(ms, _)| ms)
                .collect();
            let complex: Vec<u64> = nontrivial
                .iter()
                .filter(|&&(_, vc)| vc >= 10)
                .map(|&(ms, _)| ms)
                .collect();
            if simple.len() >= 4 && complex.len() >= 4 {
                let simple_avg = simple.iter().sum::<u64>() as f64 / simple.len() as f64;
                let complex_avg = complex.iter().sum::<u64>() as f64 / complex.len() as f64;
                if complex_avg < 350.0 && complex_avg <= simple_avg * 1.05 {
                    signals.push((
                        "complexity_uncorrelated".to_string(),
                        30,
                        serde_json::json!({
                            "simple_avg_ms": simple_avg.round(),
                            "complex_avg_ms": complex_avg.round()
                        }),
                    ));
                }
            }
        }

        // Corroborating client input metadata signals (NEVER sole ban reason; low/medium weight).
        if matches!(mode, MatchMode::Ranked | MatchMode::Arena) && nontrivial.len() >= 4 {
            if st.missing_meta_count == nontrivial.len() as u32 {
                signals.push((
                    "headless_client_no_meta".to_string(),
                    20,
                    serde_json::json!({ "actions": nontrivial.len() }),
                ));
            }
            if st.untrusted_meta_count >= 3 {
                signals.push((
                    "untrusted_dom_events".to_string(),
                    30,
                    serde_json::json!({ "count": st.untrusted_meta_count }),
                ));
            }
            if st.impossible_drag_count >= 3 {
                signals.push((
                    "impossible_drag_meta".to_string(),
                    25,
                    serde_json::json!({ "count": st.impossible_drag_count }),
                ));
            }
        }

        signals
    }
}

pub fn is_meaningful_action(action: &GameAction) -> bool {
    matches!(
        action,
        GameAction::PlayCard { .. }
            | GameAction::Evolve { .. }
            | GameAction::Attack { .. }
            | GameAction::UseHeroPower { .. }
            | GameAction::ActivateTypeGuard { .. }
            | GameAction::ChooseDiscover { .. }
    )
}

// ============================================================================
// Layer 4 & 5: Persistence, Replay AI Analyzer, Win-Trading & Trust Engine
// ============================================================================

/// Job enqueued to the background replay analyzer worker after Ranked/Arena matches.
#[derive(Debug, Clone)]
pub struct ReplayAnalysisJob {
    pub account_id: i64,
}

/// Summary returned by `analyze_account_replays`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReplayAnalysisReport {
    pub account_id: i64,
    pub replays_analyzed: usize,
    pub complex_decisions: usize,
    pub top1_matches: usize,
    pub top2_matches: usize,
    pub avg_score_loss: f64,
    pub z_score: f64,
    pub blur_complex_decisions: usize,
    pub blur_top1_matches: usize,
}

/// Parameters saved to `match_audit` and `match_replays` when a match ends.
pub struct MatchPostGameRecord {
    pub match_id: String,
    pub mode: MatchMode,
    pub seed: u64,
    pub p1_account_id: Option<i64>,
    pub p2_account_id: Option<i64>,
    pub winner_account_id: Option<i64>,
    pub end_reason: MatchEndReason,
    pub turns: u32,
    pub duration_secs: u64,
    pub p1_class: String,
    pub p2_class: String,
    pub p1_deck: Vec<(String, CardFinish)>,
    pub p2_deck: Vec<(String, CardFinish)>,
    pub modifiers: MatchModifiers,
    pub p1_ip_hash: String,
    pub p2_ip_hash: String,
    pub p1_subnet_hash: String,
    pub p2_subnet_hash: String,
    pub p1_actions: u32,
    pub p2_actions: u32,
    pub actions: Vec<RecordedMatchAction>,
    pub p1_signals: Vec<(String, i64, serde_json::Value)>,
    pub p2_signals: Vec<(String, i64, serde_json::Value)>,
}

/// Result of win-trading & anti-farm check for Ranked PvP settlement.
#[derive(Debug, Clone, Copy, Default)]
pub struct RankedIntegrityVerdict {
    pub rp_allowed: bool,
    pub promotion_allowed: bool,
    pub suspected_wintrade: bool,
}

fn match_mode_slug(mode: MatchMode) -> &'static str {
    match mode {
        MatchMode::Ai => "ai",
        MatchMode::Pvp => "pvp",
        MatchMode::Custom => "custom",
        MatchMode::League => "league",
        MatchMode::Tower => "tower",
        MatchMode::Ranked => "ranked",
        MatchMode::Arena => "arena",
    }
}

fn end_reason_slug(reason: MatchEndReason) -> &'static str {
    match reason {
        MatchEndReason::Normal => "normal",
        MatchEndReason::Concede => "concede",
        MatchEndReason::AfkAutoConcede => "afk_auto_concede",
        MatchEndReason::DisconnectForfeit => "disconnect_forfeit",
    }
}

/// Checks Ranked PvP match integrity (same IP, recent repeat opponent, zero-play instant concede)
/// before awarding RP & tier promotion rewards.
pub async fn evaluate_ranked_integrity(
    db: &Db,
    p1_id: i64,
    p2_id: i64,
    end_reason: MatchEndReason,
    turns: u32,
    duration_secs: u64,
    p1_actions: u32,
    p2_actions: u32,
    p1_ip_hash: &str,
    p2_ip_hash: &str,
    config: &AntiCheatConfig,
) -> RankedIntegrityVerdict {
    let same_ip = !p1_ip_hash.is_empty() && p1_ip_hash == p2_ip_hash;
    let instant_empty_concede = matches!(
        end_reason,
        MatchEndReason::Concede | MatchEndReason::DisconnectForfeit | MatchEndReason::AfkAutoConcede
    ) && turns < 3
        && duration_secs < 45
        && (p1_actions + p2_actions) < 2;

    let now = unix_now_secs();
    let recent_window = now - 24 * 60 * 60;
    let recent_pair_count: i64 = db
        .call(move |conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM match_audit
                 WHERE mode = 'ranked'
                   AND created_at >= ?1
                   AND ((p1_account_id = ?2 AND p2_account_id = ?3)
                        OR (p1_account_id = ?3 AND p2_account_id = ?2));",
                db_params![recent_window, p1_id, p2_id],
                |r| r.get(0),
            )
        })
        .await
        .unwrap_or(0);

    let repeat_abuse = recent_pair_count >= 3;
    let ip_abuse = config.block_same_ip_ranked && same_ip;
    let suspected_wintrade = ip_abuse || repeat_abuse || (instant_empty_concede && recent_pair_count >= 1);

    if suspected_wintrade {
        return RankedIntegrityVerdict {
            rp_allowed: false,
            promotion_allowed: false,
            suspected_wintrade: true,
        };
    }

    if instant_empty_concede {
        // Still allow mild RP adjustment on genuine early disconnects, but block promotion farming
        // when zero real gameplay occurred.
        return RankedIntegrityVerdict {
            rp_allowed: turns >= 2 || duration_secs >= 30 || (p1_actions + p2_actions) >= 1,
            promotion_allowed: false,
            suspected_wintrade: false,
        };
    }

    RankedIntegrityVerdict {
        rp_allowed: true,
        promotion_allowed: true,
        suspected_wintrade: false,
    }
}

/// Persists `match_audit`, saves `match_replays` (for Ranked/Arena), records Layer 3 signals,
/// scans win-trading & marathon-session indicators, recomputes `account_trust`, and enqueues
/// Layer 4 replay analysis when warranted.
pub async fn record_post_match_anticheat(
    db: &Db,
    record: MatchPostGameRecord,
    replay_tx: Option<&mpsc::Sender<ReplayAnalysisJob>>,
) {
    let now = unix_now_secs();
    let mode_str = match_mode_slug(record.mode).to_string();
    let reason_str = end_reason_slug(record.end_reason).to_string();
    let should_save_replay = matches!(record.mode, MatchMode::Ranked | MatchMode::Arena);

    let p1_deck_json = serde_json::to_string(&record.p1_deck).unwrap_or_else(|_| "[]".to_string());
    let p2_deck_json = serde_json::to_string(&record.p2_deck).unwrap_or_else(|_| "[]".to_string());
    let modifiers_json =
        serde_json::to_string(&record.modifiers).unwrap_or_else(|_| "{}".to_string());
    let actions_json = serde_json::to_string(&record.actions).unwrap_or_else(|_| "[]".to_string());

    let p1_id = record.p1_account_id;
    let p2_id = record.p2_account_id;
    let match_id = record.match_id.clone();

    let res = db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            match (p1_id, p2_id) {
                (Some(a), Some(b)) => tx.lock_accounts_ordered(a, b)?,
                (Some(a), None) | (None, Some(a)) => tx.lock_account(a)?,
                (None, None) => {}
            }

            if let Some(p1) = p1_id {
                tx.execute(
                    "INSERT INTO match_audit (
                        match_id, mode, p1_account_id, p2_account_id, winner_id,
                        end_reason, turns, duration_secs,
                        p1_ip_hash, p2_ip_hash, p1_subnet_hash, p2_subnet_hash,
                        p1_actions, p2_actions, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(match_id) DO NOTHING;",
                    db_params![
                        match_id,
                        mode_str,
                        p1,
                        p2_id,
                        record.winner_account_id,
                        reason_str,
                        record.turns as i64,
                        record.duration_secs as i64,
                        record.p1_ip_hash,
                        record.p2_ip_hash,
                        record.p1_subnet_hash,
                        record.p2_subnet_hash,
                        record.p1_actions as i64,
                        record.p2_actions as i64,
                        now
                    ],
                )?;
            }

            if should_save_replay {
                tx.execute(
                    "INSERT INTO match_replays (
                        match_id, mode, seed, p1_account_id, p2_account_id,
                        p1_class, p2_class, p1_deck_json, p2_deck_json,
                        modifiers_json, actions_json, analyzed, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12)
                     ON CONFLICT(match_id) DO NOTHING;",
                    db_params![
                        match_id,
                        mode_str,
                        record.seed as i64,
                        p1_id,
                        p2_id,
                        record.p1_class,
                        record.p2_class,
                        p1_deck_json,
                        p2_deck_json,
                        modifiers_json,
                        actions_json,
                        now
                    ],
                )?;
            }

            let mut accounts_to_refresh = Vec::new();
            for (maybe_aid, ip_h, sub_h, signals) in [
                (p1_id, &record.p1_ip_hash, &record.p1_subnet_hash, &record.p1_signals),
                (p2_id, &record.p2_ip_hash, &record.p2_subnet_hash, &record.p2_signals),
            ] {
                let Some(aid) = maybe_aid else { continue };
                upsert_trust_ip(&tx, aid, ip_h, sub_h, now)?;
                for (sig_type, severity, detail) in signals {
                    insert_signal_in_tx(&tx, aid, Some(&match_id), sig_type, *severity, detail, now)?;
                }

                // Marathon session check (>= 60 matches in 24h).
                let recent_24h: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM match_audit
                     WHERE (p1_account_id = ?1 OR p2_account_id = ?1)
                       AND created_at >= ?2;",
                    db_params![aid, now - 24 * 60 * 60],
                    |r| r.get(0),
                )?;
                if recent_24h >= 60 && recent_24h % 20 == 0 {
                    insert_signal_in_tx(
                        &tx,
                        aid,
                        Some(&match_id),
                        "marathon_session",
                        40,
                        &serde_json::json!({ "matches_24h": recent_24h }),
                        now,
                    )?;
                }

                accounts_to_refresh.push(aid);
            }

            // Win-trading cluster check on PvP/Ranked pairs.
            if let (Some(a1), Some(a2)) = (p1_id, p2_id) {
                if matches!(record.mode, MatchMode::Ranked | MatchMode::Arena) {
                    let pair_7d: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM match_audit
                         WHERE mode IN ('ranked', 'arena')
                           AND created_at >= ?1
                           AND ((p1_account_id = ?2 AND p2_account_id = ?3)
                                OR (p1_account_id = ?3 AND p2_account_id = ?2));",
                        db_params![now - 7 * 24 * 60 * 60, a1, a2],
                        |r| r.get(0),
                    )?;
                    let short_concedes: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM match_audit
                         WHERE mode IN ('ranked', 'arena')
                           AND created_at >= ?1
                           AND end_reason IN ('concede', 'disconnect_forfeit')
                           AND turns <= 3
                           AND ((p1_account_id = ?2 AND p2_account_id = ?3)
                                OR (p1_account_id = ?3 AND p2_account_id = ?2));",
                        db_params![now - 7 * 24 * 60 * 60, a1, a2],
                        |r| r.get(0),
                    )?;
                    if short_concedes >= 2 || pair_7d >= 5 {
                        for aid in [a1, a2] {
                            insert_signal_in_tx(
                                &tx,
                                aid,
                                Some(&match_id),
                                "wintrade_cluster",
                                65,
                                &serde_json::json!({
                                    "peer_account_id": if aid == a1 { a2 } else { a1 },
                                    "pair_7d": pair_7d,
                                    "short_concedes": short_concedes
                                }),
                                now,
                            )?;
                        }
                    }
                }
            }

            let mut needs_replay = Vec::new();
            for aid in accounts_to_refresh {
                let (trust_state, risk_score) = recompute_account_trust_in_tx(&tx, aid, now)?;
                if should_save_replay
                    && (risk_score >= RISK_THRESHOLD_WATCH || trust_state != TRUST_CLEAN)
                {
                    needs_replay.push(aid);
                }
            }

            tx.commit()?;
            Ok(needs_replay)
        })
        .await;

    match res {
        Ok(account_ids) => {
            if let Some(tx) = replay_tx {
                for account_id in account_ids {
                    let _ = tx.try_send(ReplayAnalysisJob { account_id });
                }
            }
        }
        Err(err) => {
            tracing::warn!(%err, "failed to persist post-match anti-cheat record");
        }
    }
}

fn upsert_trust_ip<C: DbQuery>(
    tx: &C,
    account_id: i64,
    ip_hash: &str,
    subnet_hash: &str,
    now: i64,
) -> Result<(), DbError> {
    tx.execute(
        "INSERT INTO account_trust (
            account_id, trust_state, risk_score, ai_zscore_x100, flagged_reason,
            last_ip_hash, last_subnet_hash, last_analyzed_at, updated_at
         ) VALUES (?1, 'clean', 0, 0, '', ?2, ?3, 0, ?4)
         ON CONFLICT(account_id) DO UPDATE SET
            last_ip_hash = CASE WHEN excluded.last_ip_hash != '' THEN excluded.last_ip_hash ELSE account_trust.last_ip_hash END,
            last_subnet_hash = CASE WHEN excluded.last_subnet_hash != '' THEN excluded.last_subnet_hash ELSE account_trust.last_subnet_hash END,
            updated_at = excluded.updated_at;",
        db_params![account_id, ip_hash, subnet_hash, now],
    )?;
    Ok(())
}

pub fn insert_signal_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    match_id: Option<&str>,
    signal_type: &str,
    severity: i64,
    detail: &serde_json::Value,
    now: i64,
) -> Result<(), DbError> {
    let detail_json = detail.to_string();
    tx.execute(
        "INSERT INTO anticheat_signals (
            account_id, match_id, signal_type, severity, detail_json, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
        db_params![account_id, match_id, signal_type, severity, detail_json, now],
    )?;
    Ok(())
}

/// Recomputes `risk_score` (14-day decayed signal sum) and updates `trust_state` unless
/// manually pinned to `banned`.
pub fn recompute_account_trust_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    now: i64,
) -> Result<(String, i64), DbError> {
    let current_state: Option<String> = tx
        .query_row(
            "SELECT trust_state FROM account_trust WHERE account_id = ?1;",
            db_params![account_id],
            |r| r.get(0),
        )
        .optional()?;

    let cutoff = now - SIGNAL_WINDOW_SECS;
    let rows = tx.query_map(
        "SELECT signal_type, severity, created_at
         FROM anticheat_signals
         WHERE account_id = ?1 AND created_at >= ?2;",
        db_params![account_id, cutoff],
        |r| Ok((r.get::<String>(0)?, r.get::<i64>(1)?, r.get::<i64>(2)?)),
    )?;

    let mut total_risk = 0.0_f64;
    let mut distinct_types: HashSet<String> = HashSet::new();
    let mut top_reason = String::new();
    let mut top_sev = 0_i64;

    for (sig_type, sev, created_at) in rows {
        let age_days = ((now - created_at).max(0) as f64) / 86_400.0;
        let decay = (1.0 - age_days / 14.0).clamp(0.25, 1.0);
        total_risk += (sev as f64) * decay;
        if sev > top_sev {
            top_sev = sev;
            top_reason = sig_type.clone();
        }
        distinct_types.insert(sig_type);
    }

    let risk_score = (total_risk.round() as i64).clamp(0, 1000);
    let next_state = if current_state.as_deref() == Some(TRUST_BANNED) {
        TRUST_BANNED.to_string()
    } else if risk_score >= RISK_THRESHOLD_WAVE_BAN && distinct_types.len() >= 2 {
        TRUST_PENDING_WAVE_BAN.to_string()
    } else if risk_score >= RISK_THRESHOLD_SHADOW {
        TRUST_SHADOW_RESTRICTED.to_string()
    } else if risk_score >= RISK_THRESHOLD_WATCH {
        TRUST_WATCH.to_string()
    } else {
        TRUST_CLEAN.to_string()
    };

    tx.execute(
        "INSERT INTO account_trust (
            account_id, trust_state, risk_score, ai_zscore_x100, flagged_reason,
            last_ip_hash, last_subnet_hash, last_analyzed_at, updated_at
         ) VALUES (?1, ?2, ?3, 0, ?4, '', '', 0, ?5)
         ON CONFLICT(account_id) DO UPDATE SET
            trust_state = excluded.trust_state,
            risk_score = excluded.risk_score,
            flagged_reason = CASE WHEN excluded.flagged_reason != '' THEN excluded.flagged_reason ELSE account_trust.flagged_reason END,
            updated_at = excluded.updated_at;",
        db_params![account_id, next_state, risk_score, top_reason, now],
    )?;

    Ok((next_state, risk_score))
}

/// Reads an account's current `trust_state` (`"clean"` if no trust record exists yet).
pub async fn get_account_trust_state(db: &Db, account_id: i64) -> String {
    db.call(move |conn| {
        let state: Option<String> = conn
            .query_row(
                "SELECT trust_state FROM account_trust WHERE account_id = ?1;",
                db_params![account_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(state.unwrap_or_else(|| TRUST_CLEAN.to_string()))
    })
    .await
    .unwrap_or_else(|_| TRUST_CLEAN.to_string())
}

pub fn is_shadow_or_worse(trust_state: &str) -> bool {
    matches!(
        trust_state,
        TRUST_SHADOW_RESTRICTED | TRUST_PENDING_WAVE_BAN | TRUST_BANNED
    )
}

/// Checks if two accounts recently played a Ranked match within `cooldown_secs`.
pub async fn played_ranked_recently(
    db: &Db,
    a: i64,
    b: i64,
    cooldown_secs: i64,
) -> bool {
    if cooldown_secs <= 0 {
        return false;
    }
    let cutoff = unix_now_secs() - cooldown_secs;
    db.call(move |conn| {
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM match_audit
                 WHERE mode = 'ranked'
                   AND created_at >= ?1
                   AND ((p1_account_id = ?2 AND p2_account_id = ?3)
                        OR (p1_account_id = ?3 AND p2_account_id = ?2))
                 LIMIT 1;",
                db_params![cutoff, a, b],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        Ok(exists)
    })
    .await
    .unwrap_or(false)
}

/// Returns how many legitimate completed matches `account_id` has finished (for Ranked gate).
pub async fn count_completed_legit_matches(db: &Db, account_id: i64) -> i64 {
    db.call(move |conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM match_reward_settlements
             WHERE account_id = ?1 AND eligible = 1;",
            db_params![account_id],
            |r| r.get(0),
        )
    })
    .await
    .unwrap_or(0)
}

// ============================================================================
// Layer 4: Deterministic Replay & AI Agreement Analyzer
// ============================================================================

fn actions_tactically_equivalent(a: &GameAction, b: &GameAction) -> bool {
    match (a, b) {
        (
            GameAction::PlayCard {
                player: p1,
                hand_index: h1,
                target: t1,
                choose_one_index: c1,
                apply_type_effectiveness: e1,
                ..
            },
            GameAction::PlayCard {
                player: p2,
                hand_index: h2,
                target: t2,
                choose_one_index: c2,
                apply_type_effectiveness: e2,
                ..
            },
        ) => p1 == p2 && h1 == h2 && t1 == t2 && c1 == c2 && e1 == e2,
        _ => a == b,
    }
}

/// Spawns the low-priority background worker that replays flagged accounts' matches using
/// `pokestone_core::GameEngine` and `pokestone_core::ai::rank_actions`.
pub fn spawn_replay_analyzer_worker_on(
    db: Db,
    handle: &tokio::runtime::Handle,
) -> mpsc::Sender<ReplayAnalysisJob> {
    let (tx, mut rx) = mpsc::channel::<ReplayAnalysisJob>(64);
    handle.spawn(async move {
        while let Some(job) = rx.recv().await {
            let _ = analyze_account_replays(&db, job.account_id).await;
        }
    });
    tx
}

pub fn spawn_replay_analyzer_worker(db: Db) -> Option<mpsc::Sender<ReplayAnalysisJob>> {
    tokio::runtime::Handle::try_current()
        .ok()
        .map(|h| spawn_replay_analyzer_worker_on(db, &h))
}

/// Replays up to the 20 most recent saved matches for `account_id` deterministically and computes
/// complex-branch AI agreement Z-score and post-tab-blur Top-1 spike correlations.
pub async fn analyze_account_replays(
    db: &Db,
    account_id: i64,
) -> Result<ReplayAnalysisReport, DbError> {
    let replays: Vec<(
        String,
        i64,
        Option<i64>,
        Option<i64>,
        String,
        String,
        String,
        String,
        String,
        String,
        i64,
    )> = db
        .call(move |conn| {
            conn.query_map(
                "SELECT match_id, seed, p1_account_id, p2_account_id,
                        p1_class, p2_class, p1_deck_json, p2_deck_json,
                        modifiers_json, actions_json, analyzed
                 FROM match_replays
                 WHERE p1_account_id = ?1 OR p2_account_id = ?1
                 ORDER BY created_at DESC
                 LIMIT 20;",
                db_params![account_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                    ))
                },
            )
        })
        .await?;

    let has_unanalyzed = replays.iter().any(|r| r.10 == 0);

    let (report, analyzed_match_ids) = tokio::task::spawn_blocking(move || {
        let all_defs: Vec<_> = CardDatabase::standard_core()
            .all_cards()
            .iter()
            .map(|entry| entry.def.clone())
            .collect();

        let mut report = ReplayAnalysisReport {
            account_id,
            ..Default::default()
        };
        let mut total_score_loss = 0.0_f64;
        let mut analyzed_match_ids = Vec::new();

        for (
            match_id,
            seed_i64,
            p1_acct,
            p2_acct,
            p1_cls_raw,
            p2_cls_raw,
            p1_deck_json,
            p2_deck_json,
            modifiers_json,
            actions_json,
            _analyzed,
        ) in replays
        {
            let target_seat = if p1_acct == Some(account_id) {
                PlayerId::P1
            } else if p2_acct == Some(account_id) {
                PlayerId::P2
            } else {
                continue;
            };

            let Some(p1_class) = parse_hero_class(&p1_cls_raw) else {
                continue;
            };
            let Some(p2_class) = parse_hero_class(&p2_cls_raw) else {
                continue;
            };
            let Ok(p1_deck) = serde_json::from_str::<Vec<(String, CardFinish)>>(&p1_deck_json)
            else {
                continue;
            };
            let Ok(p2_deck) = serde_json::from_str::<Vec<(String, CardFinish)>>(&p2_deck_json)
            else {
                continue;
            };
            let modifiers =
                serde_json::from_str::<MatchModifiers>(&modifiers_json).unwrap_or_default();
            let Ok(actions) = serde_json::from_str::<Vec<RecordedMatchAction>>(&actions_json)
            else {
                continue;
            };

            let Ok(mut engine) = GameEngine::new_match_with_modifiers(
                seed_i64 as u64,
                p1_class,
                p2_class,
                p1_deck,
                p2_deck,
                all_defs.clone(),
                modifiers,
            ) else {
                continue;
            };

            for rec in &actions {
                if !rec.system_generated
                    && rec.player == target_seat
                    && engine.state.phase == GamePhase::Main
                    && !matches!(
                        rec.action,
                        GameAction::Concede { .. } | GameAction::EndTurn { .. }
                    )
                {
                    let ranked = rank_actions(&engine, target_seat);
                    if ranked.len() >= 4 {
                        let margin = ranked[0].score - ranked[1].score;
                        if ranked[0].is_lethal || margin >= 2.0 {
                            report.complex_decisions += 1;
                            let matched_idx = ranked.iter().position(|cand| {
                                actions_tactically_equivalent(&cand.action, &rec.action)
                            });
                            let is_top1 = matched_idx == Some(0);
                            if is_top1 {
                                report.top1_matches += 1;
                            }
                            if matches!(matched_idx, Some(0 | 1)) {
                                report.top2_matches += 1;
                            }
                            let chosen_score = matched_idx
                                .and_then(|i| ranked.get(i))
                                .map(|c| c.score)
                                .unwrap_or(ranked.last().map(|c| c.score).unwrap_or(0.0));
                            total_score_loss += (ranked[0].score - chosen_score).max(0.0);

                            if let Some(meta) = &rec.client_meta {
                                if meta.tab_blur_count.unwrap_or(0) > 0
                                    && meta
                                        .ms_since_focus
                                        .is_some_and(|ms| (1_000..=15_000).contains(&ms))
                                {
                                    report.blur_complex_decisions += 1;
                                    if is_top1 {
                                        report.blur_top1_matches += 1;
                                    }
                                }
                            }
                        }
                    }
                }

                if engine.apply_action(rec.action.clone()).is_err() {
                    break;
                }
                let _ = engine.state.event_queue.drain_all();
            }

            report.replays_analyzed += 1;
            analyzed_match_ids.push(match_id);
        }

        if report.complex_decisions > 0 {
            report.avg_score_loss = total_score_loss / report.complex_decisions as f64;
            let p0 = 0.55_f64;
            let p_hat = report.top1_matches as f64 / report.complex_decisions as f64;
            let se = (p0 * (1.0 - p0) / report.complex_decisions as f64).sqrt();
            report.z_score = if se > 0.0 { (p_hat - p0) / se } else { 0.0 };
        }
        (report, analyzed_match_ids)
    })
    .await
    .map_err(|e| DbError::Pool(format!("replay analysis task panicked: {e}")))?;

    let now = unix_now_secs();
    let report_clone = report.clone();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        for mid in &analyzed_match_ids {
            tx.execute(
                "UPDATE match_replays SET analyzed = 1 WHERE match_id = ?1;",
                db_params![mid],
            )?;
        }

        let z_x100 = (report_clone.z_score * 100.0).round() as i64;
        tx.execute(
            "INSERT INTO account_trust (
                account_id, trust_state, risk_score, ai_zscore_x100, flagged_reason,
                last_ip_hash, last_subnet_hash, last_analyzed_at, updated_at
             ) VALUES (?1, 'clean', 0, ?2, '', '', '', ?3, ?3)
             ON CONFLICT(account_id) DO UPDATE SET
                ai_zscore_x100 = excluded.ai_zscore_x100,
                last_analyzed_at = excluded.last_analyzed_at,
                updated_at = excluded.updated_at;",
            db_params![account_id, z_x100, now],
        )?;

        if has_unanalyzed {
            let top1_rate = if report_clone.complex_decisions > 0 {
                report_clone.top1_matches as f64 / report_clone.complex_decisions as f64
            } else {
                0.0
            };
            let suspicious_ai = (report_clone.complex_decisions >= 30
                && report_clone.z_score >= 3.5)
                || (report_clone.complex_decisions >= 10
                    && top1_rate >= 0.90
                    && report_clone.avg_score_loss <= 0.35);

            if suspicious_ai {
                insert_signal_in_tx(
                    &tx,
                    account_id,
                    None,
                    "ai_replay_agreement",
                    110,
                    &serde_json::json!({
                        "complex_decisions": report_clone.complex_decisions,
                        "top1_matches": report_clone.top1_matches,
                        "z_score": (report_clone.z_score * 100.0).round() / 100.0,
                        "avg_score_loss": (report_clone.avg_score_loss * 100.0).round() / 100.0
                    }),
                    now,
                )?;
            }

            if report_clone.blur_complex_decisions >= 5 {
                let blur_rate = report_clone.blur_top1_matches as f64
                    / report_clone.blur_complex_decisions as f64;
                if blur_rate >= 0.85 {
                    insert_signal_in_tx(
                        &tx,
                        account_id,
                        None,
                        "blur_top1_spike",
                        90,
                        &serde_json::json!({
                            "blur_decisions": report_clone.blur_complex_decisions,
                            "blur_top1": report_clone.blur_top1_matches
                        }),
                        now,
                    )?;
                }
            }
        }

        let _ = recompute_account_trust_in_tx(&tx, account_id, now)?;
        tx.commit()?;
        Ok(())
    })
    .await?;

    Ok(report)
}

// ============================================================================
// Layer 5: Admin Audit & Wave-Ban Endpoints (strictly token-gated)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlaggedAccountRow {
    pub account_id: i64,
    pub public_id: String,
    pub nickname: String,
    pub trust_state: String,
    pub risk_score: i64,
    pub ai_zscore_x100: i64,
    pub flagged_reason: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiCheatSignalRow {
    pub id: i64,
    pub match_id: Option<String>,
    pub signal_type: String,
    pub severity: i64,
    pub detail_json: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminAccountDetailResponse {
    pub account: FlaggedAccountRow,
    pub recent_signals: Vec<AntiCheatSignalRow>,
    pub replay_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdminReviewRequest {
    pub account_id: i64,
    /// Target trust state: `"clean"`, `"watch"`, `"shadow_restricted"`, or `"banned"`.
    pub trust_state: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub run_replay_analysis: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminReviewResponse {
    pub account_id: i64,
    pub trust_state: String,
    pub risk_score: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_report: Option<ReplayAnalysisReport>,
}

pub enum AdminError {
    NotFound,
    Unauthorized,
    BadRequest(String),
    Internal,
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "not_found", "message": "Not found." })),
            )
                .into_response(),
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "unauthorized", "message": "Invalid admin token." })),
            )
                .into_response(),
            Self::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "bad_request", "message": msg })),
            )
                .into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "internal_error", "message": "Internal server error." })),
            )
                .into_response(),
        }
    }
}

fn require_admin_token(state: &AppState, headers: &HeaderMap) -> Result<(), AdminError> {
    let Some(expected) = state.config.anticheat.admin_token.as_deref() else {
        return Err(AdminError::NotFound);
    };
    if expected.is_empty() {
        return Err(AdminError::NotFound);
    }
    let Some(raw) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
        return Err(AdminError::Unauthorized);
    };
    let Some(provided) = raw.strip_prefix("Bearer ").map(str::trim) else {
        return Err(AdminError::Unauthorized);
    };
    let provided_digest = Sha256::digest(provided.as_bytes());
    let expected_digest = Sha256::digest(expected.as_bytes());
    if bool::from(provided_digest.as_slice().ct_eq(expected_digest.as_slice())) {
        Ok(())
    } else {
        Err(AdminError::Unauthorized)
    }
}

/// `GET /api/admin/anticheat/flagged`
pub async fn admin_list_flagged_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<FlaggedAccountRow>>, AdminError> {
    require_admin_token(&state, &headers)?;
    let rows = state
        .db
        .call(|conn| {
            conn.query_map(
                "SELECT t.account_id, a.public_id, a.nickname, t.trust_state,
                        t.risk_score, t.ai_zscore_x100, t.flagged_reason, t.updated_at
                 FROM account_trust t
                 INNER JOIN accounts a ON a.id = t.account_id
                 WHERE t.trust_state != 'clean' OR t.risk_score > 0
                 ORDER BY t.risk_score DESC, t.updated_at DESC
                 LIMIT 100;",
                db_params![],
                |r| {
                    Ok(FlaggedAccountRow {
                        account_id: r.get(0)?,
                        public_id: r.get(1)?,
                        nickname: r.get(2)?,
                        trust_state: r.get(3)?,
                        risk_score: r.get(4)?,
                        ai_zscore_x100: r.get(5)?,
                        flagged_reason: r.get(6)?,
                        updated_at: r.get(7)?,
                    })
                },
            )
        })
        .await
        .map_err(|_| AdminError::Internal)?;
    Ok(Json(rows))
}

/// `GET /api/admin/anticheat/account/{id}`
pub async fn admin_account_detail_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(account_id): Path<i64>,
) -> Result<Json<AdminAccountDetailResponse>, AdminError> {
    require_admin_token(&state, &headers)?;
    let detail = state
        .db
        .call(move |conn| {
            let acct: Option<FlaggedAccountRow> = conn
                .query_row(
                    "SELECT a.id, a.public_id, a.nickname,
                            COALESCE(t.trust_state, 'clean'),
                            COALESCE(t.risk_score, 0),
                            COALESCE(t.ai_zscore_x100, 0),
                            COALESCE(t.flagged_reason, ''),
                            COALESCE(t.updated_at, a.created_at)
                     FROM accounts a
                     LEFT JOIN account_trust t ON t.account_id = a.id
                     WHERE a.id = ?1;",
                    db_params![account_id],
                    |r| {
                        Ok(FlaggedAccountRow {
                            account_id: r.get(0)?,
                            public_id: r.get(1)?,
                            nickname: r.get(2)?,
                            trust_state: r.get(3)?,
                            risk_score: r.get(4)?,
                            ai_zscore_x100: r.get(5)?,
                            flagged_reason: r.get(6)?,
                            updated_at: r.get(7)?,
                        })
                    },
                )
                .optional()?;
            let Some(account) = acct else {
                return Ok(None);
            };
            let recent_signals = conn.query_map(
                "SELECT id, match_id, signal_type, severity, detail_json, created_at
                 FROM anticheat_signals
                 WHERE account_id = ?1
                 ORDER BY created_at DESC, id DESC
                 LIMIT 50;",
                db_params![account_id],
                |r| {
                    Ok(AntiCheatSignalRow {
                        id: r.get(0)?,
                        match_id: r.get(1)?,
                        signal_type: r.get(2)?,
                        severity: r.get(3)?,
                        detail_json: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )?;
            let replay_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM match_replays
                 WHERE p1_account_id = ?1 OR p2_account_id = ?1;",
                db_params![account_id],
                |r| r.get(0),
            )?;
            Ok(Some(AdminAccountDetailResponse {
                account,
                recent_signals,
                replay_count,
            }))
        })
        .await
        .map_err(|_| AdminError::Internal)?;

    detail.map(Json).ok_or(AdminError::NotFound)
}

/// `POST /api/admin/anticheat/review`
pub async fn admin_review_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AdminReviewRequest>,
) -> Result<Json<AdminReviewResponse>, AdminError> {
    require_admin_token(&state, &headers)?;
    let normalized = payload.trust_state.trim().to_ascii_lowercase();
    if !matches!(
        normalized.as_str(),
        TRUST_CLEAN | TRUST_WATCH | TRUST_SHADOW_RESTRICTED | TRUST_BANNED
    ) {
        return Err(AdminError::BadRequest(
            "trust_state must be one of clean, watch, shadow_restricted, banned.".to_string(),
        ));
    }

    let account_id = payload.account_id;
    let account_exists: bool = state
        .db
        .call(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT 1 FROM accounts WHERE id = ?1;",
                    db_params![account_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false))
        })
        .await
        .map_err(|_| AdminError::Internal)?;
    if !account_exists {
        return Err(AdminError::NotFound);
    }

    let replay_report = if payload.run_replay_analysis {
        Some(
            analyze_account_replays(&state.db, account_id)
                .await
                .map_err(|_| AdminError::Internal)?,
        )
    } else {
        None
    };

    let now = unix_now_secs();
    let reason = payload.reason.trim().to_string();
    let target_state = normalized.clone();

    let (final_state, risk_score) = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let exists: bool = tx
                .query_row(
                    "SELECT 1 FROM accounts WHERE id = ?1;",
                    db_params![account_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !exists {
                return Ok(None);
            }
            let new_risk = if target_state == TRUST_CLEAN {
                tx.execute(
                    "DELETE FROM anticheat_signals WHERE account_id = ?1;",
                    db_params![account_id],
                )?;
                0_i64
            } else {
                let current_risk = tx
                    .query_row(
                        "SELECT risk_score FROM account_trust WHERE account_id = ?1;",
                        db_params![account_id],
                        |r| r.get::<i64>(0),
                    )
                    .optional()?
                    .unwrap_or(0);
                let floor_risk = match target_state.as_str() {
                    TRUST_WATCH => RISK_THRESHOLD_WATCH,
                    TRUST_SHADOW_RESTRICTED => RISK_THRESHOLD_SHADOW,
                    _ => current_risk,
                };
                if floor_risk > current_risk {
                    insert_signal_in_tx(
                        &tx,
                        account_id,
                        None,
                        "admin_review_override",
                        floor_risk,
                        &serde_json::json!({
                            "target_state": target_state,
                            "reason": reason
                        }),
                        now,
                    )?;
                }
                current_risk.max(floor_risk)
            };
            tx.execute(
                "INSERT INTO account_trust (
                    account_id, trust_state, risk_score, ai_zscore_x100, flagged_reason,
                    last_ip_hash, last_subnet_hash, last_analyzed_at, updated_at
                 ) VALUES (?1, ?2, ?3, 0, ?4, '', '', 0, ?5)
                 ON CONFLICT(account_id) DO UPDATE SET
                    trust_state = excluded.trust_state,
                    risk_score = excluded.risk_score,
                    flagged_reason = excluded.flagged_reason,
                    updated_at = excluded.updated_at;",
                db_params![account_id, target_state, new_risk, reason, now],
            )?;
            if target_state == TRUST_BANNED {
                tx.execute(
                    "DELETE FROM sessions WHERE account_id = ?1;",
                    db_params![account_id],
                )?;
            }
            tx.commit()?;
            Ok(Some((target_state, new_risk)))
        })
        .await
        .map_err(|_| AdminError::Internal)?
        .ok_or(AdminError::NotFound)?;

    if final_state == TRUST_BANNED {
        state.lobby.disconnect_account(account_id);
    }

    // Also cache-bust today's key reference cleanly.
    let _ = today_daily_key();

    Ok(Json(AdminReviewResponse {
        account_id,
        trust_state: final_state,
        risk_score,
        replay_report,
    }))
}

/// Helper to bucketize live queue counts so queue-snipers cannot watch exact `0 -> 1` transitions.
pub fn queue_activity_bucket(size: usize) -> (&'static str, usize) {
    match size {
        0 | 1 => ("quiet", 0),
        2..=4 => ("active", 2),
        _ => ("busy", 5),
    }
}

/// Suppresses unused import warnings for `HashMap` if refactored later.
#[allow(dead_code)]
fn _unused_map_guard(_: &HashMap<i64, i64>) {}
