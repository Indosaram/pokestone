use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_server::{
    auth::{AccountSummary, LoginResponse, RateLimitConfig, RegisterResponse},
    build_app_with_config,
    db::Db,
    AppConfig,
};
use rusqlite::Connection;
use serde_json::{json, Value};
use tower::ServiceExt;

fn unique_temp_db_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let pid = std::process::id();
    std::env::temp_dir().join(format!("pokestone_test_{label}_{pid}_{nanos}.sqlite3"))
}

struct TempDbGuard {
    path: PathBuf,
}

impl TempDbGuard {
    fn new(label: &str) -> Self {
        Self {
            path: unique_temp_db_path(label),
        }
    }
}

impl Drop for TempDbGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let wal = PathBuf::from(format!("{}-wal", self.path.display()));
        let shm = PathBuf::from(format!("{}-shm", self.path.display()));
        let _ = std::fs::remove_file(wal);
        let _ = std::fs::remove_file(shm);
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("parse response JSON")
}

fn post_json_with_ip(uri: &str, ip: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", ip)
        .body(Body::from(body.to_string()))
        .expect("build POST request")
}

fn post_json(uri: &str, body: Value) -> Request<Body> {
    post_json_with_ip(uri, "198.51.100.10", body)
}

#[tokio::test]
async fn sqlite_wal_mode_pragmas_and_all_tables_initialized() {
    let guard = TempDbGuard::new("wal_init");
    let _db = Db::open_file(&guard.path).expect("open file-backed sqlite db");

    let raw = Connection::open(&guard.path).expect("open raw sqlite connection");
    let journal_mode: String = raw
        .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
        .expect("query journal_mode");
    assert_eq!(journal_mode.to_lowercase(), "wal");

    let expected_tables = [
        "accounts",
        "sessions",
        "collection",
        "decks",
        "pack_openings",
        "matches",
        "quests",
    ];
    for table in expected_tables {
        let count: i64 = raw
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1;",
                [table],
                |row| row.get(0),
            )
            .expect("query sqlite_master");
        assert_eq!(count, 1, "expected table '{table}' to exist");
    }
}

#[tokio::test]
async fn register_returns_unique_secret_key_and_db_contains_zero_plaintext_secret() {
    let guard = TempDbGuard::new("register_no_plaintext");
    let db = Db::open_file(&guard.path).expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    let resp1 = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Red", "starter_class": "fire" }),
        ))
        .await
        .expect("register 1");
    assert_eq!(resp1.status(), StatusCode::CREATED);
    let reg1: RegisterResponse = read_json(resp1).await;

    let resp2 = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "198.51.100.11",
            json!({ "nickname": "Misty", "starter_class": "water" }),
        ))
        .await
        .expect("register 2");
    assert_eq!(resp2.status(), StatusCode::CREATED);
    let reg2: RegisterResponse = read_json(resp2).await;

    // Verify format: pkst_<public_id_12>_<secret_64hex>
    assert_ne!(reg1.secret_key, reg2.secret_key);
    assert_ne!(reg1.account.public_id, reg2.account.public_id);
    assert_eq!(reg1.account.gold, 0);
    assert_eq!(reg1.account.welcome_packs_remaining, 8);
    assert_eq!(reg1.account.pity_counter, 0);
    assert_eq!(reg1.account.starter_class, "fire");

    let parts: Vec<&str> = reg1.secret_key.split('_').collect();
    assert_eq!(parts.len(), 3, "key must have 3 underscore-separated parts");
    assert_eq!(parts[0], "pkst");
    assert_eq!(parts[1].len(), 12);
    assert_eq!(parts[1], reg1.account.public_id);
    assert_eq!(parts[2].len(), 64);
    assert!(parts[2].chars().all(|c| c.is_ascii_hexdigit()));

    // Raw SQLite inspection: confirm ZERO plaintext secret substrings exist in `accounts`
    let raw = Connection::open(&guard.path).expect("open raw sqlite");
    let mut stmt = raw
        .prepare(
            "SELECT id, public_id, nickname, starter_class, salt, secret_hash FROM accounts;",
        )
        .expect("prepare raw select");
    let rows: Vec<String> = stmt
        .query_map([], |row| {
            let id: i64 = row.get(0)?;
            let public_id: String = row.get(1)?;
            let nickname: String = row.get(2)?;
            let starter_class: String = row.get(3)?;
            let salt: String = row.get(4)?;
            let secret_hash: String = row.get(5)?;
            Ok(format!(
                "{id}|{public_id}|{nickname}|{starter_class}|{salt}|{secret_hash}"
            ))
        })
        .expect("query accounts")
        .map(|r| r.expect("row"))
        .collect();

    assert_eq!(rows.len(), 2);
    let secret_hex_1 = parts[2];
    let secret_hex_2 = reg2.secret_key.split('_').nth(2).expect("secret part 2");
    for row_dump in &rows {
        assert!(
            !row_dump.contains(&reg1.secret_key),
            "full secret_key 1 must never appear in DB"
        );
        assert!(
            !row_dump.contains(secret_hex_1),
            "raw secret hex 1 must never appear in DB"
        );
        assert!(
            !row_dump.contains(&secret_hex_1[..16]),
            "raw secret prefix 1 must never appear in DB"
        );
        assert!(
            !row_dump.contains(&reg2.secret_key),
            "full secret_key 2 must never appear in DB"
        );
        assert!(
            !row_dump.contains(secret_hex_2),
            "raw secret hex 2 must never appear in DB"
        );
    }
}

#[tokio::test]
async fn register_validates_nickname_and_all_nine_starter_classes() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(
        db,
        AppConfig {
            rate_limit: RateLimitConfig {
                register_max: 50,
                login_max: 50,
                window_secs: 60,
                ..RateLimitConfig::default()
            },
            ..AppConfig::default()
        },
    );

    // Invalid starter class -> 400
    let bad_class = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Ash", "starter_class": "dragon" }),
        ))
        .await
        .expect("bad class req");
    assert_eq!(bad_class.status(), StatusCode::BAD_REQUEST);

    // Empty / too-short nickname -> 400
    let bad_nick = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": " ", "starter_class": "fire" }),
        ))
        .await
        .expect("bad nick req");
    assert_eq!(bad_nick.status(), StatusCode::BAD_REQUEST);

    // All 9 starter classes succeed
    let classes = [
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
    for (idx, class_name) in classes.iter().enumerate() {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/auth/register",
                json!({ "nickname": format!("Trainer{idx}"), "starter_class": class_name }),
            ))
            .await
            .expect("register class");
        assert_eq!(
            resp.status(),
            StatusCode::CREATED,
            "class {class_name} should be accepted"
        );
    }
}

#[tokio::test]
async fn login_succeeds_with_valid_key_and_rejects_one_bit_mutated_or_malformed_key() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(
        db,
        AppConfig {
            rate_limit: RateLimitConfig {
                register_max: 20,
                login_max: 20,
                window_secs: 60,
                ..RateLimitConfig::default()
            },
            ..AppConfig::default()
        },
    );

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Sabrina", "starter_class": "esper" }),
        ))
        .await
        .expect("register");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg: RegisterResponse = read_json(reg_resp).await;

    // Valid login succeeds
    let login_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": reg.secret_key }),
        ))
        .await
        .expect("valid login");
    assert_eq!(login_resp.status(), StatusCode::OK);
    let login_body: Value = read_json(login_resp).await;
    assert!(
        login_body.get("secret_key").is_none(),
        "login response must never include secret_key"
    );
    let parsed_login: LoginResponse =
        serde_json::from_value(login_body).expect("deserialize LoginResponse");
    assert_eq!(parsed_login.account.public_id, reg.account.public_id);
    assert!(!parsed_login.session_token.is_empty());

    // 1-bit mutated secret key -> 401
    let mut mutated = reg.secret_key.clone();
    let last_char = mutated.pop().expect("non-empty key");
    let last_nibble = last_char.to_digit(16).expect("hex digit") as u8;
    let flipped_nibble = last_nibble ^ 0x01; // flip exactly 1 bit
    let flipped_char = std::char::from_digit(flipped_nibble as u32, 16).expect("hex char");
    mutated.push(flipped_char);
    assert_ne!(mutated, reg.secret_key);

    let mutated_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": mutated }),
        ))
        .await
        .expect("mutated login");
    assert_eq!(mutated_resp.status(), StatusCode::UNAUTHORIZED);

    // Malformed keys -> 401
    for bad_key in [
        "",
        "not_a_key",
        "pkst_short_deadbeef",
        "wrong_0123456789ab_0000000000000000000000000000000000000000000000000000000000000000",
        "pkst_0123456789ab_zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/auth/login",
                json!({ "secret_key": bad_key }),
            ))
            .await
            .expect("malformed login");
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "malformed key '{bad_key}' must return 401"
        );
    }
}

#[tokio::test]
async fn auth_me_works_with_valid_bearer_and_rejects_missing_or_invalid_token() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Steven", "starter_class": "steel_rock" }),
        ))
        .await
        .expect("register");
    let reg: RegisterResponse = read_json(reg_resp).await;

    // Valid Bearer token -> 200 and NO secret_key field
    let me_req = Request::builder()
        .method(Method::GET)
        .uri("/api/auth/me")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", reg.session_token),
        )
        .body(Body::empty())
        .expect("me req");
    let me_resp = app.clone().oneshot(me_req).await.expect("me resp");
    assert_eq!(me_resp.status(), StatusCode::OK);
    let me_json: Value = read_json(me_resp).await;
    assert!(
        me_json.get("secret_key").is_none(),
        "/api/auth/me must never return secret_key"
    );
    let summary: AccountSummary =
        serde_json::from_value(me_json).expect("deserialize AccountSummary");
    assert_eq!(summary.public_id, reg.account.public_id);
    assert_eq!(summary.nickname, "Steven");
    assert_eq!(summary.starter_class, "steel_rock");

    // Missing Authorization header -> 401
    let no_auth = Request::builder()
        .method(Method::GET)
        .uri("/api/auth/me")
        .body(Body::empty())
        .expect("no auth req");
    let no_auth_resp = app.clone().oneshot(no_auth).await.expect("no auth resp");
    assert_eq!(no_auth_resp.status(), StatusCode::UNAUTHORIZED);

    // Invalid Bearer token -> 401
    let bad_auth = Request::builder()
        .method(Method::GET)
        .uri("/api/auth/me")
        .header(header::AUTHORIZATION, "Bearer invalid_token_123")
        .body(Body::empty())
        .expect("bad auth req");
    let bad_auth_resp = app.clone().oneshot(bad_auth).await.expect("bad auth resp");
    assert_eq!(bad_auth_resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rate_limiter_triggers_429_after_threshold_on_register_and_login() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(
        db,
        AppConfig {
            rate_limit: RateLimitConfig {
                register_max: 2,
                register_window_secs: 60,
                login_max: 3,
                window_secs: 60,
            },
            ..AppConfig::default()
        },
    );

    // 2 registers succeed, 3rd returns 429
    let r1 = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "UserOne", "starter_class": "electric" }),
        ))
        .await
        .expect("r1");
    assert_eq!(r1.status(), StatusCode::CREATED);
    let reg: RegisterResponse = read_json(r1).await;

    let r2 = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "UserTwo", "starter_class": "grass" }),
        ))
        .await
        .expect("r2");
    assert_eq!(r2.status(), StatusCode::CREATED);

    let r3 = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "UserThree", "starter_class": "ghost" }),
        ))
        .await
        .expect("r3");
    assert_eq!(r3.status(), StatusCode::TOO_MANY_REQUESTS);

    // 3 logins allowed, 4th returns 429
    for _ in 0..3 {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/auth/login",
                json!({ "secret_key": reg.secret_key }),
            ))
            .await
            .expect("login attempt");
        assert_eq!(resp.status(), StatusCode::OK);
    }

    let r4 = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": reg.secret_key }),
        ))
        .await
        .expect("login 4th");
    assert_eq!(r4.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn zero_recovery_or_reset_routes_exist() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    for (method, path) in [
        (Method::POST, "/api/auth/reset"),
        (Method::POST, "/api/auth/recover"),
        (Method::POST, "/api/auth/forgot"),
        (Method::GET, "/api/auth/reset"),
        (Method::GET, "/api/auth/recover"),
        (Method::GET, "/api/auth/forgot"),
        (Method::POST, "/api/auth/regenerate"),
    ] {
        let req = Request::builder()
            .method(method.clone())
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .expect("build req");
        let resp = app.clone().oneshot(req).await.expect("send req");
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "forbidden recovery route {method} {path} must return 404"
        );
    }
}

#[tokio::test]
async fn default_session_ttl_is_30_days_for_register_and_login() {
    const THIRTY_DAYS_SECS: i64 = 60 * 60 * 24 * 30;

    let config = AppConfig::default();
    assert_eq!(config.session_ttl_secs, THIRTY_DAYS_SECS as u64);

    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, config);

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Lance", "starter_class": "fire" }),
        ))
        .await
        .expect("register");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg: RegisterResponse = read_json(reg_resp).await;
    assert_eq!(reg.expires_at - reg.account.created_at, THIRTY_DAYS_SECS);

    let before_login = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_secs() as i64;
    let login_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": reg.secret_key }),
        ))
        .await
        .expect("login");
    let after_login = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_secs() as i64;
    assert_eq!(login_resp.status(), StatusCode::OK);
    let login: LoginResponse = read_json(login_resp).await;
    assert!(
        login.expires_at >= before_login + THIRTY_DAYS_SECS
            && login.expires_at <= after_login + THIRTY_DAYS_SECS,
        "login expires_at {} should be 30 days after login window [{}, {}]",
        login.expires_at,
        before_login + THIRTY_DAYS_SECS,
        after_login + THIRTY_DAYS_SECS
    );
}

#[tokio::test]
async fn default_register_limit_allows_once_per_30_minutes_per_ip_with_remaining_time() {
    let config = AppConfig::default();
    assert_eq!(config.rate_limit.register_max, 1);
    assert_eq!(config.rate_limit.register_window_secs, 30 * 60);
    assert_eq!(config.rate_limit.login_max, 20);
    assert_eq!(config.rate_limit.window_secs, 60);

    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, config);

    // Invalid nickname must NOT consume the 30-minute registration slot
    let bad = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "203.0.113.5",
            json!({ "nickname": "A", "starter_class": "fire" }),
        ))
        .await
        .expect("bad register");
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // First valid registration from IP succeeds
    let first = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "203.0.113.5",
            json!({ "nickname": "RedOne", "starter_class": "fire" }),
        ))
        .await
        .expect("first register");
    assert_eq!(first.status(), StatusCode::CREATED);

    // Immediate second registration from the same IP is blocked with remaining wait time
    let second = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "203.0.113.5",
            json!({ "nickname": "RedTwo", "starter_class": "water" }),
        ))
        .await
        .expect("second register");
    assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_header: u64 = second
        .headers()
        .get(header::RETRY_AFTER)
        .expect("Retry-After header")
        .to_str()
        .expect("utf8 header")
        .parse()
        .expect("numeric Retry-After");
    assert!((1790..=1800).contains(&retry_header));

    let body: Value = read_json(second).await;
    assert_eq!(body["error"], "rate_limited");
    let retry_secs = body["retry_after_secs"].as_u64().expect("retry_after_secs");
    assert_eq!(retry_secs, retry_header);
    let msg = body["message"].as_str().expect("message");
    assert!(
        msg.starts_with("You can start as a new trainer again in "),
        "unexpected cooldown message: {msg}"
    );

    // A different IP is still allowed immediately
    let other_ip = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "203.0.113.6",
            json!({ "nickname": "BlueOne", "starter_class": "water" }),
        ))
        .await
        .expect("other ip register");
    assert_eq!(other_ip.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn logout_revokes_session_token_immediately_and_requires_bearer() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Cynthia", "starter_class": "esper" }),
        ))
        .await
        .expect("register");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg: RegisterResponse = read_json(reg_resp).await;

    // Missing bearer on logout -> 401
    let no_auth_logout = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/logout")
        .body(Body::empty())
        .expect("no auth logout");
    let no_auth_resp = app.clone().oneshot(no_auth_logout).await.expect("logout");
    assert_eq!(no_auth_resp.status(), StatusCode::UNAUTHORIZED);

    // Valid logout -> 204 No Content
    let logout_req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/logout")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", reg.session_token),
        )
        .body(Body::empty())
        .expect("logout req");
    let logout_resp = app.clone().oneshot(logout_req).await.expect("logout");
    assert_eq!(logout_resp.status(), StatusCode::NO_CONTENT);

    // Previously valid session token must now be rejected on /api/auth/me
    let me_after = Request::builder()
        .method(Method::GET)
        .uri("/api/auth/me")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", reg.session_token),
        )
        .body(Body::empty())
        .expect("me req");
    let me_resp = app.clone().oneshot(me_after).await.expect("me resp");
    assert_eq!(me_resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_accepts_trimmed_uppercase_secret_key_and_sets_no_store_security_headers() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Brock", "starter_class": "steel_rock" }),
        ))
        .await
        .expect("register");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    assert_eq!(
        reg_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        reg_resp
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        reg_resp
            .headers()
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        reg_resp
            .headers()
            .get(header::REFERRER_POLICY)
            .and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );
    let reg: RegisterResponse = read_json(reg_resp).await;

    // Uppercase hex parts + surrounding whitespace must still authenticate
    let suffix = reg.secret_key.strip_prefix("pkst_").expect("pkst_ prefix");
    let padded_upper = format!("  pkst_{}  ", suffix.to_ascii_uppercase());
    let login_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": padded_upper }),
        ))
        .await
        .expect("login");
    assert_eq!(login_resp.status(), StatusCode::OK);
    assert_eq!(
        login_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn xff_spoofing_cannot_bypass_register_rate_limit() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db, AppConfig::default());

    let first = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "1.1.1.1, 203.0.113.20, 10.0.0.8",
            json!({ "nickname": "SpoofOne", "starter_class": "fire" }),
        ))
        .await
        .expect("first");
    assert_eq!(first.status(), StatusCode::CREATED);

    // Changing only the spoofed leftmost IP while proxy appends the same real client IP -> 429
    let second = app
        .clone()
        .oneshot(post_json_with_ip(
            "/api/auth/register",
            "9.9.9.9, 203.0.113.20, 10.0.0.9",
            json!({ "nickname": "SpoofTwo", "starter_class": "water" }),
        ))
        .await
        .expect("second");
    assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn sliding_session_extends_expiry_and_expired_sessions_are_pruned() {
    let guard = TempDbGuard::new("sliding_and_prune");
    let db = Db::open_file(&guard.path).expect("open db");
    let app = build_app_with_config(
        db,
        AppConfig {
            session_ttl_secs: 60 * 60 * 24 * 30,
            ..AppConfig::default()
        },
    );

    let reg_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": "Erika", "starter_class": "grass" }),
        ))
        .await
        .expect("register");
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg: RegisterResponse = read_json(reg_resp).await;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;

    // Backdate active session by 2 days (still valid, past 24h refresh threshold) and insert an expired row
    {
        let raw = Connection::open(&guard.path).expect("open raw sqlite");
        let two_days_ago_exp = now + (60 * 60 * 24 * 28);
        raw.execute(
            "UPDATE sessions SET expires_at = ?1;",
            [two_days_ago_exp],
        )
        .expect("backdate session");
        raw.execute(
            "INSERT INTO sessions (token_hash, account_id, expires_at, created_at)
             VALUES ('expired_dummy_hash', ?1, ?2, ?3);",
            [reg.account.id, now - 10, now - 100],
        )
        .expect("insert expired row");
    }

    // Calling /api/auth/me should slide the active session expiry back up toward +30 days
    let me_req = Request::builder()
        .method(Method::GET)
        .uri("/api/auth/me")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", reg.session_token),
        )
        .body(Body::empty())
        .expect("me req");
    let me_resp = app.clone().oneshot(me_req).await.expect("me resp");
    assert_eq!(me_resp.status(), StatusCode::OK);

    {
        let raw = Connection::open(&guard.path).expect("open raw sqlite");
        let new_exp: i64 = raw
            .query_row(
                "SELECT expires_at FROM sessions WHERE token_hash != 'expired_dummy_hash';",
                [],
                |r| r.get(0),
            )
            .expect("query new_exp");
        assert!(
            new_exp >= now + (60 * 60 * 24 * 29),
            "expected sliding expiry near +30d, got {new_exp}"
        );
    }

    // Logging in should prune the expired row
    let login_resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "secret_key": reg.secret_key }),
        ))
        .await
        .expect("login");
    assert_eq!(login_resp.status(), StatusCode::OK);

    let raw = Connection::open(&guard.path).expect("open raw sqlite");
    let expired_remaining: i64 = raw
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE token_hash = 'expired_dummy_hash';",
            [],
            |r| r.get(0),
        )
        .expect("count expired");
    assert_eq!(expired_remaining, 0);
}

#[tokio::test]
async fn cors_blocks_untrusted_origin_and_allows_configured_origin() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(
        db,
        AppConfig {
            cors_allowed_origins: Some(vec!["https://pokestone.example".to_string()]),
            ..AppConfig::default()
        },
    );

    let allowed_req = Request::builder()
        .method(Method::GET)
        .uri("/health")
        .header(header::ORIGIN, "https://pokestone.example")
        .body(Body::empty())
        .expect("allowed req");
    let allowed_resp = app.clone().oneshot(allowed_req).await.expect("allowed");
    assert_eq!(
        allowed_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("https://pokestone.example")
    );

    let blocked_req = Request::builder()
        .method(Method::GET)
        .uri("/health")
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .expect("blocked req");
    let blocked_resp = app.clone().oneshot(blocked_req).await.expect("blocked");
    assert!(blocked_resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());
}

#[tokio::test]
async fn static_ui_assets_require_revalidation_while_hashed_assets_stay_immutable() {
    let dir = std::env::temp_dir().join(format!(
        "pokestone_static_cache_test_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("ui/trainers")).expect("create ui/trainers");
    std::fs::create_dir_all(dir.join("assets")).expect("create assets");
    std::fs::create_dir_all(dir.join("boards")).expect("create boards");
    std::fs::write(dir.join("index.html"), "<!doctype html>").expect("write index");
    std::fs::write(dir.join("ui/trainers/Fire.webp"), b"webp").expect("write portrait");
    std::fs::write(dir.join("assets/app-abc123.js"), b"console.log(1)").expect("write bundle");
    std::fs::write(dir.join("boards/test.webp"), b"board").expect("write board");

    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(
        db,
        AppConfig {
            static_dir: Some(dir.clone()),
            ..AppConfig::default()
        },
    );

    let ui_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/ui/trainers/Fire.webp?v=2")
                .body(Body::empty())
                .expect("ui req"),
        )
        .await
        .expect("ui resp");
    assert_eq!(ui_resp.status(), StatusCode::OK);
    assert_eq!(
        ui_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, no-cache")
    );

    let asset_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/assets/app-abc123.js")
                .body(Body::empty())
                .expect("asset req"),
        )
        .await
        .expect("asset resp");
    assert_eq!(asset_resp.status(), StatusCode::OK);
    assert_eq!(
        asset_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, max-age=31536000, immutable")
    );

    let board_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/boards/test.webp")
                .body(Body::empty())
                .expect("board req"),
        )
        .await
        .expect("board resp");
    assert_eq!(board_resp.status(), StatusCode::OK);
    assert_eq!(
        board_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, max-age=86400")
    );

    let _ = std::fs::remove_dir_all(&dir);
}
