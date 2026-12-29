//! Unique, unrecoverable secret-key-only authentication for `pokestone-server`.
//!
//! Security invariants:
//! - Accounts authenticate exclusively via `pkst_<public_id_12>_<secret_64hex>`.
//! - Only `public_id`, random 256-bit `salt`, and salted SHA-256 `secret_hash` are persisted.
//! - Plaintext secret keys are returned **exactly once** on registration and are NEVER stored or logged.
//! - Secret verification uses `subtle::ConstantTimeEq` to avoid timing side-channels.
//! - Zero password reset, email recovery, or secret regeneration endpoints exist.

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    extract::{connect_info::MockConnectInfo, ConnectInfo, FromRequestParts, State},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rand::{rngs::OsRng, RngCore};
use crate::db::{DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::AppState;

/// Canonical slugs for the 9 playable Pokemon starter classes.
pub const VALID_STARTER_CLASSES: [&str; 9] = [
    "esper",
    "steel_rock",
    "fire",
    "electric",
    "fairy",
    "dark_poison",
    "water",
    "ghost",
    "grass",
];

const SECRET_HASH_DOMAIN: &[u8] = b"pokestone:secret:v1:";
const SESSION_HASH_DOMAIN: &[u8] = b"pokestone:session:v1:";

/// Sliding-window rate limiter configuration.
#[derive(Debug, Clone, Copy)]
pub struct RateLimitConfig {
    pub register_max: usize,
    pub register_window_secs: u64,
    pub login_max: usize,
    pub window_secs: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            register_max: 1,
            register_window_secs: 30 * 60,
            login_max: 20,
            window_secs: 60,
        }
    }
}

const MAX_RATE_LIMIT_BUCKETS: usize = 10_000;
const PRUNE_EVERY_OPS: u64 = 256;
const PRUNE_MIN_BUCKETS: usize = 256;

#[derive(Default)]
struct RateLimiterState {
    buckets: HashMap<String, (VecDeque<Instant>, Duration)>,
    ops: u64,
}

impl RateLimiterState {
    fn maybe_prune(&mut self, now: Instant) {
        self.ops = self.ops.wrapping_add(1);
        let should_prune = self.buckets.len() >= MAX_RATE_LIMIT_BUCKETS
            || (self.buckets.len() >= PRUNE_MIN_BUCKETS && self.ops % PRUNE_EVERY_OPS == 0);
        if should_prune {
            self.prune_expired(now);
        }
    }

    fn prune_expired(&mut self, now: Instant) {
        self.buckets.retain(|_, (queue, window)| {
            while let Some(&oldest) = queue.front() {
                if now.saturating_duration_since(oldest) >= *window {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            !queue.is_empty()
        });

        // Hard memory cap against high-cardinality flood attacks: evict oldest active buckets.
        if self.buckets.len() > MAX_RATE_LIMIT_BUCKETS {
            let mut by_latest: Vec<(String, Instant)> = self
                .buckets
                .iter()
                .filter_map(|(k, (q, _))| q.back().copied().map(|ts| (k.clone(), ts)))
                .collect();
            by_latest.sort_by_key(|(_, ts)| *ts);
            let remove_count = self.buckets.len() - (MAX_RATE_LIMIT_BUCKETS / 2);
            for (key, _) in by_latest.into_iter().take(remove_count) {
                self.buckets.remove(&key);
            }
        }
    }
}

/// Thread-safe in-memory sliding-window rate limiter keyed by IP and account `public_id`.
#[derive(Clone, Default)]
pub struct SlidingWindowRateLimiter {
    state: Arc<Mutex<RateLimiterState>>,
}

impl SlidingWindowRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if the request is allowed and records the hit; `false` if rate-limited.
    pub fn check_and_record(&self, key: &str, max_requests: usize, window: Duration) -> bool {
        self.try_acquire(key, max_requests, window).is_ok()
    }

    /// Checks whether `key` is currently allowed without recording a hit.
    /// Returns `Err(retry_after)` with the remaining cooldown duration if rate-limited.
    pub fn check(&self, key: &str, max_requests: usize, window: Duration) -> Result<(), Duration> {
        self.check_at(key, max_requests, window, Instant::now())
    }

    /// Attempts to record a hit for `key`.
    /// Returns `Ok(())` if allowed, or `Err(retry_after)` if rate-limited.
    pub fn try_acquire(
        &self,
        key: &str,
        max_requests: usize,
        window: Duration,
    ) -> Result<(), Duration> {
        self.try_acquire_at(key, max_requests, window, Instant::now())
    }

    fn check_at(
        &self,
        key: &str,
        max_requests: usize,
        window: Duration,
        now: Instant,
    ) -> Result<(), Duration> {
        if max_requests == 0 {
            return Err(window);
        }
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.maybe_prune(now);
        let should_remove = {
            let Some((queue, _)) = guard.buckets.get_mut(key) else {
                return Ok(());
            };
            while let Some(&oldest) = queue.front() {
                if now.saturating_duration_since(oldest) >= window {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            if queue.len() >= max_requests {
                let retry_after = queue
                    .front()
                    .map(|&oldest| window.saturating_sub(now.saturating_duration_since(oldest)))
                    .unwrap_or(window);
                return Err(retry_after);
            }
            queue.is_empty()
        };
        if should_remove {
            guard.buckets.remove(key);
        }
        Ok(())
    }

    fn try_acquire_at(
        &self,
        key: &str,
        max_requests: usize,
        window: Duration,
        now: Instant,
    ) -> Result<(), Duration> {
        if max_requests == 0 {
            return Err(window);
        }
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.maybe_prune(now);
        let (queue, stored_window) = guard
            .buckets
            .entry(key.to_string())
            .or_insert_with(|| (VecDeque::new(), window));
        *stored_window = window;
        while let Some(&oldest) = queue.front() {
            if now.saturating_duration_since(oldest) >= window {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= max_requests {
            let retry_after = queue
                .front()
                .map(|&oldest| window.saturating_sub(now.saturating_duration_since(oldest)))
                .unwrap_or(window);
            return Err(retry_after);
        }
        queue.push_back(now);
        Ok(())
    }

    /// Explicitly prunes expired buckets at `now` (primarily for deterministic testing).
    pub fn prune_expired_at(&self, now: Instant) {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.prune_expired(now);
    }

    #[cfg(test)]
    fn bucket_count(&self) -> usize {
        let guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.buckets.len()
    }
}

/// Optional peer socket address extractor that succeeds both when `ConnectInfo<SocketAddr>`
/// is provided (production server) and in `oneshot` unit tests where it is absent.
#[derive(Debug, Clone, Copy)]
pub struct OptionalConnectInfo(pub Option<SocketAddr>);

impl<S: Send + Sync> FromRequestParts<S> for OptionalConnectInfo {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let addr = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0)
            .or_else(|| {
                parts
                    .extensions
                    .get::<MockConnectInfo<SocketAddr>>()
                    .map(|ci| ci.0)
            });
        Ok(Self(addr))
    }
}

/// Public account summary returned by auth endpoints (never includes salt, hash, or secret key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSummary {
    pub id: i64,
    pub public_id: String,
    pub nickname: String,
    pub starter_class: String,
    pub gold: i64,
    #[serde(default)]
    pub dust: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    #[serde(default)]
    pub ranked_rp: i64,
    #[serde(default)]
    pub ranked_wins: i64,
    #[serde(default)]
    pub ranked_losses: i64,
    #[serde(default)]
    pub equipped_title: String,
    #[serde(default)]
    pub equipped_card_back: String,
    #[serde(default)]
    pub equipped_partner_dex_id: u16,
    #[serde(default)]
    pub equipped_partner_shiny: bool,
    #[serde(default)]
    pub claimable_quests_count: i64,
    pub created_at: i64,
}

/// Request payload for `POST /api/auth/register`.
#[derive(Debug, Clone, Deserialize)]
pub struct RegisterRequest {
    pub nickname: String,
    pub starter_class: String,
    #[serde(default)]
    pub pow_challenge: Option<String>,
    #[serde(default)]
    pub pow_nonce: Option<String>,
}

/// Response payload for `POST /api/auth/register`.
/// `secret_key` is returned **exactly once** and is redacted in `Debug`.
#[derive(Clone, Serialize, Deserialize)]
pub struct RegisterResponse {
    pub secret_key: String,
    pub session_token: String,
    pub expires_at: i64,
    pub account: AccountSummary,
}

impl fmt::Debug for RegisterResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisterResponse")
            .field("secret_key", &"[REDACTED]")
            .field("session_token", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .field("account", &self.account)
            .finish()
    }
}

/// Request payload for `POST /api/auth/login`.
/// `secret_key` is redacted in `Debug` so it is never logged.
#[derive(Clone, Deserialize)]
pub struct LoginRequest {
    pub secret_key: String,
}

impl fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginRequest")
            .field("secret_key", &"[REDACTED]")
            .finish()
    }
}

/// Response payload for `POST /api/auth/login` (never includes `secret_key`).
#[derive(Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub session_token: String,
    pub expires_at: i64,
    pub account: AccountSummary,
}

impl fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginResponse")
            .field("session_token", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .field("account", &self.account)
            .finish()
    }
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after_secs: Option<u64>,
}

/// HTTP error type for auth endpoints.
pub struct AuthError {
    status: StatusCode,
    code: &'static str,
    message: String,
    retry_after_secs: Option<u64>,
}

fn retry_after_secs(retry_after: Duration) -> u64 {
    let secs = retry_after.as_secs();
    if retry_after.subsec_nanos() > 0 {
        secs.saturating_add(1)
    } else {
        secs.max(1)
    }
}

fn format_register_cooldown_message(secs_total: u64) -> String {
    let mins = secs_total / 60;
    let secs = secs_total % 60;
    match (mins, secs) {
        (m, 0) if m > 0 => format!("You can start as a new trainer again in {m}m."),
        (m, s) if m > 0 => format!("You can start as a new trainer again in {m}m {s}s."),
        (_, s) => format!("You can start as a new trainer again in {s}s."),
    }
}

impl AuthError {
    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
            retry_after_secs: None,
        }
    }

    fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthorized",
            message: message.into(),
            retry_after_secs: None,
        }
    }

    fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code,
            message: message.into(),
            retry_after_secs: None,
        }
    }

    fn too_many_requests() -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "rate_limited",
            message: "Too many authentication requests; please try again later.".to_string(),
            retry_after_secs: None,
        }
    }

    fn register_rate_limited(retry_after: Duration) -> Self {
        let secs = retry_after_secs(retry_after);
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "rate_limited",
            message: format_register_cooldown_message(secs),
            retry_after_secs: Some(secs),
        }
    }

    fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal_error",
            message: "Internal server error.".to_string(),
            retry_after_secs: None,
        }
    }
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let mut resp = (
            self.status,
            Json(ErrorBody {
                error: self.code,
                message: self.message,
                retry_after_secs: self.retry_after_secs,
            }),
        )
            .into_response();
        if let Some(secs) = self.retry_after_secs {
            if let Ok(val) = header::HeaderValue::from_str(&secs.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
        }
        resp
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Validates and normalizes a starter class against the 9 playable Pokemon classes.
pub fn normalize_starter_class(raw: &str) -> Option<&'static str> {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    VALID_STARTER_CLASSES
        .iter()
        .copied()
        .find(|&class_slug| class_slug == normalized)
}

/// Validates a trainer nickname (2..=24 trimmed characters, no control chars).
pub fn validate_nickname(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let char_count = trimmed.chars().count();
    if !(2..=24).contains(&char_count) {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Parses `pkst_<public_id_12>_<secret_64hex>` into `(normalized_public_id, secret_bytes)`.
/// Leading/trailing whitespace is trimmed and hex digits are accepted case-insensitively.
pub fn parse_secret_key(raw: &str) -> Option<(String, [u8; 32])> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("pkst_")?;
    let mut parts = rest.split('_');
    let public_id = parts.next()?;
    let secret_hex = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if public_id.len() != 12 || !public_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if secret_hex.len() != 64 || !secret_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let decoded = hex::decode(secret_hex).ok()?;
    let secret_bytes: [u8; 32] = decoded.try_into().ok()?;
    Some((public_id.to_ascii_lowercase(), secret_bytes))
}

/// Computes the domain-separated salted SHA-256 hash of a 256-bit secret.
pub fn compute_secret_hash(salt: &[u8; 32], secret: &[u8; 32]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(SECRET_HASH_DOMAIN);
    hasher.update(salt);
    hasher.update(secret);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Verifies a secret against a stored salt and hash using `subtle::ConstantTimeEq`.
pub fn verify_secret_hash(salt: &[u8; 32], secret: &[u8; 32], expected_hash: &[u8; 32]) -> bool {
    let candidate = compute_secret_hash(salt, secret);
    bool::from(candidate.ct_eq(expected_hash))
}

fn generate_session_token() -> (String, String) {
    let mut token_bytes = [0u8; 32];
    OsRng.fill_bytes(&mut token_bytes);
    let token = format!("pksess_{}", hex::encode(token_bytes));
    let token_hash = hash_session_token(&token);
    (token, token_hash)
}

fn hash_session_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(SESSION_HASH_DOMAIN);
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 0b0100_0000;
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || is_cgnat
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(IpAddr::V4(mapped));
            }
            let seg0 = v6.segments()[0];
            let is_ula = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            v6.is_loopback() || v6.is_unspecified() || is_ula || is_link_local
        }
    }
}

/// Extracts the client IP safely against `X-Forwarded-For` spoofing and Cloudflare/Render edge proxies:
/// - If the TCP peer IP is public (direct connection), trust the TCP peer and ignore proxy headers.
/// - Behind a trusted reverse proxy (private/loopback peer or test requests without ConnectInfo):
///   1. Prefer Cloudflare/Render edge headers (`cf-connecting-ip`, `true-client-ip`) which the
///      edge overwrites per request, avoiding misidentifying Cloudflare's public edge IP in XFF.
///   2. Otherwise inspect all `X-Forwarded-For` header lines from right to left, skipping internal
///      proxy hops so a client-spoofed leftmost entry cannot bypass IP rate limiting.
pub(crate) fn extract_client_ip(headers: &HeaderMap, peer_addr: Option<SocketAddr>) -> String {
    if let Some(addr) = peer_addr {
        if !is_non_public_ip(addr.ip()) {
            return addr.ip().to_string();
        }
    }

    for edge_header in ["cf-connecting-ip", "true-client-ip"] {
        if let Some(edge_ip) = headers
            .get(edge_header)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .and_then(|s| s.parse::<IpAddr>().ok())
        {
            return edge_ip.to_string();
        }
    }

    let xff_values: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    if !xff_values.is_empty() {
        let mut rightmost_valid: Option<IpAddr> = None;
        for header_val in xff_values.into_iter().rev() {
            for part in header_val.rsplit(',').map(str::trim) {
                if let Ok(ip) = part.parse::<IpAddr>() {
                    if rightmost_valid.is_none() {
                        rightmost_valid = Some(ip);
                    }
                    if !is_non_public_ip(ip) {
                        return ip.to_string();
                    }
                }
            }
        }
        if let Some(ip) = rightmost_valid {
            return ip.to_string();
        }
    }

    if let Some(real_ip) = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .and_then(|s| s.parse::<IpAddr>().ok())
    {
        return real_ip.to_string();
    }

    if let Some(addr) = peer_addr {
        return addr.ip().to_string();
    }

    "local".to_string()
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = raw.strip_prefix("Bearer ")?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// `POST /api/auth/register`
pub async fn register_handler(
    State(state): State<AppState>,
    OptionalConnectInfo(peer_addr): OptionalConnectInfo,
    headers: HeaderMap,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<RegisterResponse>), AuthError> {
    let client_ip = extract_client_ip(&headers, peer_addr);
    let rate_key = format!("register:{client_ip}");
    let window = Duration::from_secs(state.config.rate_limit.register_window_secs);
    if let Err(retry_after) =
        state
            .rate_limiter
            .check(&rate_key, state.config.rate_limit.register_max, window)
    {
        return Err(AuthError::register_rate_limited(retry_after));
    }

    let nickname = validate_nickname(&payload.nickname).ok_or_else(|| {
        AuthError::bad_request(
            "invalid_nickname",
            "Nickname must be 2 to 24 characters with no control characters.",
        )
    })?;

    let starter_class = normalize_starter_class(&payload.starter_class).ok_or_else(|| {
        AuthError::bad_request(
            "invalid_starter_class",
            "Starter class must be one of the 9 playable Pokemon classes.",
        )
    })?;

    if state.config.anticheat.register_pow_bits > 0 {
        let valid_pow = match (payload.pow_challenge.as_deref(), payload.pow_nonce.as_deref()) {
            (Some(challenge), Some(nonce)) => crate::anticheat::verify_pow_solution(
                &state.config.anticheat.hmac_secret,
                state.config.anticheat.register_pow_bits,
                challenge,
                nonce,
            ),
            _ => false,
        };
        if !valid_pow {
            return Err(AuthError::bad_request(
                "invalid_pow_challenge",
                "Valid registration Proof-of-Work challenge solution is required.",
            ));
        }
        if let Some(challenge) = payload.pow_challenge.as_deref().map(str::trim) {
            let now = unix_now_secs();
            let expires_at = challenge
                .split('.')
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(now + 300);
            let mut spent = state
                .spent_pow_challenges
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            spent.retain(|_, &mut exp| exp > now);
            if spent.len() >= 10_000 {
                spent.clear();
            }
            if spent.contains_key(challenge) {
                return Err(AuthError::bad_request(
                    "invalid_pow_challenge",
                    "Registration Proof-of-Work challenge has already been used.",
                ));
            }
            spent.insert(challenge.to_string(), expires_at);
        }
    }

    if let Err(retry_after) = state.rate_limiter.try_acquire(
        &rate_key,
        state.config.rate_limit.register_max,
        window,
    ) {
        return Err(AuthError::register_rate_limited(retry_after));
    }

    let mut public_id_bytes = [0u8; 6];
    let mut secret_bytes = [0u8; 32];
    let mut salt_bytes = [0u8; 32];
    OsRng.fill_bytes(&mut public_id_bytes);
    OsRng.fill_bytes(&mut secret_bytes);
    OsRng.fill_bytes(&mut salt_bytes);

    let public_id = hex::encode(public_id_bytes);
    let secret_hex = hex::encode(secret_bytes);
    let salt_hex = hex::encode(salt_bytes);
    let secret_hash_bytes = compute_secret_hash(&salt_bytes, &secret_bytes);
    let secret_hash_hex = hex::encode(secret_hash_bytes);

    let secret_key = format!("pkst_{public_id}_{secret_hex}");
    let (session_token, session_token_hash) = generate_session_token();

    let now = unix_now_secs();
    let expires_at = now + state.config.session_ttl_secs as i64;

    let public_id_db = public_id.clone();
    let nickname_db = nickname.clone();
    let starter_class_db = starter_class.to_string();

    let account = state
        .db
        .call(move |conn| {
            let tx = conn.transaction()?;
            let account_id: i64 = tx.query_row(
                "INSERT INTO accounts (
                    public_id, nickname, starter_class, salt, secret_hash,
                    gold, welcome_packs_remaining, pity_counter, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 8, 0, ?6)
                RETURNING id;",
                db_params![
                    public_id_db,
                    nickname_db,
                    starter_class_db,
                    salt_hex,
                    secret_hash_hex,
                    now
                ],
                |r| r.get(0),
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE expires_at <= ?1;",
                db_params![now],
            )?;
            tx.execute(
                "INSERT INTO sessions (token_hash, account_id, expires_at, created_at)
                 VALUES (?1, ?2, ?3, ?4);",
                db_params![session_token_hash, account_id, expires_at, now],
            )?;
            tx.commit()?;

            let default_partner_dex =
                crate::cosmetics::default_partner_dex_for_starter_slug(&starter_class_db);
            Ok(AccountSummary {
                id: account_id,
                public_id: public_id_db,
                nickname: nickname_db,
                starter_class: starter_class_db,
                gold: 0,
                dust: 0,
                welcome_packs_remaining: 8,
                pity_counter: 0,
                ranked_rp: 1000,
                ranked_wins: 0,
                ranked_losses: 0,
                equipped_title: String::new(),
                equipped_card_back: "classic".to_string(),
                equipped_partner_dex_id: default_partner_dex,
                equipped_partner_shiny: false,
                claimable_quests_count: 0,
                created_at: now,
            })
        })
        .await
        .map_err(|_| AuthError::internal())?;

    tracing::info!(public_id = %account.public_id, starter_class = %account.starter_class, "account registered");

    Ok((
        StatusCode::CREATED,
        Json(RegisterResponse {
            secret_key,
            session_token,
            expires_at,
            account,
        }),
    ))
}

/// `POST /api/auth/login`
pub async fn login_handler(
    State(state): State<AppState>,
    OptionalConnectInfo(peer_addr): OptionalConnectInfo,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<(StatusCode, Json<LoginResponse>), AuthError> {
    let client_ip = extract_client_ip(&headers, peer_addr);
    let window = Duration::from_secs(state.config.rate_limit.window_secs);
    if !state.rate_limiter.check_and_record(
        &format!("login:ip:{client_ip}"),
        state.config.rate_limit.login_max,
        window,
    ) {
        return Err(AuthError::too_many_requests());
    }

    let (public_id, secret_bytes) = parse_secret_key(&payload.secret_key)
        .ok_or_else(|| AuthError::unauthorized("Invalid secret key."))?;

    if !state.rate_limiter.check_and_record(
        &format!("login:acct:{public_id}"),
        state.config.rate_limit.login_max,
        window,
    ) {
        return Err(AuthError::too_many_requests());
    }

    let public_id_owned = public_id;
    let record = state
        .db
        .call(move |conn| {
            conn.query_row(
                "SELECT id, public_id, nickname, starter_class, salt, secret_hash,
                        gold, welcome_packs_remaining, pity_counter, created_at,
                        dust, ranked_rp, ranked_wins, ranked_losses,
                        equipped_title, equipped_card_back,
                        equipped_partner_dex_id, equipped_partner_shiny
                 FROM accounts
                 WHERE public_id = ?1;",
                db_params![public_id_owned],
                |row| {
                    let starter_class: String = row.get(3)?;
                    let stored_partner_dex: i64 = row.get(16)?;
                    let stored_partner_shiny: i64 = row.get(17)?;
                    let equipped_partner_dex_id =
                        crate::cosmetics::resolve_partner_dex(stored_partner_dex, &starter_class);
                    Ok((
                        AccountSummary {
                            id: row.get(0)?,
                            public_id: row.get(1)?,
                            nickname: row.get(2)?,
                            starter_class,
                            gold: row.get(6)?,
                            dust: row.get(10)?,
                            welcome_packs_remaining: row.get(7)?,
                            pity_counter: row.get(8)?,
                            ranked_rp: row.get(11)?,
                            ranked_wins: row.get(12)?,
                            ranked_losses: row.get(13)?,
                            equipped_title: row.get(14)?,
                            equipped_card_back: row.get(15)?,
                            equipped_partner_dex_id,
                            equipped_partner_shiny: stored_partner_shiny != 0,
                            claimable_quests_count: 0,
                            created_at: row.get(9)?,
                        },
                        row.get::<String>(4)?,
                        row.get::<String>(5)?,
                    ))
                },
            )
            .optional()
        })
        .await
        .map_err(|_| AuthError::internal())?;

    let Some((account, salt_hex, stored_hash_hex)) = record else {
        return Err(AuthError::unauthorized("Invalid secret key."));
    };

    let salt_vec = hex::decode(&salt_hex).map_err(|_| AuthError::internal())?;
    let stored_hash_vec = hex::decode(&stored_hash_hex).map_err(|_| AuthError::internal())?;
    let salt_arr: [u8; 32] = salt_vec.try_into().map_err(|_| AuthError::internal())?;
    let stored_hash_arr: [u8; 32] = stored_hash_vec
        .try_into()
        .map_err(|_| AuthError::internal())?;

    if !verify_secret_hash(&salt_arr, &secret_bytes, &stored_hash_arr) {
        return Err(AuthError::unauthorized("Invalid secret key."));
    }

    let trust_state = crate::anticheat::get_account_trust_state(&state.db, account.id).await;
    if trust_state == crate::anticheat::TRUST_BANNED {
        return Err(AuthError::forbidden(
            "account_suspended",
            "This trainer account has been suspended for fair-play violations.",
        ));
    }

    let (session_token, session_token_hash) = generate_session_token();
    let now = unix_now_secs();
    let expires_at = now + state.config.session_ttl_secs as i64;
    let account_id = account.id;

    let mut account = account;
    state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.execute(
                "DELETE FROM sessions WHERE expires_at <= ?1;",
                db_params![now],
            )?;
            tx.execute(
                "INSERT INTO sessions (token_hash, account_id, expires_at, created_at)
                 VALUES (?1, ?2, ?3, ?4);",
                db_params![session_token_hash, account_id, expires_at, now],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
        .map_err(|_| AuthError::internal())?;

    if let Ok(cnt) = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let c = crate::quests::count_claimable_quests_in_tx(&tx, account_id, now)?;
            tx.commit()?;
            Ok(c)
        })
        .await
    {
        account.claimable_quests_count = cnt;
    }

    tracing::info!(public_id = %account.public_id, "account login succeeded");

    Ok((
        StatusCode::OK,
        Json(LoginResponse {
            session_token,
            expires_at,
            account,
        }),
    ))
}

/// Validates a raw session token (used by both HTTP Bearer auth and WS auth handshake),
/// slides its expiry forward when active, and returns the authenticated `AccountSummary`.
pub async fn authenticate_session_token(
    state: &AppState,
    token: &str,
) -> Result<AccountSummary, AuthError> {
    let token = token.trim();
    if token.is_empty() {
        return Err(AuthError::unauthorized("Missing or invalid session token."));
    }
    let token_hash = hash_session_token(token);
    let now = unix_now_secs();
    let ttl = state.config.session_ttl_secs as i64;
    let target_expires_at = now + ttl;
    // Slide session expiry forward at most once per 24 hours (or half TTL for short test TTLs)
    // so active trainers stay signed in without adding a write on every request.
    let refresh_interval = (ttl / 2).min(60 * 60 * 24).max(1);

    let account = state
        .db
        .call(move |conn| {
            let row = conn
                .query_row(
                    "SELECT a.id, a.public_id, a.nickname, a.starter_class,
                            a.gold, a.welcome_packs_remaining, a.pity_counter, a.created_at,
                            a.dust, a.ranked_rp, a.ranked_wins, a.ranked_losses,
                            a.equipped_title, a.equipped_card_back,
                            a.equipped_partner_dex_id, a.equipped_partner_shiny, s.expires_at,
                            COALESCE(tr.trust_state, 'clean')
                     FROM sessions s
                     INNER JOIN accounts a ON a.id = s.account_id
                     LEFT JOIN account_trust tr ON tr.account_id = a.id
                     WHERE s.token_hash = ?1 AND s.expires_at > ?2;",
                    db_params![token_hash, now],
                    |row| {
                        let starter_class: String = row.get(3)?;
                        let stored_partner_dex: i64 = row.get(14)?;
                        let stored_partner_shiny: i64 = row.get(15)?;
                        let equipped_partner_dex_id = crate::cosmetics::resolve_partner_dex(
                            stored_partner_dex,
                            &starter_class,
                        );
                        Ok((
                            AccountSummary {
                                id: row.get(0)?,
                                public_id: row.get(1)?,
                                nickname: row.get(2)?,
                                starter_class,
                                gold: row.get(4)?,
                                dust: row.get(8)?,
                                welcome_packs_remaining: row.get(5)?,
                                pity_counter: row.get(6)?,
                                ranked_rp: row.get(9)?,
                                ranked_wins: row.get(10)?,
                                ranked_losses: row.get(11)?,
                                equipped_title: row.get(12)?,
                                equipped_card_back: row.get(13)?,
                                equipped_partner_dex_id,
                                equipped_partner_shiny: stored_partner_shiny != 0,
                                claimable_quests_count: 0,
                                created_at: row.get(7)?,
                            },
                            row.get::<i64>(16)?,
                            row.get::<String>(17)?,
                        ))
                    },
                )
                .optional()?;

            if let Some((account, current_expires_at, trust_state)) = row {
                if trust_state == crate::anticheat::TRUST_BANNED {
                    return Ok(Err(AuthError::forbidden(
                        "account_suspended",
                        "This trainer account has been suspended for fair-play violations.",
                    )));
                }
                if target_expires_at - current_expires_at >= refresh_interval {
                    let _ = conn.execute(
                        "UPDATE sessions SET expires_at = ?1 WHERE token_hash = ?2;",
                        db_params![target_expires_at, token_hash],
                    );
                }
                Ok(Ok(Some(account)))
            } else {
                Ok(Ok(None))
            }
        })
        .await
        .map_err(|_| AuthError::internal())??;

    account.ok_or_else(|| AuthError::unauthorized("Invalid or expired session token."))
}

/// Validates a Bearer session token and returns the authenticated `AccountSummary`.
pub async fn authenticate_bearer(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AccountSummary, AuthError> {
    let token = extract_bearer_token(headers)
        .ok_or_else(|| AuthError::unauthorized("Missing or invalid Bearer token."))?;
    authenticate_session_token(state, token).await
}

/// `GET /api/auth/me`
pub async fn me_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AccountSummary>, AuthError> {
    let mut account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();
    if let Ok(cnt) = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let c = crate::quests::count_claimable_quests_in_tx(&tx, account_id, now)?;
            tx.commit()?;
            Ok(c)
        })
        .await
    {
        account.claimable_quests_count = cnt;
    }
    Ok(Json(account))
}

/// `POST /api/auth/logout` — revokes the caller's session token server-side and prunes expired rows.
pub async fn logout_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, AuthError> {
    let token = extract_bearer_token(&headers)
        .ok_or_else(|| AuthError::unauthorized("Missing or invalid Bearer token."))?;
    let token_hash = hash_session_token(token);
    let now = unix_now_secs();

    state
        .db
        .call(move |conn| {
            conn.execute(
                "DELETE FROM sessions WHERE token_hash = ?1 OR expires_at <= ?2;",
                db_params![token_hash, now],
            )?;
            Ok(())
        })
        .await
        .map_err(|_| AuthError::internal())?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_limiter_blocks_within_30m_window_and_allows_after_expiry() {
        let limiter = SlidingWindowRateLimiter::new();
        let window = Duration::from_secs(30 * 60);
        let t0 = Instant::now();

        assert!(limiter.try_acquire_at("register:1.2.3.4", 1, window, t0).is_ok());

        let err = limiter
            .check_at("register:1.2.3.4", 1, window, t0 + Duration::from_secs(125))
            .expect_err("should be limited within 30m window");
        assert_eq!(retry_after_secs(err), 30 * 60 - 125);
        assert_eq!(
            format_register_cooldown_message(retry_after_secs(err)),
            "You can start as a new trainer again in 27m 55s."
        );

        assert!(limiter
            .try_acquire_at("register:1.2.3.4", 1, window, t0 + Duration::from_secs(30 * 60))
            .is_ok());
    }

    #[test]
    fn cooldown_message_formats_minutes_and_seconds() {
        assert_eq!(
            format_register_cooldown_message(1800),
            "You can start as a new trainer again in 30m."
        );
        assert_eq!(
            format_register_cooldown_message(61),
            "You can start as a new trainer again in 1m 1s."
        );
        assert_eq!(
            format_register_cooldown_message(45),
            "You can start as a new trainer again in 45s."
        );
    }

    #[test]
    fn rate_limiter_prunes_expired_buckets_to_prevent_unbounded_growth() {
        let limiter = SlidingWindowRateLimiter::new();
        let window = Duration::from_secs(60);
        let t0 = Instant::now();

        for i in 0..50 {
            assert!(limiter
                .try_acquire_at(&format!("login:ip:203.0.113.{i}"), 5, window, t0)
                .is_ok());
        }
        assert_eq!(limiter.bucket_count(), 50);

        limiter.prune_expired_at(t0 + Duration::from_secs(61));
        assert_eq!(limiter.bucket_count(), 0);
    }

    #[test]
    fn extract_client_ip_resists_xff_spoofing_and_prefers_public_peer() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            header::HeaderValue::from_static("1.2.3.4, 203.0.113.9, 10.0.0.5"),
        );

        // Behind private proxy peer: skip internal 10.0.0.5, pick rightmost public 203.0.113.9 (not spoofed 1.2.3.4)
        let proxy_peer: SocketAddr = "10.0.0.2:443".parse().unwrap();
        assert_eq!(extract_client_ip(&headers, Some(proxy_peer)), "203.0.113.9");
        assert_eq!(extract_client_ip(&headers, None), "203.0.113.9");

        // Direct connection from public peer: ignore spoofed X-Forwarded-For completely
        let public_peer: SocketAddr = "198.51.100.44:51234".parse().unwrap();
        assert_eq!(
            extract_client_ip(&headers, Some(public_peer)),
            "198.51.100.44"
        );

        // No proxy headers, loopback peer -> falls back to peer IP
        let empty = HeaderMap::new();
        let loopback_peer: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        assert_eq!(extract_client_ip(&empty, Some(loopback_peer)), "127.0.0.1");
        assert_eq!(extract_client_ip(&empty, None), "local");
    }

    #[test]
    fn parse_secret_key_trims_whitespace_and_normalizes_hex_case() {
        let raw = format!(
            "  pkst_A1B2C3D4E5F6_{} \n",
            "0123456789ABCDEF".repeat(4)
        );
        let (public_id, secret) = parse_secret_key(&raw).expect("valid key");
        assert_eq!(public_id, "a1b2c3d4e5f6");
        assert_eq!(secret.len(), 32);
        assert_eq!(secret[0], 0x01);
        assert_eq!(secret[7], 0xef);
    }
}
