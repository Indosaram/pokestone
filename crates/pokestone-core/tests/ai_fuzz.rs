use std::collections::HashSet;
use std::time::Instant;

use pokestone_core::ai::{choose_action, choose_mulligan};
use pokestone_core::{
    validate_deck, CardDatabase, CardDef, CardFinish, CardInstance, CardKind, DeckEntry,
    GameAction, GameEngine, GamePhase, HeroClass, Keyword, MinionInstance, OwnedCollection,
    PlayerId, PokemonType, Rarity, TargetRef, DECK_SIZE,
};

/// Builds a legal, curve-balanced 30-card deck for `class` from the 210-card Standard Core DB
/// and verifies it with `validate_deck`.
fn build_legal_class_deck(class: HeroClass, variant: usize) -> Vec<(String, CardFinish)> {
    let db = CardDatabase::standard_core();
    let mut class_cards = db.class_cards(class);
    let mut neutral_cards = db.neutral_cards();

    // Deterministic sort by (cost, id) so decks have a healthy mana curve.
    class_cards.sort_by(|a, b| a.def.cost.cmp(&b.def.cost).then_with(|| a.def.id.cmp(&b.def.id)));
    neutral_cards.sort_by(|a, b| a.def.cost.cmp(&b.def.cost).then_with(|| a.def.id.cmp(&b.def.id)));

    let mut deck: Vec<(String, CardFinish)> = Vec::with_capacity(DECK_SIZE);

    // Add class cards first (1 copy of Legendaries, up to 2 copies of low/mid cost non-Legendaries).
    for entry in &class_cards {
        if deck.len() >= 18 {
            break;
        }
        let max_copies = entry.def.rarity.max_copies_in_deck();
        let want = if entry.def.cost <= 5 {
            max_copies
        } else {
            1
        };
        for copy_idx in 0..want {
            if deck.len() >= 18 {
                break;
            }
            let finish = if (variant + copy_idx) % 7 == 0 {
                CardFinish::Golden
            } else {
                CardFinish::Normal
            };
            deck.push((entry.def.id.clone(), finish));
        }
    }

    // Fill remaining slots up to 30 with rotated neutral curve cards for matchup variety.
    let n_len = neutral_cards.len();
    let offset = (variant * 5) % n_len;
    for i in 0..n_len {
        if deck.len() >= DECK_SIZE {
            break;
        }
        let entry = neutral_cards[(offset + i) % n_len];
        let max_copies = entry.def.rarity.max_copies_in_deck();
        let want = if entry.def.cost <= 4 { max_copies } else { 1 };
        for _ in 0..want {
            if deck.len() >= DECK_SIZE {
                break;
            }
            deck.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }

    assert_eq!(deck.len(), DECK_SIZE, "deck for {:?} must have 30 cards", class);

    // Verify deck legality against complete Normal + Golden playset.
    let mut collection = OwnedCollection::complete_playset(CardFinish::Normal);
    for card in db.collectible_cards() {
        collection.set(
            card.def.id.clone(),
            CardFinish::Golden,
            card.def.rarity.max_copies_in_deck(),
        );
    }
    let entries: Vec<DeckEntry> = deck
        .iter()
        .map(|(id, finish)| DeckEntry::new(id.clone(), *finish))
        .collect();
    validate_deck(class, &entries, &collection)
        .unwrap_or_else(|e| panic!("generated deck for {:?} invalid: {:?}", class, e));

    deck
}

fn all_core_defs() -> Vec<CardDef> {
    CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|c| c.def.clone())
        .collect()
}

fn make_vanilla_minion_def(
    id: &str,
    pokemon_type: PokemonType,
    cost: u8,
    attack: i32,
    health: i32,
    keywords: Vec<Keyword>,
) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 25,
        class: None,
        pokemon_type,
        kind: CardKind::Minion,
        rarity: Rarity::Common,
        cost,
        attack: Some(attack),
        health: Some(health),
        keywords,
        spell_damage: 0,
        overload: 0,
        text: String::new(),
        collectible: true,
    }
}

fn setup_puzzle_engine(
    seed: u64,
    p1_class: HeroClass,
    p2_class: HeroClass,
    p1_hp: i32,
    p2_hp: i32,
) -> GameEngine {
    let dummy_def = make_vanilla_minion_def("dummy_card", PokemonType::Normal, 1, 1, 1, vec![]);
    let p1_deck = vec![("dummy_card".to_string(), CardFinish::Normal); 10];
    let p2_deck = vec![("dummy_card".to_string(), CardFinish::Normal); 10];
    let mut defs = all_core_defs();
    defs.push(dummy_def);

    let mut engine = GameEngine::new_match(seed, p1_class, p2_class, p1_deck, p2_deck, defs)
        .expect("create puzzle match");
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    // Put engine cleanly on P1's Main turn with empty hands and clean boards.
    engine.state.phase = GamePhase::Main;
    engine.state.active_player = PlayerId::P1;
    engine.state.turn_number = 5;
    for pid in [PlayerId::P1, PlayerId::P2] {
        let p = engine.state.player_mut(pid);
        p.hand.clear();
        p.board.clear();
        p.secrets.clear();
        p.mana = 0;
        p.max_mana = 5;
        p.hero.hero_power_used = true;
        p.hero.armor = 0;
        p.hero.weapon = None;
    }
    engine.state.player_mut(PlayerId::P1).hero.hp = p1_hp;
    engine.state.player_mut(PlayerId::P2).hero.hp = p2_hp;
    engine
}

fn push_board_minion(
    engine: &mut GameEngine,
    owner: PlayerId,
    card_id: &str,
    pokemon_type: PokemonType,
    attack: i32,
    health: i32,
    keywords: Vec<Keyword>,
) -> pokestone_core::EntityId {
    let eid = engine.state.alloc_entity_id();
    let seq = engine.state.alloc_summon_seq();
    let divine_shield = keywords.contains(&Keyword::DivineShield);
    let stealth = keywords.contains(&Keyword::Stealth);
    engine.state.player_mut(owner).board.push(MinionInstance {
        entity_id: eid,
        card_id: card_id.to_string(),
        owner,
        finish: CardFinish::Normal,
        pokemon_type,
        attack,
        health,
        max_health: health,
        keywords,
        spell_damage: 0,
        divine_shield,
        stealth,
        frozen: false,
        silenced: false,
        summoning_sick: false,
        attacks_this_turn: 0,
        summon_seq: seq,
    });
    eid
}

// ============================================================================
// (a) 100-match release fuzz suite across all 9 classes
// ============================================================================

#[test]
fn ai_fuzz_100_seeded_matches_across_all_9_classes() {
    const NUM_MATCHES: usize = 100;
    const MAX_TURNS_PER_MATCH: u32 = 90;
    const MAX_ACTIONS_PER_TURN: usize = 50;

    let defs = all_core_defs();
    let classes = HeroClass::ALL;
    let mut classes_seen: HashSet<HeroClass> = HashSet::new();

    let mut total_decisions: u64 = 0;
    let mut total_think_nanos: u128 = 0;
    let mut max_decision_nanos: u128 = 0;
    let mut total_turns: u64 = 0;
    let mut p1_wins: usize = 0;
    let mut p2_wins: usize = 0;
    let mut draws: usize = 0;
    let mut total_type_bursts: usize = 0;

    for match_idx in 0..NUM_MATCHES {
        let p1_class = classes[match_idx % classes.len()];
        let p2_class = classes[(match_idx + 1 + (match_idx / classes.len())) % classes.len()];
        classes_seen.insert(p1_class);
        classes_seen.insert(p2_class);

        let p1_deck = build_legal_class_deck(p1_class, match_idx);
        let p2_deck = build_legal_class_deck(p2_class, match_idx + 3);
        let seed = 0x504F_4B45_0000_0000u64 + (match_idx as u64) * 7919 + 17;

        let mut engine =
            GameEngine::new_match(seed, p1_class, p2_class, p1_deck, p2_deck, defs.clone())
                .unwrap_or_else(|e| panic!("match {} failed to start: {:?}", match_idx, e));

        // Mulligan phase for both players.
        for pid in [PlayerId::P1, PlayerId::P2] {
            let t0 = Instant::now();
            let action = choose_mulligan(&engine, pid);
            let dt = t0.elapsed().as_nanos();
            total_decisions += 1;
            total_think_nanos += dt;
            max_decision_nanos = max_decision_nanos.max(dt);

            engine.apply_action(action.clone()).unwrap_or_else(|e| {
                panic!(
                    "match {} mulligan illegal action {:?} for {:?}: {:?}",
                    match_idx, action, pid, e
                )
            });
        }

        assert_eq!(engine.state.phase, GamePhase::Main);

        let mut actions_this_turn = 0usize;
        let mut last_turn = engine.state.turn_number;

        while !matches!(engine.state.phase, GamePhase::GameOver { .. }) {
            assert!(
                engine.state.turn_number <= MAX_TURNS_PER_MATCH,
                "match {} ({:?} vs {:?}, seed={}) exceeded {} turns",
                match_idx,
                p1_class,
                p2_class,
                seed,
                MAX_TURNS_PER_MATCH
            );

            if engine.state.turn_number != last_turn {
                last_turn = engine.state.turn_number;
                actions_this_turn = 0;
            }
            actions_this_turn += 1;
            assert!(
                actions_this_turn <= MAX_ACTIONS_PER_TURN,
                "match {} turn {} exceeded {} actions without ending turn",
                match_idx,
                engine.state.turn_number,
                MAX_ACTIONS_PER_TURN
            );

            let active = engine.state.active_player;
            let t0 = Instant::now();
            let action = choose_action(&engine, active);
            let dt = t0.elapsed().as_nanos();

            total_decisions += 1;
            total_think_nanos += dt;
            max_decision_nanos = max_decision_nanos.max(dt);

            match &action {
                GameAction::Attack {
                    apply_type_effectiveness: true,
                    ..
                }
                | GameAction::PlayCard {
                    apply_type_effectiveness: true,
                    ..
                }
                | GameAction::UseHeroPower {
                    apply_type_effectiveness: true,
                    ..
                } => {
                    total_type_bursts += 1;
                }
                _ => {}
            }

            engine.apply_action(action.clone()).unwrap_or_else(|e| {
                panic!(
                    "match {} turn {} ({:?} vs {:?}) illegal AI action {:?}: {:?}",
                    match_idx, engine.state.turn_number, p1_class, p2_class, action, e
                )
            });
        }

        total_turns += engine.state.turn_number as u64;
        match engine.state.phase {
            GamePhase::GameOver {
                winner: Some(PlayerId::P1),
            } => p1_wins += 1,
            GamePhase::GameOver {
                winner: Some(PlayerId::P2),
            } => p2_wins += 1,
            GamePhase::GameOver { winner: None } => draws += 1,
            other => panic!("unexpected terminal phase: {:?}", other),
        }
    }

    assert_eq!(classes_seen.len(), 9, "all 9 classes must be exercised");
    assert_eq!(p1_wins + p2_wins + draws, NUM_MATCHES);

    let avg_think_ms = (total_think_nanos as f64 / total_decisions as f64) / 1_000_000.0;
    let max_think_ms = max_decision_nanos as f64 / 1_000_000.0;
    let avg_turns = total_turns as f64 / NUM_MATCHES as f64;

    println!(
        "[AI FUZZ SUMMARY] matches={} | classes=9/9 | P1_wins={} P2_wins={} draws={} | avg_turns={:.2} | decisions={} | type_bursts={} | avg_think={:.4}ms | max_think={:.4}ms",
        NUM_MATCHES,
        p1_wins,
        p2_wins,
        draws,
        avg_turns,
        total_decisions,
        total_type_bursts,
        avg_think_ms,
        max_think_ms
    );

    assert!(
        avg_think_ms < 50.0,
        "average AI think time {:.4}ms exceeded 50ms budget",
        avg_think_ms
    );
}

// ============================================================================
// (b) Type-Burst lethal puzzle tests
// ============================================================================

#[test]
fn ai_activates_type_burst_x2_for_exact_face_lethal() {
    // P1 (Fire) has a 5/4 Fire minion on board and 1 Type Burst charge.
    // P2 (Grass) has 10 HP and 0 armor.
    // Normal attack deals 5 (not lethal); Fire -> Grass x2 deals 10 (EXACT LETHAL).
    let mut engine = setup_puzzle_engine(1001, HeroClass::Fire, HeroClass::Grass, 20, 10);
    engine.state.player_mut(PlayerId::P1).hero.type_burst_charges = 1;
    let attacker_id = push_board_minion(
        &mut engine,
        PlayerId::P1,
        "fire_09",
        PokemonType::Fire,
        5,
        4,
        vec![],
    );

    let turn_before = engine.state.turn_number;
    let action = choose_action(&engine, PlayerId::P1);
    assert_eq!(
        action,
        GameAction::Attack {
            player: PlayerId::P1,
            attacker: TargetRef::Minion(attacker_id),
            defender: TargetRef::Hero(PlayerId::P2),
            apply_type_effectiveness: true,
        },
        "AI must activate apply_type_effectiveness: true for x2 Fire->Grass lethal"
    );

    engine.apply_action(action).expect("apply lethal burst");
    assert_eq!(engine.state.turn_number, turn_before);
    assert_eq!(
        engine.state.phase,
        GamePhase::GameOver {
            winner: Some(PlayerId::P1)
        }
    );
    assert_eq!(engine.state.player(PlayerId::P1).hero.type_burst_charges, 0);
}

#[test]
fn ai_finds_two_step_type_burst_lethal_and_wins_same_turn() {
    // P1 has a 4/4 Fire minion and a 3/3 Normal minion; 1 Type Burst charge.
    // P2 (Grass) has 11 HP. Normal damage = 7 < 11; Fire x2 (8) + Normal (3) = 11 (exact lethal).
    let mut engine = setup_puzzle_engine(1002, HeroClass::Fire, HeroClass::Grass, 20, 11);
    engine.state.player_mut(PlayerId::P1).hero.type_burst_charges = 1;
    push_board_minion(
        &mut engine,
        PlayerId::P1,
        "fire_09",
        PokemonType::Fire,
        4,
        4,
        vec![],
    );
    push_board_minion(
        &mut engine,
        PlayerId::P1,
        "neutral_01",
        PokemonType::Normal,
        3,
        3,
        vec![],
    );

    let start_turn = engine.state.turn_number;
    let mut used_type_burst = false;

    for _ in 0..5 {
        if matches!(engine.state.phase, GamePhase::GameOver { .. }) {
            break;
        }
        let action = choose_action(&engine, PlayerId::P1);
        if matches!(
            action,
            GameAction::Attack {
                apply_type_effectiveness: true,
                ..
            }
        ) {
            used_type_burst = true;
        }
        engine.apply_action(action).expect("apply lethal step");
    }

    assert!(used_type_burst, "AI must activate Type Burst x2");
    assert_eq!(engine.state.turn_number, start_turn, "must win on exact same turn");
    assert_eq!(
        engine.state.phase,
        GamePhase::GameOver {
            winner: Some(PlayerId::P1)
        }
    );
}

#[test]
fn ai_uses_type_burst_x2_to_clear_blocking_taunt_for_lethal() {
    // P1 (Fire) has a 3/3 Fire minion and a 6/6 Normal minion; 1 Type Burst charge.
    // P2 (Water) has 6 HP and a 2/6 Grass Taunt minion blocking face.
    // Without Type Burst: both minions must attack the 2/6 Taunt -> 0 damage left for face.
    // With Type Burst x2 on Fire -> Grass Taunt (3 * 2 = 6): kills Taunt in 1 hit,
    // then the 6/6 Normal minion hits P2 hero for exact lethal!
    let mut engine = setup_puzzle_engine(1003, HeroClass::Fire, HeroClass::Water, 20, 6);
    engine.state.player_mut(PlayerId::P1).hero.type_burst_charges = 1;

    let fire_id = push_board_minion(
        &mut engine,
        PlayerId::P1,
        "fire_02",
        PokemonType::Fire,
        3,
        3,
        vec![],
    );
    push_board_minion(
        &mut engine,
        PlayerId::P1,
        "neutral_big",
        PokemonType::Normal,
        6,
        6,
        vec![],
    );
    let taunt_id = push_board_minion(
        &mut engine,
        PlayerId::P2,
        "grass_taunt",
        PokemonType::Grass,
        2,
        6,
        vec![Keyword::Taunt],
    );

    let start_turn = engine.state.turn_number;
    let first_action = choose_action(&engine, PlayerId::P1);
    assert_eq!(
        first_action,
        GameAction::Attack {
            player: PlayerId::P1,
            attacker: TargetRef::Minion(fire_id),
            defender: TargetRef::Minion(taunt_id),
            apply_type_effectiveness: true,
        },
        "AI must activate Type Burst x2 on Fire minion to clear the 2/6 Grass Taunt"
    );
    engine.apply_action(first_action).expect("clear taunt with x2");

    let second_action = choose_action(&engine, PlayerId::P1);
    engine.apply_action(second_action).expect("finish lethal");

    assert_eq!(engine.state.turn_number, start_turn);
    assert_eq!(
        engine.state.phase,
        GamePhase::GameOver {
            winner: Some(PlayerId::P1)
        }
    );
}

// ============================================================================
// (c) Mulligan, Trading, Discover & Determinism unit tests
// ============================================================================

#[test]
fn ai_mulligan_keeps_low_curve_and_replaces_expensive_cards() {
    let defs = all_core_defs();
    let p1_deck = build_legal_class_deck(HeroClass::Fire, 0);
    let p2_deck = build_legal_class_deck(HeroClass::Water, 1);
    let mut engine = GameEngine::new_match(42, HeroClass::Fire, HeroClass::Water, p1_deck, p2_deck, defs)
        .expect("create match");

    // Set deterministic opening hand for P1: costs [1, 2, 6, 8].
    let hand = &mut engine.state.player_mut(PlayerId::P1).hand;
    hand.clear();
    for (idx, (cid, cost)) in [
        ("fire_01", 1u8),
        ("fire_04", 2u8),
        ("fire_11", 6u8),
        ("fire_14", 8u8),
    ]
    .into_iter()
    .enumerate()
    {
        hand.push(CardInstance {
            entity_id: pokestone_core::EntityId(900 + idx as u64),
            card_id: cid.to_string(),
            finish: CardFinish::Normal,
            cost,
            owner: PlayerId::P1,
        });
    }

    let mulligan = choose_mulligan(&engine, PlayerId::P1);
    assert_eq!(
        mulligan,
        GameAction::Mulligan {
            player: PlayerId::P1,
            replace_indices: vec![2, 3],
        }
    );
    engine.apply_action(mulligan).expect("apply mulligan");
}

#[test]
fn ai_prefers_favorable_poisonous_trade_into_large_minion() {
    let mut engine = setup_puzzle_engine(1004, HeroClass::DarkPoison, HeroClass::SteelRock, 25, 25);
    engine.state.player_mut(PlayerId::P1).hero.type_burst_charges = 0;

    let poison_id = push_board_minion(
        &mut engine,
        PlayerId::P1,
        "poison_viper",
        PokemonType::Poison,
        1,
        1,
        vec![Keyword::Poisonous],
    );
    let giant_id = push_board_minion(
        &mut engine,
        PlayerId::P2,
        "steel_giant",
        PokemonType::Steel,
        7,
        8,
        vec![],
    );

    let action = choose_action(&engine, PlayerId::P1);
    assert_eq!(
        action,
        GameAction::Attack {
            player: PlayerId::P1,
            attacker: TargetRef::Minion(poison_id),
            defender: TargetRef::Minion(giant_id),
            apply_type_effectiveness: false,
        }
    );
    engine.apply_action(action).expect("apply poisonous trade");
    assert!(engine.state.player(PlayerId::P2).board.is_empty());
}

#[test]
fn ai_decisions_are_fully_deterministic() {
    let run_match = |seed: u64| -> (Vec<GameAction>, GamePhase, u32) {
        let defs = all_core_defs();
        let p1_deck = build_legal_class_deck(HeroClass::Esper, 2);
        let p2_deck = build_legal_class_deck(HeroClass::Grass, 5);
        let mut engine =
            GameEngine::new_match(seed, HeroClass::Esper, HeroClass::Grass, p1_deck, p2_deck, defs)
                .unwrap();

        let mut trace = Vec::new();
        for pid in [PlayerId::P1, PlayerId::P2] {
            let a = choose_mulligan(&engine, pid);
            engine.apply_action(a.clone()).unwrap();
            trace.push(a);
        }
        while !matches!(engine.state.phase, GamePhase::GameOver { .. }) {
            let active = engine.state.active_player;
            let a = choose_action(&engine, active);
            engine.apply_action(a.clone()).unwrap();
            trace.push(a);
        }
        (trace, engine.state.phase, engine.state.turn_number)
    };

    let (trace_a, phase_a, turns_a) = run_match(998877);
    let (trace_b, phase_b, turns_b) = run_match(998877);
    assert_eq!(trace_a, trace_b);
    assert_eq!(phase_a, phase_b);
    assert_eq!(turns_a, turns_b);
}
