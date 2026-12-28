//! Comprehensive TDD integration tests for `pokestone-core` turn loop, mulligan,
//! mana/coin/overload, 10-card overdraw burn, escalating fatigue, 7-minion board cap,
//! weapon combat, play-order Death Processing Phase, and legal action invariants.

use pokestone_core::{
    CardDef, CardFinish, CardKind, DeathrattleEffect, EngineError, GameAction, GameEngine,
    GameEvent, GamePhase, HeroClass, Keyword, PlayerId, PokemonType, Rarity, TargetRef,
    MAX_BOARD_SIZE, MAX_HAND_SIZE, MAX_MANA, SECOND_PLAYER_ARMOR, THE_COIN_CARD_ID,
};

fn minion_def(
    id: &str,
    cost: u8,
    attack: i32,
    health: i32,
    keywords: Vec<Keyword>,
    overload: u8,
) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 25,
        class: None,
        pokemon_type: PokemonType::Normal,
        kind: CardKind::Minion,
        rarity: Rarity::Common,
        cost,
        attack: Some(attack),
        health: Some(health),
        keywords,
        spell_damage: 0,
        overload,
        text: String::new(),
        collectible: true,
    }
}

fn weapon_def(id: &str, cost: u8, attack: i32, durability: i32) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 0,
        class: None,
        pokemon_type: PokemonType::Steel,
        kind: CardKind::Weapon,
        rarity: Rarity::Common,
        cost,
        attack: Some(attack),
        health: Some(durability),
        keywords: Vec::new(),
        spell_damage: 0,
        overload: 0,
        text: String::new(),
        collectible: true,
    }
}

fn spell_def(id: &str, cost: u8, damage: i32, pokemon_type: PokemonType) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 0,
        class: None,
        pokemon_type,
        kind: CardKind::Spell,
        rarity: Rarity::Common,
        cost,
        attack: Some(damage),
        health: None,
        keywords: Vec::new(),
        spell_damage: 0,
        overload: 0,
        text: String::new(),
        collectible: true,
    }
}

fn standard_defs() -> Vec<CardDef> {
    vec![
        minion_def("wisp", 0, 1, 1, vec![], 0),
        minion_def("pikachu", 1, 2, 1, vec![], 0),
        minion_def("charger", 1, 2, 2, vec![Keyword::Charge], 0),
        minion_def("rusher", 1, 2, 2, vec![Keyword::Rush], 0),
        minion_def("taunter", 1, 1, 3, vec![Keyword::Taunt], 0),
        minion_def("overload_golem", 1, 3, 3, vec![Keyword::Overload], 2),
        minion_def("dr_a", 1, 2, 2, vec![Keyword::Deathrattle], 0),
        minion_def("dr_b", 1, 2, 2, vec![Keyword::Deathrattle], 0),
        minion_def("dr_c", 1, 2, 2, vec![Keyword::Deathrattle], 0),
        minion_def("dr_d", 1, 2, 2, vec![Keyword::Deathrattle], 0),
        minion_def("dr_bomb", 1, 1, 1, vec![Keyword::Deathrattle], 0),
        minion_def("heavy", 5, 5, 5, vec![], 0),
        weapon_def("iron_sword", 1, 3, 2),
        weapon_def("enemy_axe", 1, 4, 2),
        spell_def("ember", 1, 2, PokemonType::Fire),
    ]
}

fn make_deck(card_id: &str, count: usize) -> Vec<(String, CardFinish)> {
    (0..count)
        .map(|_| (card_id.to_string(), CardFinish::Normal))
        .collect()
}

fn setup_started_match(
    seed: u64,
    p1_deck: Vec<(String, CardFinish)>,
    p2_deck: Vec<(String, CardFinish)>,
) -> GameEngine {
    let mut engine = GameEngine::new_match(
        seed,
        HeroClass::Fire,
        HeroClass::Water,
        p1_deck,
        p2_deck,
        standard_defs(),
    )
    .expect("create match");
    engine
        .submit_mulligan(PlayerId::P1, vec![])
        .expect("p1 mulligan");
    engine
        .submit_mulligan(PlayerId::P2, vec![])
        .expect("p2 mulligan");
    engine
}

#[test]
fn deterministic_coin_flip_and_opening_hands_with_the_coin() {
    let deck1 = make_deck("pikachu", 30);
    let deck2 = make_deck("pikachu", 30);

    let mut engine_a = GameEngine::new_match(
        42,
        HeroClass::Fire,
        HeroClass::Water,
        deck1.clone(),
        deck2.clone(),
        standard_defs(),
    )
    .expect("engine a");
    let mut engine_b = GameEngine::new_match(
        42,
        HeroClass::Fire,
        HeroClass::Water,
        deck1,
        deck2,
        standard_defs(),
    )
    .expect("engine b");

    assert_eq!(engine_a.state, engine_b.state);
    assert_eq!(engine_a.state.phase, GamePhase::Mulligan);
    assert_eq!(engine_a.state.turn_number, 0);

    let first = engine_a.state.active_player;
    let second = first.opponent();

    // First player starts Mulligan with 3 cards; second player with 4 cards.
    assert_eq!(engine_a.state.player(first).hand.len(), 3);
    assert_eq!(engine_a.state.player(second).hand.len(), 4);
    assert_eq!(engine_a.state.player(first).deck.len(), 27);
    assert_eq!(engine_a.state.player(second).deck.len(), 26);

    // Complete mulligan on both engines.
    engine_a.submit_mulligan(first, vec![]).unwrap();
    assert_eq!(engine_a.state.phase, GamePhase::Mulligan);
    engine_a.submit_mulligan(second, vec![]).unwrap();

    engine_b.submit_mulligan(first, vec![]).unwrap();
    engine_b.submit_mulligan(second, vec![]).unwrap();
    assert_eq!(engine_a.state, engine_b.state);

    // Transitioned to Main, Turn 1 started for first player.
    assert_eq!(engine_a.state.phase, GamePhase::Main);
    assert_eq!(engine_a.state.turn_number, 1);
    assert_eq!(engine_a.state.active_player, first);
    assert_eq!(engine_a.state.player(first).max_mana, 1);
    assert_eq!(engine_a.state.player(first).mana, 1);
    // First player drew 1 card on Turn 1 -> 4 cards in hand.
    assert_eq!(engine_a.state.player(first).hand.len(), 4);

    // Second player received The Coin (4 opening cards + The Coin = 5 cards).
    assert_eq!(engine_a.state.player(second).hand.len(), 5);
    assert!(engine_a
        .state
        .player(second)
        .hand
        .iter()
        .any(|c| c.card_id == THE_COIN_CARD_ID && c.cost == 0));

    // End first player's turn -> second player plays The Coin for +1 temp mana.
    engine_a
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    assert_eq!(engine_a.state.active_player, second);
    assert_eq!(engine_a.state.player(second).max_mana, 1);
    assert_eq!(engine_a.state.player(second).mana, 1);

    let coin_idx = engine_a
        .state
        .player(second)
        .hand
        .iter()
        .position(|c| c.card_id == THE_COIN_CARD_ID)
        .expect("second player has The Coin");
    engine_a
        .apply_action(GameAction::PlayCard {
            player: second,
            hand_index: coin_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    // Coin gives +1 temporary mana (2/1 mana) without increasing max_mana.
    assert_eq!(engine_a.state.player(second).mana, 2);
    assert_eq!(engine_a.state.player(second).max_mana, 1);
}

#[test]
fn mulligan_replaces_selected_cards_and_rejects_invalid_mulligans_without_mutating_state() {
    // Use distinct card IDs so we can verify replaced cards are swapped out.
    let mut defs = standard_defs();
    let mut deck1 = Vec::new();
    let mut deck2 = Vec::new();
    for i in 0..30 {
        let id = format!("card_{}", i);
        defs.push(minion_def(&id, 1, 1, 1, vec![], 0));
        deck1.push((id.clone(), CardFinish::Normal));
        deck2.push((id, CardFinish::Normal));
    }

    let mut engine = GameEngine::new_match(
        777,
        HeroClass::Esper,
        HeroClass::Grass,
        deck1,
        deck2,
        defs,
    )
    .unwrap();
    let first = engine.state.active_player;
    let second = first.opponent();

    // Invalid mulligan: out-of-bounds index must not mutate state.
    let before = engine.state.clone();
    let err = engine
        .submit_mulligan(first, vec![99])
        .expect_err("out of bounds mulligan");
    assert!(matches!(err, EngineError::IllegalAction(_)));
    assert_eq!(engine.state, before);

    // Invalid mulligan: duplicate index must not mutate state.
    let err = engine
        .submit_mulligan(first, vec![0, 0])
        .expect_err("duplicate index mulligan");
    assert!(matches!(err, EngineError::IllegalAction(_)));
    assert_eq!(engine.state, before);

    // Replace indices 0 and 2 for first player.
    let original_hand: Vec<String> = engine
        .state
        .player(first)
        .hand
        .iter()
        .map(|c| c.card_id.clone())
        .collect();
    let kept_card = original_hand[1].clone();
    let replaced_a = original_hand[0].clone();
    let replaced_b = original_hand[2].clone();

    engine.submit_mulligan(first, vec![0, 2]).unwrap();
    assert!(engine.state.player(first).mulligan_done);
    assert_eq!(engine.state.player(first).hand.len(), 3);
    assert_eq!(engine.state.player(first).deck.len(), 27);

    let new_hand: Vec<String> = engine
        .state
        .player(first)
        .hand
        .iter()
        .map(|c| c.card_id.clone())
        .collect();
    assert!(new_hand.contains(&kept_card));
    // Returned cards were drawn from deck BEFORE shuffling them back, so neither can reappear immediately.
    assert!(!new_hand.contains(&replaced_a));
    assert!(!new_hand.contains(&replaced_b));

    // Submitting mulligan a second time for same player fails without mutating state.
    let snap = engine.state.clone();
    let err = engine
        .submit_mulligan(first, vec![])
        .expect_err("double mulligan");
    assert!(matches!(err, EngineError::IllegalAction(_)));
    assert_eq!(engine.state, snap);

    // Second player submits mulligan -> transitions to Main and makes up for going second.
    engine.submit_mulligan(second, vec![1, 3]).unwrap();
    assert_eq!(engine.state.player(first).hero.armor, 0);
    assert_eq!(engine.state.player(second).hero.armor, SECOND_PLAYER_ARMOR);
    assert_eq!(engine.state.phase, GamePhase::Main);
    assert_eq!(engine.state.turn_number, 1);
}

#[test]
fn mana_progression_overload_carryover_and_turn_refresh() {
    let mut engine = setup_started_match(
        101,
        make_deck("overload_golem", 30),
        make_deck("pikachu", 30),
    );
    let first = engine.state.active_player;
    let second = first.opponent();

    // Ensure first player has overload_golem in hand (deck is all overload_golem if P1, so check).
    // Let's explicitly give active player an overload_golem at index 0.
    engine.state.player_mut(first).hand[0].card_id = "overload_golem".to_string();
    engine.state.player_mut(first).hand[0].cost = 1;

    // Play 1-mana Overload(2) minion on Turn 1.
    engine
        .apply_action(GameAction::PlayCard {
            player: first,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    assert_eq!(engine.state.player(first).mana, 0);
    assert_eq!(engine.state.player(first).next_turn_overload, 2);
    assert_eq!(engine.state.player(first).overloaded_mana, 0);
    assert!(engine.state.player(first).board[0].summoning_sick);

    // Pass Turn 1 -> Turn 2 (second) -> Turn 3 (first's second turn).
    engine
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    engine
        .apply_action(GameAction::EndTurn { player: second })
        .unwrap();

    // On first player's second turn: max_mana = 2, overloaded_mana = 2, next_turn_overload = 0, mana = 0!
    let p = engine.state.player(first);
    assert_eq!(p.max_mana, 2);
    assert_eq!(p.overloaded_mana, 2);
    assert_eq!(p.next_turn_overload, 0);
    assert_eq!(p.mana, 0);
    // Minion summoning sickness cleared and attacks refreshed.
    assert!(!p.board[0].summoning_sick);
    assert_eq!(p.board[0].attacks_this_turn, 0);
    assert!(!p.hero.hero_power_used);

    // Advance another full round: overload clears -> max_mana = 3, overloaded_mana = 0, mana = 3.
    engine
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    engine
        .apply_action(GameAction::EndTurn { player: second })
        .unwrap();

    let p = engine.state.player(first);
    assert_eq!(p.max_mana, 3);
    assert_eq!(p.overloaded_mana, 0);
    assert_eq!(p.mana, 3);

    // Fast-forward to verify max_mana caps strictly at 10.
    for _ in 0..20 {
        let active = engine.state.active_player;
        engine
            .apply_action(GameAction::EndTurn { player: active })
            .unwrap();
    }
    assert_eq!(engine.state.player(first).max_mana, MAX_MANA);
    assert_eq!(engine.state.player(second).max_mana, MAX_MANA);
}

#[test]
fn ten_card_hand_cap_burns_overdrawn_cards_and_emits_card_burned_event() {
    let mut engine = setup_started_match(
        55,
        make_deck("pikachu", 30),
        make_deck("pikachu", 30),
    );
    let first = engine.state.active_player;

    // Fill active player's hand to exactly 10 cards.
    while engine.state.player(first).hand.len() < MAX_HAND_SIZE {
        engine.draw_card(first);
    }
    assert_eq!(engine.state.player(first).hand.len(), MAX_HAND_SIZE);
    let deck_before = engine.state.player(first).deck.len();
    engine.state.event_queue.clear();

    // Draw an 11th card -> must burn it!
    engine.draw_card(first);

    assert_eq!(engine.state.player(first).hand.len(), MAX_HAND_SIZE);
    assert_eq!(engine.state.player(first).deck.len(), deck_before - 1);

    let events = engine.state.event_queue.drain_all();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        GameEvent::CardBurned { player, card_id } if *player == first && card_id == "pikachu"
    ));
}

#[test]
fn empty_deck_escalating_fatigue_one_two_three_and_lethal() {
    let mut engine = setup_started_match(
        88,
        make_deck("pikachu", 5),
        make_deck("pikachu", 5),
    );
    let first = engine.state.active_player;
    let second = first.opponent();

    // Empty first player's deck and give them 2 armor to verify armor absorption on fatigue.
    engine.state.player_mut(first).deck.clear();
    engine.state.player_mut(first).hero.hp = 10;
    engine.state.player_mut(first).hero.armor = 0;
    engine.state.event_queue.clear();

    // Fatigue 1: 10 -> 9
    engine.draw_card(first);
    assert_eq!(engine.state.player(first).fatigue_counter, 1);
    assert_eq!(engine.state.player(first).hero.hp, 9);

    // Fatigue 2: 9 -> 7
    engine.draw_card(first);
    assert_eq!(engine.state.player(first).fatigue_counter, 2);
    assert_eq!(engine.state.player(first).hero.hp, 7);

    // Fatigue 3: 7 -> 4
    engine.draw_card(first);
    assert_eq!(engine.state.player(first).fatigue_counter, 3);
    assert_eq!(engine.state.player(first).hero.hp, 4);

    let events = engine.state.event_queue.drain_all();
    let fatigue_amounts: Vec<(u32, i32)> = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::FatigueDamage {
                player,
                amount,
                fatigue_count,
            } if *player == first => Some((*fatigue_count, *amount)),
            _ => None,
        })
        .collect();
    assert_eq!(fatigue_amounts, vec![(1, 1), (2, 2), (3, 3)]);

    // Next turn start for `first` triggers Fatigue 4 -> 4 - 4 = 0 HP -> GameOver (second wins)!
    engine
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    engine
        .apply_action(GameAction::EndTurn { player: second })
        .unwrap();

    assert_eq!(engine.state.player(first).fatigue_counter, 4);
    assert_eq!(engine.state.player(first).hero.hp, 0);
    assert_eq!(
        engine.state.phase,
        GamePhase::GameOver {
            winner: Some(second)
        }
    );
}

#[test]
fn seven_minion_board_cap_rejects_eighth_minion_without_mutating_state() {
    let mut engine = setup_started_match(
        99,
        make_deck("wisp", 30),
        make_deck("wisp", 30),
    );
    let first = engine.state.active_player;

    // Summon 7 wisps onto first player's board.
    for _ in 0..MAX_BOARD_SIZE {
        engine.summon_token(first, "wisp").unwrap();
    }
    assert_eq!(engine.state.player(first).board.len(), MAX_BOARD_SIZE);

    // Direct summon of 8th minion fails with BoardFull.
    let snap = engine.state.clone();
    assert_eq!(engine.summon_token(first, "wisp"), Err(EngineError::BoardFull));
    assert_eq!(engine.state, snap);

    // Playing an 8th minion from hand fails with BoardFull and preserves state.
    let err = engine
        .apply_action(GameAction::PlayCard {
            player: first,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect_err("8th minion rejected");
    assert_eq!(err, EngineError::BoardFull);
    assert_eq!(engine.state, snap);
}

#[test]
fn weapon_combat_durability_breaks_at_zero_and_hero_attack_has_zero_counter_damage() {
    let mut engine = setup_started_match(
        123,
        make_deck("iron_sword", 30),
        make_deck("enemy_axe", 30),
    );
    let first = engine.state.active_player;
    let second = first.opponent();

    // Give second player a 4/2 weapon equipped AND a 2/1 minion on board.
    engine.state.player_mut(first).hand[0].card_id = "iron_sword".to_string();
    engine.state.player_mut(first).hand[0].cost = 1;
    engine.state.player_mut(second).hand[0].card_id = "enemy_axe".to_string();
    engine.state.player_mut(second).hand[0].cost = 1;

    // First player equips 3/2 iron_sword.
    engine
        .apply_action(GameAction::PlayCard {
            player: first,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(first).hero.weapon.as_ref().unwrap().durability,
        2
    );

    // End turn so second player equips 4/2 enemy_axe, then passes back.
    engine
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    engine
        .apply_action(GameAction::PlayCard {
            player: second,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let enemy_minion_id = engine.summon_token(second, "pikachu").unwrap();
    engine
        .apply_action(GameAction::EndTurn { player: second })
        .unwrap();

    // 1. First player attacks enemy HERO (who has a 4/2 axe equipped!).
    // Enemy hero takes 3 damage; attacking hero takes ZERO counter-damage!
    let p1_hp_before = engine.state.player(first).hero.hp;
    engine.state.player_mut(second).hero.armor = 0;
    let p2_hp_before = engine.state.player(second).hero.hp;
    engine
        .apply_action(GameAction::Attack {
            player: first,
            attacker: TargetRef::Hero(first),
            defender: TargetRef::Hero(second),
            apply_type_effectiveness: false,
        })
        .unwrap();

    assert_eq!(engine.state.player(second).hero.hp, p2_hp_before - 3);
    assert_eq!(engine.state.player(first).hero.hp, p1_hp_before); // ZERO counter-damage!
    assert_eq!(
        engine.state.player(first).hero.weapon.as_ref().unwrap().durability,
        1
    );

    // Pass back to first player's next turn so hero attack refreshes.
    engine
        .apply_action(GameAction::EndTurn { player: first })
        .unwrap();
    engine
        .apply_action(GameAction::EndTurn { player: second })
        .unwrap();

    // 2. First player attacks enemy 2/1 minion:
    // Minion dies (3 dmg >= 1 hp), attacking hero takes 2 counter-damage, weapon durability 1 -> 0 -> breaks!
    engine.state.event_queue.clear();
    engine
        .apply_action(GameAction::Attack {
            player: first,
            attacker: TargetRef::Hero(first),
            defender: TargetRef::Minion(enemy_minion_id),
            apply_type_effectiveness: false,
        })
        .unwrap();

    assert_eq!(engine.state.player(first).hero.hp, p1_hp_before - 2);
    assert!(engine.state.player(first).hero.weapon.is_none());
    assert!(engine.state.player(second).board.is_empty());

    let events = engine.state.event_queue.drain_all();
    assert!(events.iter().any(|e| matches!(
        e,
        GameEvent::WeaponDestroyed { player, card_id, .. }
            if *player == first && card_id == "iron_sword"
    )));
}

#[test]
fn death_processing_queues_deathrattles_strictly_in_play_order_summon_seq() {
    let mut engine = setup_started_match(
        2026,
        make_deck("wisp", 30),
        make_deck("wisp", 30),
    );
    let p1 = PlayerId::P1;
    let p2 = PlayerId::P2;

    // Summon 4 Deathrattle minions interleaved across both players' boards:
    // summon_seq: dr_a (P1, seq 1), dr_b (P2, seq 2), dr_c (P1, seq 3), dr_d (P2, seq 4)
    let id_a = engine.summon_token(p1, "dr_a").unwrap();
    let id_b = engine.summon_token(p2, "dr_b").unwrap();
    let id_c = engine.summon_token(p1, "dr_c").unwrap();
    let id_d = engine.summon_token(p2, "dr_d").unwrap();

    // Set all 4 minions to 0 HP simultaneously (simulating an AoE board clear).
    for m in &mut engine.state.player_mut(p1).board {
        m.health = 0;
    }
    for m in &mut engine.state.player_mut(p2).board {
        m.health = -2;
    }

    engine.state.event_queue.clear();
    let dead = engine.resolve_deaths();

    // Boards are empty and dead list is strictly ordered by summon_seq.
    assert!(engine.state.player(p1).board.is_empty());
    assert!(engine.state.player(p2).board.is_empty());
    let dead_ids: Vec<_> = dead.iter().map(|d| d.entity_id).collect();
    assert_eq!(dead_ids, vec![id_a, id_b, id_c, id_d]);

    let events = engine.state.event_queue.drain_all();
    let died_order: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::MinionDied { card_id, .. } => Some(card_id.clone()),
            _ => None,
        })
        .collect();
    let dr_order: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DeathrattleTriggered { card_id, .. } => Some(card_id.clone()),
            _ => None,
        })
        .collect();

    assert_eq!(died_order, vec!["dr_a", "dr_b", "dr_c", "dr_d"]);
    assert_eq!(dr_order, vec!["dr_a", "dr_b", "dr_c", "dr_d"]);
}

#[test]
fn simultaneous_lethal_via_deathrattle_results_in_draw() {
    let mut engine = setup_started_match(
        303,
        make_deck("wisp", 30),
        make_deck("wisp", 30),
    );
    engine.register_deathrattle("dr_bomb", DeathrattleEffect::DamageBothHeroes(5));

    let active = engine.state.active_player;
    let opp = active.opponent();

    // Both heroes at 3 HP; bomb minion deals 5 to both heroes on death.
    engine.state.player_mut(active).hero.hp = 3;
    engine.state.player_mut(opp).hero.hp = 3;
    engine.state.player_mut(opp).hero.armor = 0;

    let bomb_id = engine.summon_token(opp, "dr_bomb").unwrap();
    let attacker_id = engine.summon_token(active, "charger").unwrap();

    engine.state.event_queue.clear();
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(attacker_id),
            defender: TargetRef::Minion(bomb_id),
            apply_type_effectiveness: false,
        })
        .unwrap();

    // Both heroes dropped to -2 HP -> simultaneous lethal Draw!
    assert_eq!(engine.state.player(active).hero.hp, -2);
    assert_eq!(engine.state.player(opp).hero.hp, -2);
    assert_eq!(engine.state.phase, GamePhase::GameOver { winner: None });

    let events = engine.state.event_queue.drain_all();
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::GameEnded { winner: None })));
}

#[test]
fn illegal_actions_preserve_exact_game_state() {
    let mut engine = setup_started_match(
        404,
        make_deck("heavy", 30),
        make_deck("taunter", 30),
    );
    let active = engine.state.active_player;
    let inactive = active.opponent();

    // 1. Out-of-turn EndTurn -> NotYourTurn, zero state mutation.
    let snap = engine.state.clone();
    let err = engine
        .apply_action(GameAction::EndTurn { player: inactive })
        .expect_err("out of turn");
    assert_eq!(
        err,
        EngineError::NotYourTurn {
            expected: active,
            actual: inactive,
        }
    );
    assert_eq!(engine.state, snap);

    // 2. Insufficient mana (Turn 1 has 1 mana; playing 5-mana heavy fails).
    engine.state.player_mut(active).hand[0].card_id = "heavy".to_string();
    engine.state.player_mut(active).hand[0].cost = 5;
    let snap = engine.state.clone();
    let err = engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect_err("insufficient mana");
    assert_eq!(
        err,
        EngineError::InsufficientMana {
            required: 5,
            available: 1,
        }
    );
    assert_eq!(engine.state, snap);

    // 3. Summoning-sick minion without Charge/Rush cannot attack.
    let sick_id = engine.summon_token(active, "pikachu").unwrap();
    let snap = engine.state.clone();
    let err = engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(sick_id),
            defender: TargetRef::Hero(inactive),
            apply_type_effectiveness: false,
        })
        .expect_err("summoning sick cannot attack");
    assert!(matches!(err, EngineError::IllegalAction(_)));
    assert_eq!(engine.state, snap);

    // 4. Rush minion cannot attack enemy hero on summon turn, but CAN attack enemy minion.
    let rush_id = engine.summon_token(active, "rusher").unwrap();
    let snap = engine.state.clone();
    let err = engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(rush_id),
            defender: TargetRef::Hero(inactive),
            apply_type_effectiveness: false,
        })
        .expect_err("rush cannot hit hero turn 1");
    assert!(matches!(err, EngineError::IllegalAction(_)));
    assert_eq!(engine.state, snap);

    // 5. Taunt blocks attacks on enemy hero even for Charge minions.
    let _taunt_id = engine.summon_token(inactive, "taunter").unwrap();
    let charge_id = engine.summon_token(active, "charger").unwrap();
    let snap = engine.state.clone();
    let err = engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(charge_id),
            defender: TargetRef::Hero(inactive),
            apply_type_effectiveness: false,
        })
        .expect_err("must attack taunt");
    assert!(matches!(err, EngineError::InvalidTarget(_)));
    assert_eq!(engine.state, snap);
}

#[test]
fn compute_valid_actions_reflects_mulligan_main_combat_and_gameover() {
    let mut engine = GameEngine::new_match(
        505,
        HeroClass::Fire,
        HeroClass::SteelRock,
        make_deck("pikachu", 30),
        make_deck("pikachu", 30),
        standard_defs(),
    )
    .unwrap();
    let first = engine.state.active_player;
    let second = first.opponent();

    // During Mulligan: first has 2^3 = 8 valid mulligans; second has 2^4 = 16.
    assert_eq!(engine.compute_valid_actions(first).len(), 8);
    assert_eq!(engine.compute_valid_actions(second).len(), 16);

    engine.submit_mulligan(first, vec![]).unwrap();
    assert!(engine.compute_valid_actions(first).is_empty());
    assert_eq!(engine.compute_valid_actions(second).len(), 16);

    engine.submit_mulligan(second, vec![]).unwrap();

    // During Main: inactive player has 0 valid actions; active player has PlayCard + EndTurn.
    assert!(engine.compute_valid_actions(second).is_empty());
    let valid_main = engine.compute_valid_actions(first);
    assert!(valid_main
        .iter()
        .any(|va| matches!(va.action, GameAction::EndTurn { player } if player == first)));
    assert!(valid_main
        .iter()
        .any(|va| matches!(va.action, GameAction::PlayCard { player, .. } if player == first)));

    // Summon a Rush minion and an enemy minion: Rush should only list enemy minion, not enemy hero.
    let rush_id = engine.summon_token(first, "rusher").unwrap();
    let enemy_id = engine.summon_token(second, "wisp").unwrap();
    let valid_after_rush = engine.compute_valid_actions(first);
    assert!(valid_after_rush.iter().any(|va| matches!(
        va.action,
        GameAction::Attack {
            attacker,
            defender,
            ..
        } if attacker == TargetRef::Minion(rush_id) && defender == TargetRef::Minion(enemy_id)
    )));
    assert!(!valid_after_rush.iter().any(|va| matches!(
        va.action,
        GameAction::Attack {
            attacker,
            defender,
            ..
        } if attacker == TargetRef::Minion(rush_id) && defender == TargetRef::Hero(second)
    )));

    // Concede -> GameOver -> 0 valid actions for both players.
    engine
        .apply_action(GameAction::Concede { player: first })
        .unwrap();
    assert!(engine.compute_valid_actions(first).is_empty());
    assert!(engine.compute_valid_actions(second).is_empty());
}
