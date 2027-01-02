use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_core::{HeroClass, MatchBattleStats};
use pokestone_server::{
    anticheat::AntiCheatConfig,
    auth::{AccountSummary, RateLimitConfig, RegisterResponse},
    build_app_with_config,
    cosmetics::CosmeticsResponse,
    db::{Db, DbQuery},
    db_params,
    economy::{settle_match_rewards_idempotent_with_context, MatchMode},
    quests::{
        snapshot_completed_achievement_ids, sync_post_match_milestones, ClaimAllQuestsResponse,
        ClaimQuestResponse, QuestHubResponse, RerollQuestV2Response,
    },
    ws::MatchConfig,
    AppConfig,
};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn read_json<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        panic!(
            "failed to deserialize JSON ({e}): {}",
            String::from_utf8_lossy(&bytes)
        )
    })
}

fn post_json(uri: &str, body: Value, bearer: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(tok) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    builder
        .body(Body::from(body.to_string()))
        .expect("build post request")
}

fn get_authed(uri: &str, bearer: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .body(Body::empty())
        .expect("build get request")
}

fn test_config() -> AppConfig {
    AppConfig {
        rate_limit: RateLimitConfig {
            register_max: 100,
            register_window_secs: 60,
            login_max: 100,
            window_secs: 60,
        },
        session_ttl_secs: 3600,
        match_config: MatchConfig::default(),
        anticheat: AntiCheatConfig {
            daily_quest_reroll_cap: 2,
            weekly_quest_reroll_cap: 2,
            quest_reroll_cooldown_secs: 0,
            ..AntiCheatConfig::default()
        },
        static_dir: None,
        cors_allowed_origins: None,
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
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    read_json(resp).await
}

#[tokio::test]
async fn quest_hub_story_journey_concurrent_claim_and_claim_all_are_atomic() {
    let db = Db::open_in_memory().expect("open db");
    let app = build_app_with_config(db.clone(), test_config());
    let reg = register(&app, "QuestHero", "fire").await;
    let token = reg.session_token.clone();
    let account_id = reg.account.id;

    // 1. Fresh hub has 2 daily core, 3 daily challenges, 3 weekly quests, 4 story chapters, 0 claimable.
    let hub_resp = app
        .clone()
        .oneshot(get_authed("/api/quests", &token))
        .await
        .unwrap();
    assert_eq!(hub_resp.status(), StatusCode::OK);
    let hub: QuestHubResponse = read_json(hub_resp).await;
    assert_eq!(hub.daily_core.len(), 2);
    assert_eq!(hub.daily_challenges.len(), 3);
    assert_eq!(hub.weekly_quests.len(), 3);
    assert_eq!(hub.story_chapters.len(), 4);
    assert!(hub.story_chapters[0].unlocked);
    assert!(!hub.story_chapters[1].unlocked);
    assert_eq!(hub.claimable_counts.total, 0);

    // 2. Open all 8 welcome packs -> journey_open_welcome becomes claimable & /api/auth/me badge updates!
    let bulk_resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({ "pack_type": "welcome", "count": 8, "idempotency_key": "q_welcome_8" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(bulk_resp.status(), StatusCode::OK);

    let me_resp = app
        .clone()
        .oneshot(get_authed("/api/auth/me", &token))
        .await
        .unwrap();
    let me: AccountSummary = read_json(me_resp).await;
    assert!(
        me.claimable_quests_count >= 1,
        "expected >= 1 claimable quest after opening welcome packs, got {}",
        me.claimable_quests_count
    );

    // 3. 10-way concurrent claim for `journey_open_welcome` -> EXACTLY 1 succeeds, 9 rejected!
    let mut handles = Vec::new();
    for _ in 0..10 {
        let app_clone = app.clone();
        let tok = token.clone();
        handles.push(tokio::spawn(async move {
            app_clone
                .oneshot(post_json(
                    "/api/quests/claim",
                    json!({ "category": "story", "id": "journey_open_welcome" }),
                    Some(&tok),
                ))
                .await
                .unwrap()
        }));
    }

    let mut ok_count = 0;
    let mut err_count = 0;
    let mut claimed_resp: Option<ClaimQuestResponse> = None;
    for h in handles {
        let resp = h.await.unwrap();
        if resp.status() == StatusCode::OK {
            ok_count += 1;
            claimed_resp = Some(read_json(resp).await);
        } else {
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
            err_count += 1;
        }
    }
    assert_eq!(ok_count, 1, "exactly 1 concurrent claim must succeed");
    assert_eq!(err_count, 9, "9 duplicate claims must be rejected");
    let claimed = claimed_resp.expect("single claim payload");
    assert_eq!(claimed.rewards.gold, 50);
    assert_eq!(claimed.rewards.dust, 30);

    // 4. Auto-build starter deck + settle 1 legitimate match with battle stats -> unlocks Chapter 2 & advances!
    let deck_resp = app
        .clone()
        .oneshot(post_json(
            "/api/decks/auto-starter",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(deck_resp.status(), StatusCode::CREATED);

    let ac = test_config().anticheat;
    let _ = settle_match_rewards_idempotent_with_context(
        &db,
        "q_match_1",
        MatchMode::Ai,
        "random",
        account_id,
        None,
        Some(account_id),
        6,
        90,
        MatchBattleStats {
            evolutions_performed: 1,
            type_bursts_used: 2,
            super_effective_hits: 1,
            type_guards_used: 1,
            spells_cast: 3,
            minions_played: 5,
            damage_dealt_to_hero: 30,
            ..MatchBattleStats::default()
        },
        MatchBattleStats::default(),
        Some(HeroClass::Fire),
        Some(HeroClass::Grass),
        8,
        0,
        &ac,
    )
    .await
    .unwrap();

    let hub2_resp = app
        .clone()
        .oneshot(get_authed("/api/quests", &token))
        .await
        .unwrap();
    let hub2: QuestHubResponse = read_json(hub2_resp).await;
    assert!(hub2.story_chapters[0].completed, "Chapter 1 should be completed");
    assert!(hub2.story_chapters[1].unlocked, "Chapter 2 should unlock after Chapter 1");
    assert!(hub2.story_chapters[1].completed, "Chapter 2 mechanics all completed in match 1");
    assert!(hub2.claimable_counts.story >= 5);

    // 5. Claim-all atomically claims all pending story steps in a single call.
    let claim_all_resp = app
        .clone()
        .oneshot(post_json(
            "/api/quests/claim-all",
            json!({ "category": "story" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(claim_all_resp.status(), StatusCode::OK);
    let claim_all: ClaimAllQuestsResponse = read_json(claim_all_resp).await;
    assert_eq!(claim_all.claimed_count, 5);
    assert_eq!(claim_all.rewards.gold, 50 + 100 + 80 + 80 + 80);
    assert_eq!(claim_all.hub.claimable_counts.story, 0);
}

#[tokio::test]
async fn weekly_reroll_cap_weekly_chest_anti_farm_and_class_mastery_work() {
    let db = Db::open_in_memory().expect("open db");
    let ac = test_config().anticheat;
    let app = build_app_with_config(db.clone(), test_config());
    let reg = register(&app, "WeeklyMaster", "water").await;
    let token = reg.session_token.clone();
    let account_id = reg.account.id;

    // 1. Custom & instant concede matches must NOT advance weekly quests or career stats.
    let _ = settle_match_rewards_idempotent_with_context(
        &db,
        "q_custom_blocked",
        MatchMode::Custom,
        "random",
        account_id,
        None,
        Some(account_id),
        10,
        180,
        MatchBattleStats {
            evolutions_performed: 5,
            super_effective_hits: 5,
            ..MatchBattleStats::default()
        },
        MatchBattleStats::default(),
        Some(HeroClass::Water),
        Some(HeroClass::Fire),
        10,
        0,
        &ac,
    )
    .await
    .unwrap();

    let _ = settle_match_rewards_idempotent_with_context(
        &db,
        "q_concede_blocked",
        MatchMode::Ai,
        "random",
        account_id,
        None,
        Some(account_id),
        1,
        5,
        MatchBattleStats {
            evolutions_performed: 5,
            ..MatchBattleStats::default()
        },
        MatchBattleStats::default(),
        Some(HeroClass::Water),
        Some(HeroClass::Fire),
        5,
        0,
        &ac,
    )
    .await
    .unwrap();

    let hub_before: QuestHubResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/quests", &token))
            .await
            .unwrap(),
    )
    .await;
    assert!(
        hub_before.weekly_quests.iter().all(|q| q.progress == 0),
        "custom and anti-farm matches must never advance weekly quests"
    );
    assert_eq!(hub_before.weekly_rerolls_remaining, 2);

    // 2. Weekly reroll cap (2/week): 1st and 2nd succeed, 3rd returns 429.
    let mut weekly_id = hub_before.weekly_quests[0].id;
    for attempt in 0..3 {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/quests/reroll",
                json!({ "category": "weekly", "quest_id": weekly_id }),
                Some(&token),
            ))
            .await
            .unwrap();
        if attempt < 2 {
            assert_eq!(resp.status(), StatusCode::OK);
            let rr: RerollQuestV2Response = read_json(resp).await;
            assert_eq!(rr.hub.weekly_rerolls_remaining, 2 - (attempt + 1));
            weekly_id = rr.hub.weekly_quests[0].id;
        } else {
            assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        }
    }

    // 3. Settle 5 legitimate Water wins with rich stats -> completes Water Apprentice (5 wins)
    // and advances weekly quests across all 3 slots!
    let classes = [HeroClass::Water, HeroClass::Fire, HeroClass::Grass];
    for idx in 0..15 {
        let hc = if idx < 5 {
            HeroClass::Water
        } else {
            classes[idx % 3]
        };
        let mode = if idx % 2 == 0 {
            MatchMode::League
        } else {
            MatchMode::Pvp
        };
        let _ = settle_match_rewards_idempotent_with_context(
            &db,
            &format!("q_weekly_m_{idx}"),
            mode,
            "random",
            account_id,
            None,
            Some(account_id),
            6,
            90,
            MatchBattleStats {
                evolutions_performed: 2,
                type_bursts_used: 2,
                super_effective_hits: 2,
                type_guards_used: 1,
                spells_cast: 4,
                minions_played: 6,
                damage_dealt_to_hero: 30,
                ..MatchBattleStats::default()
            },
            MatchBattleStats::default(),
            Some(hc),
            Some(HeroClass::Esper),
            6,
            0,
            &ac,
        )
        .await
        .unwrap();
    }

    let hub_after: QuestHubResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/quests", &token))
            .await
            .unwrap(),
    )
    .await;
    assert!(
        hub_after.weekly_quests.iter().all(|q| q.completed),
        "all 3 weekly quests should be complete after 15 rich wins"
    );
    assert!(hub_after.weekly_chest.claimable, "weekly chest should unlock at 3/3");

    let water_mastery = hub_after
        .achievements
        .iter()
        .find(|a| a.id == "mastery_water_t1")
        .expect("water mastery achievement");
    assert!(water_mastery.claimable);

    // Claim all remaining rewards -> grants weekly gold/dust + weekly chest + Water Class Pack ticket!
    let claim_all: ClaimAllQuestsResponse = read_json(
        app.clone()
            .oneshot(post_json(
                "/api/quests/claim-all",
                json!({ "category": "all" }),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert!(claim_all.claimed_count >= 5);
    assert!(claim_all.hub.weekly_chest.claimed);
    assert!(
        claim_all
            .class_pack_tickets
            .get("water")
            .copied()
            .unwrap_or(0)
            >= 2,
        "expected water class pack tickets from weekly chest + water mastery"
    );
}

#[tokio::test]
async fn daily_challenge_cap_season_rollover_and_milestone_diff_hold() {
    let db = Db::open_in_memory().expect("open db");
    let mut cfg = test_config();
    cfg.anticheat.daily_quest_completions_cap = 2;
    let ac = cfg.anticheat.clone();
    let app = build_app_with_config(db.clone(), cfg);
    let reg = register(&app, "CapAndSeasonHero", "fire").await;
    let token = reg.session_token.clone();
    let account_id = reg.account.id;

    // 1. Challenge quests share the daily_quest_completions_cap (2/day) and cannot be farmed
    // indefinitely after hitting the cap.
    let mut total_completed_across_matches = 0_usize;
    for idx in 0..8 {
        let map = settle_match_rewards_idempotent_with_context(
            &db,
            &format!("cap_match_{idx}"),
            MatchMode::League,
            "random",
            account_id,
            None,
            Some(account_id),
            6,
            90,
            MatchBattleStats {
                evolutions_performed: 5,
                type_bursts_used: 5,
                super_effective_hits: 5,
                type_guards_used: 5,
                spells_cast: 10,
                minions_played: 10,
                damage_dealt_to_hero: 60,
                healing_done: 30,
                armor_gained: 20,
                hero_powers_used: 6,
                minions_destroyed: 8,
                ..MatchBattleStats::default()
            },
            MatchBattleStats::default(),
            Some(HeroClass::Fire),
            Some(HeroClass::Grass),
            10,
            0,
            &ac,
        )
        .await
        .unwrap();
        let settlement = map.get(&account_id).unwrap();
        total_completed_across_matches += settlement.completed_quests.len();
    }
    assert_eq!(
        total_completed_across_matches, 2,
        "core + challenge daily quest completions must obey daily_quest_completions_cap"
    );

    // 2. Monthly Ranked season rollover archives peak RP into ranked_season_history and soft-resets
    // accounts.ranked_peak_rp — permanent Ranked achievements & cosmetics must NOT regress.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts
             SET ranked_season_id = '2026-01',
                 ranked_rp = 1850,
                 ranked_peak_rp = 1850,
                 ranked_wins = 5,
                 ranked_losses = 1
             WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    // Visiting /api/ranked/status triggers season rollover into current season.
    let ranked_resp = app
        .clone()
        .oneshot(get_authed("/api/ranked/status", &token))
        .await
        .unwrap();
    assert_eq!(ranked_resp.status(), StatusCode::OK);

    // Verify accounts.ranked_peak_rp actually soft-reset below 1800, while quest hub & cosmetics
    // preserve Master Ball achievement/title via ranked_season_history.
    let reset_peak: i64 = db
        .call(move |conn| {
            conn.query_row(
                "SELECT ranked_peak_rp FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert!(reset_peak < 1800, "expected soft-reset peak RP < 1800, got {reset_peak}");

    let hub_after_rollover: QuestHubResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/quests", &token))
            .await
            .unwrap(),
    )
    .await;
    let master_ach = hub_after_rollover
        .achievements
        .iter()
        .find(|a| a.id == "mode_ranked_master")
        .expect("mode_ranked_master achievement");
    assert!(master_ach.completed);
    assert!(master_ach.claimable);

    let cosmetics: CosmeticsResponse = read_json(
        app.clone()
            .oneshot(get_authed("/api/cosmetics", &token))
            .await
            .unwrap(),
    )
    .await;
    assert!(
        cosmetics
            .titles
            .iter()
            .any(|t| t.id == "master_ball_ace" && t.unlocked),
        "master_ball_ace title must remain unlocked after monthly season rollover"
    );

    // 3. sync_post_match_milestones must NOT re-emit already-completed unclaimed achievements.
    let pre_completed = snapshot_completed_achievement_ids(&db, account_id)
        .await
        .unwrap();
    assert!(pre_completed.contains("mode_ranked_master"));
    let milestones = sync_post_match_milestones(&db, account_id, Vec::new(), &pre_completed)
        .await
        .unwrap();
    assert!(
        milestones
            .newly_unlocked_achievements
            .iter()
            .all(|a| a.id != "mode_ranked_master"),
        "already-completed unclaimed achievement must not be re-emitted"
    );

    // 4. Claiming a prior week's weekly quest by ID is rejected (active week only).
    let old_weekly_id: i64 = db
        .call(move |conn| {
            conn.execute(
                "INSERT INTO weekly_quests (
                    account_id, week_key, slot_index, quest_type, params_json,
                    target_count, progress, reward_gold, reward_dust,
                    reward_class_pack_class, completed, claimed, created_at, updated_at
                 ) VALUES (?1, '1999-W01', 0, 'weekly_win_matches', '{}', 1, 1, 100, 50, NULL, 1, 0, 1, 1);",
                db_params![account_id],
            )?;
            conn.query_row(
                "SELECT id FROM weekly_quests WHERE account_id = ?1 AND week_key = '1999-W01';",
                db_params![account_id],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    let old_claim = app
        .clone()
        .oneshot(post_json(
            "/api/quests/claim",
            json!({ "category": "weekly", "id": old_weekly_id.to_string() }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(old_claim.status(), StatusCode::NOT_FOUND);
}
