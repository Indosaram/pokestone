//! Full integration test suite for the Pokestone Infinite Meta Progression overhaul:
//! - Pocket Dust earning, direct card crafting (Normal & Golden), and Class Packs (Gold & Free Tickets)
//! - Pokédex milestone claims & rotating gameplay challenge quests + reroll
//! - Pokemon League (8 Gyms -> Champion Red -> Hall of Fame -> Elite unlock + repeat rematches)
//! - Endless Roguelike Battle Tower (12-card starter -> Floor 1..7 -> Endless Floor 8+ -> Draft & Payout)
//! - PvP Ranked Elo/RP, 5 Poké Ball tiers, first-reach promotion rewards, and 3-tab Leaderboard

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_core::{CardFinish, DeckEntry, MatchBattleStats, Rarity};
use pokestone_server::{
    auth::{RateLimitConfig, RegisterResponse},
    build_app_with_config,
    db::Db,
    decks::{ClaimPokedexMilestoneResponse, CollectionResponse},
    economy::{
        settle_match_reward_with_stats, EconomyStatusResponse, MatchMode, RerollQuestResponse,
    },
    gacha::{
        craft_cost_dust, CraftCardResponse, OpenPackResponse, PackType, BASE_PACK_DUST,
        CLASS_PACK_COST_GOLD,
    },
    league::{
        settle_league_match, LeagueDifficulty, LeagueStatusResponse, LEAGUE_BOSSES,
    },
    ranked::{
        settle_ranked_match, LeaderboardResponse, RankedStatusResponse, POKE_BALL_RP_FLOOR,
    },
    tower::{
        settle_tower_battle, FinishTowerRunResponse, TowerRunSummary, TowerStatusResponse,
    },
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
        .expect("collect response body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("parse response JSON")
}

fn post_json(uri: &str, body: Value, bearer: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "198.51.100.77");
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    builder
        .body(Body::from(body.to_string()))
        .expect("build POST request")
}

fn get_authed(uri: &str, bearer: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .body(Body::empty())
        .expect("build GET request")
}

fn test_config() -> AppConfig {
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

async fn register(app: &axum::Router, nickname: &str, starter_class: &str) -> RegisterResponse {
    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": nickname, "starter_class": starter_class }),
            None,
        ))
        .await
        .expect("register");
    assert_eq!(resp.status(), StatusCode::CREATED);
    read_json(resp).await
}

#[tokio::test]
async fn class_packs_dust_crafting_pokedex_milestones_and_challenge_quest_reroll() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db.clone(), test_config());
    let reg = register(&app, "CrafterRed", "fire").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Fund 240G and 1000 Dust.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 240, dust = 1000 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    // 1. Open a Water Class Pack (costs 120G, only yields Water or Neutral cards + base dust).
    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({
                "pack_type": "class",
                "hero_class": "water",
                "idempotency_key": "class-pack-water-1"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let pack: OpenPackResponse = read_json(resp).await;
    assert_eq!(pack.pack_type, PackType::Class);
    assert_eq!(pack.gold_spent, CLASS_PACK_COST_GOLD);
    assert_eq!(pack.target_class.as_deref(), Some("water"));
    assert!(!pack.free_class_pack_used);
    assert!(pack.dust_earned >= BASE_PACK_DUST);
    for card in &pack.cards {
        assert!(
            card.class.is_none() || card.class == Some(pokestone_core::HeroClass::Water),
            "class pack leaked cross-class card {:?}",
            card.class
        );
    }

    // 2. Direct craft a Normal Legendary (fire_14 Moltres -> 800 dust) using Pocket Dust.
    let craft_resp = app
        .clone()
        .oneshot(post_json(
            "/api/collection/craft",
            json!({ "card_id": "fire_14", "finish": "normal" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(craft_resp.status(), StatusCode::OK);
    let crafted: CraftCardResponse = read_json(craft_resp).await;
    assert_eq!(crafted.card_id, "fire_14");
    assert_eq!(crafted.dust_spent, craft_cost_dust(Rarity::Legendary, CardFinish::Normal));
    assert_eq!(crafted.normal_count, 1);

    // Crafting a second Normal copy of a Legendary must fail with CopyCapReached.
    let dup_craft = app
        .clone()
        .oneshot(post_json(
            "/api/collection/craft",
            json!({ "card_id": "fire_14", "finish": "normal" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(dup_craft.status(), StatusCode::BAD_REQUEST);

    // 3. Seed 30 unique cards and claim Pokédex milestone `dex_30`.
    db.call(move |conn| {
        for idx in 1..=35 {
            let cid = format!("neutral_{idx:02}");
            conn.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, 1, 0, 1700000000)
                 ON CONFLICT DO NOTHING;",
                db_params![account_id, cid],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();

    let col_resp = app
        .clone()
        .oneshot(get_authed("/api/collection", &token))
        .await
        .unwrap();
    assert_eq!(col_resp.status(), StatusCode::OK);
    let col: CollectionResponse = read_json(col_resp).await;
    let dex = col.pokedex.expect("pokedex summary present");
    assert!(dex.unique_owned >= 30);
    assert!(dex.milestones.iter().any(|m| m.id == "dex_30" && m.claimable));

    let claim_resp = app
        .clone()
        .oneshot(post_json(
            "/api/pokedex/claim",
            json!({ "milestone_id": "dex_30" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(claim_resp.status(), StatusCode::OK);
    let claimed: ClaimPokedexMilestoneResponse = read_json(claim_resp).await;
    assert_eq!(claimed.reward_gold, 150);
    assert_eq!(claimed.reward_dust, 100);
    assert!(claimed.pokedex.milestones.iter().any(|m| m.id == "dex_30" && m.claimed));

    // 4. Challenge quests exist, can be rerolled, and advance from MatchBattleStats.
    let econ_resp = app
        .clone()
        .oneshot(get_authed("/api/economy/status", &token))
        .await
        .unwrap();
    let econ: EconomyStatusResponse = read_json(econ_resp).await;
    assert_eq!(econ.challenge_quests.len(), 2);
    let first_q = econ.challenge_quests[0].clone();

    let reroll_resp = app
        .clone()
        .oneshot(post_json(
            "/api/economy/quests/reroll",
            json!({ "quest_id": first_q.id }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(reroll_resp.status(), StatusCode::OK);
    let rerolled: RerollQuestResponse = read_json(reroll_resp).await;
    assert_eq!(rerolled.challenge_quests.len(), 2);
    assert_ne!(rerolled.challenge_quests[0].quest_type, first_q.quest_type);

    // Triggering gameplay stats awards match dust + advances any matching challenge quests.
    let settlement = settle_match_reward_with_stats(
        &db,
        account_id,
        MatchMode::League,
        true,
        6,
        90,
        MatchBattleStats {
            evolutions_performed: 3,
            type_bursts_used: 3,
            spells_cast: 6,
            minions_played: 15,
            damage_dealt_to_hero: 60,
        },
    )
    .await
    .unwrap();
    assert!(settlement.match_dust > 0);
    assert!(settlement.new_dust_balance > 0);
}

#[tokio::test]
async fn pokemon_league_8_gyms_unlock_champion_hall_of_fame_elite_and_free_class_packs() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db.clone(), test_config());
    let reg = register(&app, "AshLeague", "electric").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Initially: 8 Normal Gyms unlocked, Champion Red locked, Elite locked.
    let st0: LeagueStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/league/status", &token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st0.normal_badges, 0);
    assert!(!st0.elite_unlocked);
    assert!(st0.bosses.iter().find(|b| b.id == "gym_1_steven").unwrap().normal_unlocked);
    assert!(!st0.bosses.iter().find(|b| b.id == "champion_red").unwrap().normal_unlocked);

    let dummy_deck: Vec<DeckEntry> = (0..30).map(|_| DeckEntry::normal("neutral_25")).collect();

    // Defeat all 8 Normal Gym Leaders -> earn 8 badges + 8 free class pack tickets!
    for boss in LEAGUE_BOSSES
        .iter()
        .filter(|b| b.region == "kanto" && !b.is_champion)
    {
        let out = settle_league_match(
            &db,
            account_id,
            boss.id,
            LeagueDifficulty::Normal,
            true,
            "electric",
            "Volt Deck",
            &dummy_deck,
            8,
        )
        .await
        .unwrap();
        assert!(out.first_clear);
        assert!(out.badge_earned.is_some());
        assert_eq!(out.class_packs_awarded, 1);
    }

    // Verify Champion Red is now unlocked, and we can open an earned SteelRock Class Pack for 0G!
    let st1: LeagueStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/league/status", &token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st1.normal_badges, 8);
    assert!(st1.bosses.iter().find(|b| b.id == "champion_red").unwrap().normal_unlocked);

    let free_pack: OpenPackResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/gacha/open",
                json!({
                    "pack_type": "class",
                    "hero_class": "steel_rock",
                    "idempotency_key": "gym-reward-ticket-1"
                }),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(free_pack.gold_spent, 0);
    assert!(free_pack.free_class_pack_used);

    // Defeat Champion Red -> Hall of Fame inducted + Elite League unlocked!
    let champ_out = settle_league_match(
        &db,
        account_id,
        "champion_red",
        LeagueDifficulty::Normal,
        true,
        "electric",
        "Volt Deck",
        &dummy_deck,
        10,
    )
    .await
    .unwrap();
    assert!(champ_out.hall_of_fame_inducted);
    assert!(champ_out.elite_unlocked_now);
    assert_eq!(champ_out.class_packs_awarded, 2);

    let st2: LeagueStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/league/status", &token))
            .await
            .unwrap(),
    )
    .await;
    assert!(st2.elite_unlocked);
    assert_eq!(st2.hall_of_fame.len(), 1);
    assert_eq!(st2.hall_of_fame_classes, vec!["electric".to_string()]);
    assert!(st2.bosses.iter().find(|b| b.id == "gym_1_steven").unwrap().elite_unlocked);
}

#[tokio::test]
async fn battle_tower_7_floors_endless_mode_drafts_and_run_payout() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db.clone(), test_config());
    let reg = register(&app, "TowerMaster", "grass").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Start a free Floor 1 run with zero owned cards required.
    let start_resp = app
        .clone()
        .oneshot(post_json(
            "/api/tower/start",
            json!({ "hero_class": "grass" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::CREATED);
    let mut run: TowerRunSummary = read_json(start_resp).await;
    assert_eq!(run.floor, 1);
    assert_eq!(run.deck.len(), 12);
    assert_eq!(run.relics.len(), 0);

    // Climb Floors 1..=6 drafting card buckets + held-item relics.
    for floor in 1..=6 {
        let out = settle_tower_battle(&db, account_id, run.id, floor, true)
            .await
            .unwrap();
        assert!(out.won);
        assert!(!out.run_finished);
        let draft = out.pending_draft.expect("draft generated");
        assert_eq!(draft.card_buckets.len(), 3);
        let relic_idx = if draft.relic_choices.is_empty() {
            None
        } else {
            Some(0)
        };
        let draft_resp = app
            .clone()
            .oneshot(post_json(
                "/api/tower/draft",
                json!({
                    "run_id": run.id,
                    "bucket_index": 0,
                    "relic_index": relic_idx
                }),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(draft_resp.status(), StatusCode::OK);
        run = read_json(draft_resp).await;
        assert_eq!(run.floor, floor + 1);
    }
    // 12 starter + 6*3 drafted = 30 cards; relics picked on floors 1, 2, 4, 6 = 4 relics.
    assert_eq!(run.deck.len(), 30);
    assert_eq!(run.relics.len(), 4);

    // Clear Floor 7 -> reaches standard victory choice (`awaiting_endless_choice`)!
    let f7_out = settle_tower_battle(&db, account_id, run.id, 7, true)
        .await
        .unwrap();
    assert!(f7_out.reached_standard_victory);

    // Choose Endless Mode -> draft Floor 7 reward -> climb into Floor 8!
    let endless_resp = app
        .clone()
        .oneshot(post_json(
            "/api/tower/continue-endless",
            json!({ "run_id": run.id }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(endless_resp.status(), StatusCode::OK);
    let endless_run: TowerRunSummary = read_json(endless_resp).await;
    assert!(endless_run.endless_mode);
    assert_eq!(endless_run.status, "awaiting_draft");

    let f8_run: TowerRunSummary = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/draft",
                json!({ "run_id": run.id, "bucket_index": 1 }),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(f8_run.floor, 8);
    assert!(f8_run.endless_mode);

    // Win Floor 8, then finish/claim rewards via abandon endpoint -> credits full bonus payout.
    settle_tower_battle(&db, account_id, run.id, 8, true)
        .await
        .unwrap();
    let finish_resp: FinishTowerRunResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/tower/abandon",
                json!({ "run_id": run.id }),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(finish_resp.run.status, "completed");
    assert_eq!(finish_resp.run.highest_floor_cleared, 8);
    assert!(finish_resp.bonus_gold >= 320);
    assert!(finish_resp.bonus_dust >= 260);

    let status: TowerStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/tower/status", &token))
            .await
            .unwrap(),
    )
    .await;
    assert!(status.active_run.is_none());
    assert_eq!(status.best_floor, 8);
    assert_eq!(status.endless_best_floor, 8);
    assert_eq!(status.total_clears, 1);
}

#[tokio::test]
async fn pvp_ranked_elo_tier_promotions_and_unified_leaderboard() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db.clone(), test_config());
    let p1 = register(&app, "RankedAce", "fire").await;
    let p2 = register(&app, "RankedRival", "water").await;

    // Seed p1 right below Great Ball (1090 RP) so a single win promotes to Great Ball (1100+).
    let p1_id = p1.account.id;
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET ranked_rp = 1090, ranked_peak_rp = 1090 WHERE id = ?1;",
            db_params![p1_id],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let outcomes = settle_ranked_match(&db, p1.account.id, p2.account.id, Some(p1.account.id))
        .await
        .unwrap();
    let o1 = &outcomes[&p1.account.id];
    let o2 = &outcomes[&p2.account.id];
    assert!(o1.new_rp >= 1100);
    assert_eq!(o1.tier.id, "great_ball");
    assert!(o1.promoted_tier.is_some());
    assert_eq!(o1.promotion_gold, 150);
    assert_eq!(o1.promotion_dust, 80);
    assert!(o2.new_rp >= POKE_BALL_RP_FLOOR);

    let ranked_status: RankedStatusResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/ranked/status", &p1.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ranked_status.tier.id, "great_ball");
    assert_eq!(ranked_status.wins, 1);
    assert!(ranked_status.claimed_tiers.contains(&"great_ball".to_string()));

    let lb: LeaderboardResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/leaderboard", &p1.session_token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(lb.pvp_ranked.len(), 2);
    assert_eq!(lb.pvp_ranked[0].nickname, "RankedAce");
    assert_eq!(lb.league_masters.len(), 2);
}
