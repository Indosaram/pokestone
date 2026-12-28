//! Integration tests for Pokestone Expansion systems:
//! - Daily Seed Battle Tower (shared deterministic seed + daily leaderboard)
//! - Campfire Strategic Nodes (Deck Trim & Shiny Forge +1/+1)
//! - Multi-Region League (Kanto -> Indigo Elite Four unlock & Inverse Room Master Blue)
//! - Equal-Footing 30-Card Draft Arena (10 rounds -> 7-win payout & free class packs)
//! - Monthly Ranked Season auto-rollover, soft reset & season reward claim
//! - Unlockable Cosmetics (Titles & Card Backs) & Special Rule Room Mutators

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_core::{CardDatabase, DeckEntry, PassiveEffect};
use pokestone_server::{
    arena::{settle_arena_battle, ArenaRunSummary, ArenaStatusResponse},
    auth::{RateLimitConfig, RegisterResponse},
    build_app_with_config,
    cosmetics::CosmeticsResponse,
    db::Db,
    league::{settle_league_match, LeagueDifficulty, LeagueStatusResponse, LEAGUE_BOSSES},
    ranked::{
        ClaimSeasonRewardResponse, LeaderboardResponse, RankedStatusResponse,
    },
    tower::{
        settle_tower_battle, DailyTowerLeaderboardResponse, TowerRunSummary,
    },
    ws::lobby::room_mutators_to_passives,
    AppConfig,
};
use pokestone_server::db::DbQuery;
use pokestone_server::db_params;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn read_json<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("parse JSON")
}

fn post_json(uri: &str, body: Value, bearer: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "198.51.100.88");
    if let Some(t) = bearer {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    b.body(Body::from(body.to_string())).unwrap()
}

fn get_authed(uri: &str, bearer: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .body(Body::empty())
        .unwrap()
}

fn cfg() -> AppConfig {
    AppConfig {
        rate_limit: RateLimitConfig {
            register_max: 500,
            login_max: 500,
            window_secs: 60,
            ..RateLimitConfig::default()
        },
        session_ttl_secs: 3600,
        ..AppConfig::default()
    }
}

async fn register(app: &axum::Router, nick: &str, cls: &str) -> RegisterResponse {
    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": nick, "starter_class": cls }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    read_json(resp).await
}

#[tokio::test]
async fn daily_seed_tower_shares_seed_supports_trim_and_shiny_forge_and_ranks_daily_board() {
    let db = Db::open_in_memory().unwrap();
    let app = build_app_with_config(db.clone(), cfg());
    let p1 = register(&app, "DailyClimberA", "fire").await;
    let p2 = register(&app, "DailyClimberB", "fire").await;

    let run1: TowerRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/start",
                json!({ "hero_class": "fire", "run_kind": "daily" }),
                Some(&p1.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    let run2: TowerRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/start",
                json!({ "hero_class": "fire", "run_kind": "daily" }),
                Some(&p2.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;

    // Both trainers share the exact same daily seed -> identical Floor 1 opponent!
    assert_eq!(run1.run_kind, "daily");
    assert_eq!(run1.daily_key, run2.daily_key);
    assert_eq!(run1.next_opponent_name, run2.next_opponent_name);

    // Clear Floor 1 and use Campfire `forge` to upgrade card index 0 to Shiny!
    settle_tower_battle(&db, p1.account.id, run1.id, 1, true)
        .await
        .unwrap();
    let after_forge: TowerRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/draft",
                json!({
                    "run_id": run1.id,
                    "bucket_index": 0,
                    "relic_index": 0,
                    "camp_action": "forge",
                    "camp_card_index": 0
                }),
                Some(&p1.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(after_forge.shiny_indices, vec![0]);
    assert_eq!(after_forge.deck.len(), 15);

    // Clear Floor 2 and use Campfire `trim` to remove card index 1 (15 - 1 + 3 = 17 cards)!
    settle_tower_battle(&db, p1.account.id, run1.id, 2, true)
        .await
        .unwrap();
    let after_trim: TowerRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/draft",
                json!({
                    "run_id": run1.id,
                    "bucket_index": 0,
                    "relic_index": 0,
                    "camp_action": "trim",
                    "camp_card_index": 1
                }),
                Some(&p1.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(after_trim.deck.len(), 17);
    assert_eq!(after_trim.shiny_indices, vec![0]);

    // Check Daily Seed Leaderboard!
    let daily_lb: DailyTowerLeaderboardResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/tower/daily-leaderboard", &p1.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(daily_lb.entries.len(), 1);
    assert_eq!(daily_lb.entries[0].nickname, "DailyClimberA");
    assert_eq!(daily_lb.entries[0].highest_floor, 2);
}

#[tokio::test]
async fn draft_arena_10_rounds_builds_30_card_deck_and_pays_out_at_7_wins() {
    let db = Db::open_in_memory().unwrap();
    let app = build_app_with_config(db.clone(), cfg());
    let reg = register(&app, "ArenaChamp", "esper").await;

    let mut run: ArenaRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/arena/start",
                json!({ "hero_class": "esper" }),
                Some(&reg.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(run.status, "drafting");
    assert_eq!(run.choices.len(), 3);

    for step in 0..10 {
        run = read_json(
            app.clone()
                .oneshot(post_json(
                    "/api/arena/pick",
                    json!({ "run_id": run.id, "option_index": step % 3 }),
                    Some(&reg.session_token),
                ))
                .await
                .unwrap(),
        )
        .await;
    }
    assert_eq!(run.status, "ready");
    assert_eq!(run.deck.len(), 30);

    // Win 7 matches -> automatic completion with Gold + Dust + 2 Free Class Packs!
    let mut last_outcome = None;
    for _ in 0..7 {
        last_outcome = Some(
            settle_arena_battle(&db, reg.account.id, run.id, true)
                .await
                .unwrap(),
        );
    }
    let fin = last_outcome.unwrap();
    assert!(fin.run_finished);
    assert_eq!(fin.wins, 7);
    assert_eq!(fin.class_packs_awarded, 2);
    assert!(fin.bonus_gold >= 280);

    let status: ArenaStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/arena/status", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert!(status.active_run.is_none());
    assert_eq!(status.best_wins, 7);
    assert_eq!(status.seven_win_runs, 1);

    // Cosmetics: 5+ Arena wins unlocks `arena_architect` title and lets us equip it!
    let cos: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/cosmetics", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert!(cos.titles.iter().any(|t| t.id == "arena_architect" && t.unlocked));

    let equipped: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/cosmetics/equip",
                json!({ "title": "arena_architect" }),
                Some(&reg.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(equipped.equipped_title, "arena_architect");
}

#[tokio::test]
async fn ranked_season_rollover_archives_soft_resets_and_claims_reward_plus_elite_four_and_mutators() {
    let db = Db::open_in_memory().unwrap();
    let app = build_app_with_config(db.clone(), cfg());
    let reg = register(&app, "SeasonMaster", "water").await;
    let aid = reg.account.id;

    // Simulate trainer finishing last season ("2026-11") in Master Ball (1900 RP).
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts
             SET ranked_season_id = '2026-11', ranked_rp = 1900, ranked_peak_rp = 1920,
                 ranked_wins = 20, ranked_losses = 5
             WHERE id = ?1;",
            db_params![aid],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    // Fetching ranked status automatically rolls over to current month, soft-resets RP to 1450, and archives 2026-11!
    let rs: RankedStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/ranked/status", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(rs.rp, 1450);
    assert_eq!(rs.season_history.len(), 1);
    assert_eq!(rs.season_history[0].season_id, "2026-11");
    assert_eq!(rs.season_history[0].final_tier_id, "master_ball");
    assert!(!rs.season_history[0].reward_claimed);

    // Claim archived Master Ball season reward (+700G, +500 Dust).
    let claimed: ClaimSeasonRewardResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/ranked/claim-season",
                json!({ "season_id": "2026-11" }),
                Some(&reg.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(claimed.reward_gold, 700);
    assert_eq!(claimed.reward_dust, 500);

    // Leaderboard reflects live dynamic `total_collectible` (matches CardDatabase).
    let lb: LeaderboardResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/leaderboard", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        lb.total_collectible,
        CardDatabase::standard_core().collectible_cards().count()
    );

    // Defeating Champion Red unlocks Indigo Elite Four (`e4_4_blue` Inverse Room Master)!
    let dummy_deck: Vec<DeckEntry> = (0..30).map(|_| DeckEntry::normal("neutral_25")).collect();
    for b in LEAGUE_BOSSES.iter().filter(|b| b.region == "kanto") {
        settle_league_match(&db, aid, b.id, LeagueDifficulty::Normal, true, "water", "Tide", &dummy_deck, 8)
            .await
            .unwrap();
    }
    let league: LeagueStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/league/status", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    let blue = league.bosses.iter().find(|b| b.id == "e4_4_blue").unwrap();
    assert_eq!(blue.region, "elite_four");
    assert!(blue.normal_unlocked);

    // Special Rule Friend Room mutators map cleanly to PassiveEffects.
    let passives = room_mutators_to_passives(&[
        "inverse_room".to_string(),
        "turbo_mana".to_string(),
        "master_ball_chaos".to_string(),
    ]);
    assert!(passives.contains(&PassiveEffect::PermanentInverseRoom));
    assert!(passives.contains(&PassiveEffect::StartingExtraMana { extra: 2 }));
    assert!(passives.contains(&PassiveEffect::StartingBonusLegendary { cost_reduction: 3 }));
}

#[tokio::test]
async fn partner_pokemon_cosmetics_unlock_shiny_and_starter_default() {
    let db = Db::open_in_memory().unwrap();
    let app = build_app_with_config(db.clone(), cfg());
    // Fire starter defaults to Charizard (dex 6).
    let reg = register(&app, "PartnerTester", "fire").await;
    let aid = reg.account.id;
    assert_eq!(reg.account.equipped_partner_dex_id, 6);
    assert!(!reg.account.equipped_partner_shiny);

    let initial: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/cosmetics", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(initial.equipped_partner_dex_id, 6);
    assert!(!initial.equipped_partner_shiny);
    assert!(initial
        .partners
        .iter()
        .any(|p| p.dex_id == 6 && p.unlocked && p.equipped && p.is_starter_default));

    // Find a collectible non-starter minion species (e.g., first non-6 minion in CardDatabase).
    let target_card = CardDatabase::standard_core()
        .collectible_cards()
        .find(|c| c.def.kind == pokestone_core::CardKind::Minion && c.def.dex_id != 0 && c.def.dex_id != 6)
        .expect("non-starter collectible minion")
        .def
        .clone();

    // Unowned partner cannot be equipped yet.
    let locked_resp = app
        .clone()
        .oneshot(post_json(
            "/api/cosmetics/equip",
            json!({ "partner_dex_id": target_card.dex_id }),
            Some(&reg.session_token),
        ))
        .await
        .unwrap();
    assert_eq!(locked_resp.status(), StatusCode::BAD_REQUEST);

    // Grant 1 normal copy -> unlocks regular partner, but shiny still rejected.
    let card_id_for_db = target_card.id.clone();
    db.call(move |conn| {
        conn.execute(
            "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
             VALUES (?1, ?2, 1, 0, 1000);",
            db_params![aid, card_id_for_db],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let equip_normal: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/cosmetics/equip",
                json!({ "partner_dex_id": target_card.dex_id }),
                Some(&reg.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(equip_normal.equipped_partner_dex_id, target_card.dex_id);
    assert!(!equip_normal.equipped_partner_shiny);

    let shiny_locked_resp = app
        .clone()
        .oneshot(post_json(
            "/api/cosmetics/equip",
            json!({ "partner_dex_id": target_card.dex_id, "partner_shiny": true }),
            Some(&reg.session_token),
        ))
        .await
        .unwrap();
    assert_eq!(shiny_locked_resp.status(), StatusCode::BAD_REQUEST);

    // Grant golden copy -> shiny form unlocks and persists across /api/auth/me.
    let card_id_for_golden = target_card.id.clone();
    db.call(move |conn| {
        conn.execute(
            "UPDATE collection SET golden_count = 1 WHERE account_id = ?1 AND card_id = ?2;",
            db_params![aid, card_id_for_golden],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let equip_shiny: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/cosmetics/equip",
                json!({ "partner_dex_id": target_card.dex_id, "partner_shiny": true }),
                Some(&reg.session_token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(equip_shiny.equipped_partner_dex_id, target_card.dex_id);
    assert!(equip_shiny.equipped_partner_shiny);

    let me: pokestone_server::auth::AccountSummary = read_json(
        app.clone()
            .oneshot(get_authed("/api/auth/me", &reg.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(me.equipped_partner_dex_id, target_card.dex_id);
    assert!(me.equipped_partner_shiny);
}
