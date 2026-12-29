//! Exhaustive TDD integration tests for all 18 Hearthstone keywords and the
//! 2x/game Type Effectiveness damage interaction matrix in `pokestone-core`.

use pokestone_core::{
    CardDef, CardEffect, CardFinish, CardInstance, CardKind, DeathrattleEffect, Effectiveness,
    EngineError, EntityId, GameAction, GameEngine, GameEvent, HeroClass, Keyword, PlayerId,
    PokemonType, Rarity, SecretBehavior, TargetRef,
};

#[allow(clippy::too_many_arguments)]
fn make_minion(
    id: &str,
    class: Option<HeroClass>,
    pokemon_type: PokemonType,
    cost: u8,
    attack: i32,
    health: i32,
    keywords: Vec<Keyword>,
    spell_damage: i32,
    overload: u8,
) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 25,
        class,
        pokemon_type,
        kind: CardKind::Minion,
        rarity: Rarity::Common,
        cost,
        attack: Some(attack),
        health: Some(health),
        keywords,
        spell_damage,
        overload,
        text: String::new(),
        collectible: true,
    }
}

fn make_spell(
    id: &str,
    pokemon_type: PokemonType,
    cost: u8,
    keywords: Vec<Keyword>,
    overload: u8,
) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 0,
        class: None,
        pokemon_type,
        kind: CardKind::Spell,
        rarity: Rarity::Common,
        cost,
        attack: None,
        health: None,
        keywords,
        spell_damage: 0,
        overload,
        text: String::new(),
        collectible: true,
    }
}

fn make_weapon(
    id: &str,
    pokemon_type: PokemonType,
    cost: u8,
    attack: i32,
    durability: i32,
    keywords: Vec<Keyword>,
) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 0,
        class: None,
        pokemon_type,
        kind: CardKind::Weapon,
        rarity: Rarity::Common,
        cost,
        attack: Some(attack),
        health: Some(durability),
        keywords,
        spell_damage: 0,
        overload: 0,
        text: String::new(),
        collectible: true,
    }
}

fn make_secret(id: &str, pokemon_type: PokemonType, cost: u8) -> CardDef {
    CardDef {
        id: id.to_string(),
        name: id.to_string(),
        dex_id: 0,
        class: None,
        pokemon_type,
        kind: CardKind::Secret,
        rarity: Rarity::Rare,
        cost,
        attack: None,
        health: None,
        keywords: vec![Keyword::Secret],
        spell_damage: 0,
        overload: 0,
        text: String::new(),
        collectible: true,
    }
}

fn filler_deck(card_id: &str) -> Vec<(String, CardFinish)> {
    (0..30)
        .map(|_| (card_id.to_string(), CardFinish::Normal))
        .collect()
}

/// Creates a started match in Main phase with `active_player` having 10 mana
/// and an empty hand so tests can deterministically inject cards.
fn setup_sandbox_match(
    seed: u64,
    p1_class: HeroClass,
    p2_class: HeroClass,
    mut defs: Vec<CardDef>,
) -> (GameEngine, PlayerId, PlayerId) {
    defs.push(make_minion(
        "wisp",
        None,
        PokemonType::Normal,
        0,
        1,
        1,
        vec![],
        0,
        0,
    ));
    let mut engine = GameEngine::new_match(
        seed,
        p1_class,
        p2_class,
        filler_deck("wisp"),
        filler_deck("wisp"),
        defs,
    )
    .expect("create match");
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    let active = engine.state.active_player;
    let opp = active.opponent();
    for pid in [PlayerId::P1, PlayerId::P2] {
        let p = engine.state.player_mut(pid);
        p.hand.clear();
        p.max_mana = 10;
        p.mana = 10;
        p.hero.armor = 0;
    }
    engine.state.event_queue.clear();
    (engine, active, opp)
}

fn add_card_to_hand(engine: &mut GameEngine, player: PlayerId, card_id: &str) -> usize {
    let cost = engine.card_def(card_id).expect("card def exists").cost;
    let entity_id = engine.state.alloc_entity_id();
    let hand = &mut engine.state.player_mut(player).hand;
    hand.push(CardInstance {
        entity_id,
        card_id: card_id.to_string(),
        finish: CardFinish::Normal,
        cost,
        owner: player,
    });
    hand.len() - 1
}

fn summon_ready_minion(engine: &mut GameEngine, player: PlayerId, card_id: &str) -> EntityId {
    let eid = engine.summon_token(player, card_id).expect("summon token");
    if let Some(m) = engine
        .state
        .player_mut(player)
        .board
        .iter_mut()
        .find(|m| m.entity_id == eid)
    {
        m.summoning_sick = false;
    }
    eid
}

// ============================================================================
// PART A: ALL 18 HEARTHSTONE KEYWORDS INDIVIDUALLY
// ============================================================================

#[test]
fn taunt_blocks_non_taunt_attacks_unless_stealthed_or_silenced() {
    let defs = vec![
        make_minion("attacker", None, PokemonType::Normal, 1, 3, 4, vec![], 0, 0),
        make_minion(
            "taunt_guard",
            None,
            PokemonType::Normal,
            2,
            2,
            5,
            vec![Keyword::Taunt],
            0,
            0,
        ),
        make_minion(
            "stealth_taunt",
            None,
            PokemonType::Normal,
            2,
            2,
            5,
            vec![Keyword::Taunt, Keyword::Stealth],
            0,
            0,
        ),
        make_minion("bystander", None, PokemonType::Normal, 1, 1, 4, vec![], 0, 0),
        make_spell("bolt", PokemonType::Fire, 1, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(101, HeroClass::Fire, HeroClass::Water, defs);
    engine.register_card_effect("bolt", CardEffect::DealDamage { amount: 2, freeze: false });

    let atk = summon_ready_minion(&mut engine, active, "attacker");
    let stealth_taunt = summon_ready_minion(&mut engine, opp, "stealth_taunt");
    let bystander = summon_ready_minion(&mut engine, opp, "bystander");

    // Taunt + Stealth does NOT block attacks against enemy hero or other minions.
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(atk),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .expect("stealth taunt must not block hero attack");
    assert_eq!(engine.state.player(opp).hero.hp, 27);

    // Refresh attacker and unstealth the Taunt minion -> now Taunt blocks hero and bystander.
    engine.state.player_mut(active).board[0].attacks_this_turn = 0;
    engine
        .state
        .player_mut(opp)
        .board
        .iter_mut()
        .find(|m| m.entity_id == stealth_taunt)
        .unwrap()
        .stealth = false;

    let before = engine.state.clone();
    let err_hero = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(atk),
        defender: TargetRef::Hero(opp),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err_hero, Err(EngineError::InvalidTarget(_))));
    assert_eq!(engine.state, before);

    let err_bystander = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(atk),
        defender: TargetRef::Minion(bystander),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err_bystander, Err(EngineError::InvalidTarget(_))));
    assert_eq!(engine.state, before);

    // Spells bypass Taunt cleanly.
    let bolt_idx = add_card_to_hand(&mut engine, active, "bolt");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: bolt_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("spell bypasses taunt");
    assert_eq!(engine.state.player(opp).hero.hp, 25);

    // Attacking the unstealthed Taunt minion itself is legal.
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(atk),
            defender: TargetRef::Minion(stealth_taunt),
            apply_type_effectiveness: false,
        })
        .expect("attacking taunt minion is legal");
}

#[test]
fn battlecry_triggers_only_when_played_from_hand_never_when_summoned() {
    let defs = vec![
        make_minion(
            "bc_pikachu",
            None,
            PokemonType::Electric,
            2,
            2,
            2,
            vec![Keyword::Battlecry],
            0,
            0,
        ),
        make_spell("summon_bc_spell", PokemonType::Normal, 1, vec![], 0),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(102, HeroClass::Electric, HeroClass::Fire, defs);
    engine.register_card_effect(
        "bc_pikachu",
        CardEffect::DealDamage {
            amount: 3,
            freeze: false,
        },
    );
    engine.register_card_effect(
        "summon_bc_spell",
        CardEffect::SummonToken {
            token_card_id: "bc_pikachu".to_string(),
            count: 1,
        },
    );

    // 1. Summoning directly via summon_token must NEVER trigger Battlecry.
    engine.summon_token(active, "bc_pikachu").unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 30);

    // 2. Summoning via a spell's SummonToken effect must NEVER trigger Battlecry.
    let spell_idx = add_card_to_hand(&mut engine, active, "summon_bc_spell");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: spell_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).board.len(), 2);
    assert_eq!(engine.state.player(opp).hero.hp, 30);

    // 3. Playing from hand MUST trigger Battlecry.
    let hand_idx = add_card_to_hand(&mut engine, active, "bc_pikachu");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: hand_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).board.len(), 3);
    assert_eq!(engine.state.player(opp).hero.hp, 27);
}

#[test]
fn deathrattle_triggers_in_summon_seq_order_and_silenced_deathrattle_is_skipped() {
    let defs = vec![
        make_minion("dr_1", None, PokemonType::Normal, 1, 1, 2, vec![Keyword::Deathrattle], 0, 0),
        make_minion("dr_2", None, PokemonType::Normal, 1, 1, 2, vec![Keyword::Deathrattle], 0, 0),
        make_minion("dr_3", None, PokemonType::Normal, 1, 1, 2, vec![Keyword::Deathrattle], 0, 0),
        make_spell("wipe", PokemonType::Fire, 2, vec![], 0),
        make_spell("hush", PokemonType::Psychic, 0, vec![Keyword::Silence], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(103, HeroClass::Fire, HeroClass::Grass, defs);
    engine.register_deathrattle(
        "dr_1",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 1,
        },
    );
    engine.register_deathrattle(
        "dr_2",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 2,
        },
    );
    engine.register_deathrattle(
        "dr_3",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 4,
        },
    );
    engine.register_card_effect("wipe", CardEffect::DealDamageAllMinions { amount: 3 });
    engine.register_card_effect("hush", CardEffect::SilenceTarget);

    let e1 = engine.summon_token(active, "dr_1").unwrap();
    let e2 = engine.summon_token(opp, "dr_2").unwrap();
    let e3 = engine.summon_token(active, "dr_3").unwrap();

    // Silence dr_2 so its Deathrattle must NOT trigger.
    let hush_idx = add_card_to_hand(&mut engine, active, "hush");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: hush_idx,
            target: Some(TargetRef::Minion(e2)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    engine.state.event_queue.clear();
    let wipe_idx = add_card_to_hand(&mut engine, active, "wipe");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: wipe_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    let triggered: Vec<EntityId> = engine
        .state
        .event_queue
        .iter()
        .filter_map(|ev| match ev {
            GameEvent::DeathrattleTriggered { entity_id, .. } => Some(*entity_id),
            _ => None,
        })
        .collect();
    assert_eq!(triggered, vec![e1, e3]);
    // dr_1 dealt 1 and dr_3 dealt 4 to opp; silenced dr_2 dealt 0 to active.
    assert_eq!(engine.state.player(opp).hero.hp, 25);
    assert_eq!(engine.state.player(active).hero.hp, 30);
}

#[test]
fn divine_shield_absorbs_damage_once_and_prevents_lifesteal_and_poisonous() {
    let defs = vec![
        make_minion(
            "ls_poison",
            None,
            PokemonType::Dark,
            3,
            5,
            5,
            vec![Keyword::Lifesteal, Keyword::Poisonous],
            0,
            0,
        ),
        make_minion(
            "ds_wall",
            None,
            PokemonType::Steel,
            2,
            1,
            1,
            vec![Keyword::DivineShield],
            0,
            0,
        ),
        make_spell("ping", PokemonType::Fire, 1, vec![], 0),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(104, HeroClass::DarkPoison, HeroClass::SteelRock, defs);
    engine.register_card_effect("ping", CardEffect::DealDamage { amount: 1, freeze: false });
    engine.state.player_mut(active).hero.hp = 20;

    let atk = summon_ready_minion(&mut engine, active, "ls_poison");
    let def = summon_ready_minion(&mut engine, opp, "ds_wall");

    // 5-damage Lifesteal+Poisonous hit into Divine Shield: pops shield, 0 HP loss, 0 heal, survives!
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(atk),
            defender: TargetRef::Minion(def),
            apply_type_effectiveness: false,
        })
        .unwrap();

    let wall = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == def)
        .expect("ds_wall survives absorbed hit");
    assert_eq!(wall.health, 1);
    assert!(!wall.divine_shield);
    assert_eq!(engine.state.player(active).hero.hp, 20);
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::DivineShieldPopped { entity_id } if *entity_id == def)));

    // Second 1-damage ping now kills ds_wall.
    let ping_idx = add_card_to_hand(&mut engine, active, "ping");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ping_idx,
            target: Some(TargetRef::Minion(def)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(engine.state.player(opp).board.is_empty());
}

#[test]
fn charge_attacks_hero_and_minions_immediately_on_turn_played() {
    let defs = vec![
        make_minion(
            "charger",
            None,
            PokemonType::Fire,
            2,
            3,
            2,
            vec![Keyword::Charge],
            0,
            0,
        ),
        make_minion("target_dummy", None, PokemonType::Normal, 1, 0, 5, vec![], 0, 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(105, HeroClass::Fire, HeroClass::Water, defs);
    let dummy = summon_ready_minion(&mut engine, opp, "target_dummy");

    let c1_idx = add_card_to_hand(&mut engine, active, "charger");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: c1_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let c1 = engine.state.player(active).board[0].entity_id;

    // Attack enemy hero on turn played.
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(c1),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 27);

    // Second Charge minion attacks enemy minion on turn played.
    let c2_idx = add_card_to_hand(&mut engine, active, "charger");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: c2_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let c2 = engine.state.player(active).board[1].entity_id;

    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(c2),
            defender: TargetRef::Minion(dummy),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).board[0].health, 2);
}

#[test]
fn rush_attacks_minions_only_on_turn_played_and_hero_next_turn() {
    let defs = vec![
        make_minion("rusher", None, PokemonType::Electric, 2, 3, 4, vec![Keyword::Rush], 0, 0),
        make_minion("dummy", None, PokemonType::Normal, 1, 1, 5, vec![], 0, 0),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(106, HeroClass::Electric, HeroClass::Water, defs);
    let dummy = summon_ready_minion(&mut engine, opp, "dummy");

    let idx = add_card_to_hand(&mut engine, active, "rusher");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let rusher = engine.state.player(active).board[0].entity_id;

    // Cannot attack enemy hero on turn played.
    let before = engine.state.clone();
    let err = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(rusher),
        defender: TargetRef::Hero(opp),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err, Err(EngineError::IllegalAction(_))));
    assert_eq!(engine.state, before);

    // Can attack enemy minion on turn played.
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(rusher),
            defender: TargetRef::Minion(dummy),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).board[0].health, 2);

    // Advance to active player's next turn -> Rush minion can now attack enemy hero.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(rusher),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 27);
}

#[test]
fn windfury_allows_two_attacks_per_turn_and_rejects_third() {
    let defs = vec![
        make_minion(
            "wf_bird",
            None,
            PokemonType::Flying,
            3,
            3,
            4,
            vec![Keyword::Windfury],
            0,
            0,
        ),
        make_weapon(
            "wf_blade",
            PokemonType::Steel,
            2,
            2,
            3,
            vec![Keyword::Windfury],
        ),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(107, HeroClass::Fire, HeroClass::Grass, defs);
    let bird = summon_ready_minion(&mut engine, active, "wf_bird");

    for _ in 0..2 {
        engine
            .apply_action(GameAction::Attack {
                player: active,
                attacker: TargetRef::Minion(bird),
                defender: TargetRef::Hero(opp),
                apply_type_effectiveness: false,
            })
            .unwrap();
    }
    assert_eq!(engine.state.player(opp).hero.hp, 24);

    // 3rd minion attack rejected without mutating state.
    let before = engine.state.clone();
    let err = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(bird),
        defender: TargetRef::Hero(opp),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err, Err(EngineError::IllegalAction(_))));
    assert_eq!(engine.state, before);

    // Windfury weapon allows 2 hero attacks and rejects 3rd.
    let w_idx = add_card_to_hand(&mut engine, active, "wf_blade");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: w_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    for _ in 0..2 {
        engine
            .apply_action(GameAction::Attack {
                player: active,
                attacker: TargetRef::Hero(active),
                defender: TargetRef::Hero(opp),
                apply_type_effectiveness: false,
            })
            .unwrap();
    }
    assert_eq!(engine.state.player(opp).hero.hp, 20);
    let err3 = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Hero(active),
        defender: TargetRef::Hero(opp),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err3, Err(EngineError::IllegalAction(_))));
}

#[test]
fn stealth_untargetable_by_opponent_until_dealing_damage() {
    let defs = vec![
        make_minion(
            "ninja",
            None,
            PokemonType::Dark,
            2,
            3,
            4,
            vec![Keyword::Stealth],
            0,
            0,
        ),
        make_minion("fighter", None, PokemonType::Normal, 2, 2, 5, vec![], 0, 0),
        make_minion(
            "ds_zero",
            None,
            PokemonType::Steel,
            1,
            0,
            2,
            vec![Keyword::DivineShield],
            0,
            0,
        ),
        make_spell("zap", PokemonType::Electric, 1, vec![], 0),
        make_spell("aoe_zap", PokemonType::Electric, 2, vec![], 0),
        make_spell("buff_self", PokemonType::Normal, 1, vec![], 0),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(108, HeroClass::DarkPoison, HeroClass::Esper, defs);
    engine.register_card_effect("zap", CardEffect::DealDamage { amount: 2, freeze: false });
    engine.register_card_effect(
        "aoe_zap",
        CardEffect::DealDamageAoe {
            amount: 1,
            include_hero: false,
            freeze: false,
        },
    );
    engine.register_card_effect(
        "buff_self",
        CardEffect::BuffMinion {
            attack: 1,
            health: 1,
            grant_keyword: None,
        },
    );

    let ninja = summon_ready_minion(&mut engine, opp, "ninja");
    let fighter = summon_ready_minion(&mut engine, active, "fighter");

    // Opponent cannot attack or spell-target Stealthed minion.
    let err_atk = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(fighter),
        defender: TargetRef::Minion(ninja),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err_atk, Err(EngineError::InvalidTarget(_))));

    let zap_idx = add_card_to_hand(&mut engine, active, "zap");
    let err_spell = engine.apply_action(GameAction::PlayCard {
        player: active,
        hand_index: zap_idx,
        target: Some(TargetRef::Minion(ninja)),
        position: None,
        choose_one_index: None,
        apply_type_effectiveness: false,
    });
    assert!(matches!(err_spell, Err(EngineError::InvalidTarget(_))));

    // Untargeted AoE DOES hit Stealthed minion.
    let aoe_idx = add_card_to_hand(&mut engine, active, "aoe_zap");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: aoe_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).board[0].health, 3);
    assert!(engine.state.player(opp).board[0].stealth);

    // Put a 0-attack Divine Shield minion on `active`'s board, pass turn to `opp`.
    let ds = summon_ready_minion(&mut engine, active, "ds_zero");
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    // Controller CAN target own Stealthed minion with a buff.
    let buff_idx = add_card_to_hand(&mut engine, opp, "buff_self");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: buff_idx,
            target: Some(TargetRef::Minion(ninja)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).board[0].attack, 4);

    // Attacking Divine Shield deals 0 actual damage -> Stealth is NOT broken!
    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Minion(ninja),
            defender: TargetRef::Minion(ds),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(
        engine.state.player(opp).board[0].stealth,
        "dealing 0 actual damage to Divine Shield must not break Stealth"
    );

    // Refresh ninja and deal real damage to active's hero -> Stealth breaks!
    engine.state.player_mut(opp).board[0].attacks_this_turn = 0;
    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Minion(ninja),
            defender: TargetRef::Hero(active),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(!engine.state.player(opp).board[0].stealth);
}

#[test]
fn lifesteal_heals_controller_hero_for_actual_damage_dealt() {
    let defs = vec![
        make_minion(
            "leech",
            None,
            PokemonType::Grass,
            2,
            4,
            5,
            vec![Keyword::Lifesteal],
            0,
            0,
        ),
        make_spell("drain_spell", PokemonType::Ghost, 2, vec![Keyword::Lifesteal], 0),
        make_minion("sd_ally", None, PokemonType::Psychic, 2, 1, 3, vec![Keyword::SpellDamage], 2, 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(109, HeroClass::Ghost, HeroClass::Fire, defs);
    engine.register_card_effect(
        "drain_spell",
        CardEffect::DealDamage {
            amount: 3,
            freeze: false,
        },
    );

    engine.state.player_mut(active).hero.hp = 18;
    let leech = summon_ready_minion(&mut engine, active, "leech");
    let _sd = summon_ready_minion(&mut engine, active, "sd_ally");

    // 4-attack Lifesteal minion attacks enemy hero -> heals 4 (18 -> 22).
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(leech),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.hp, 22);

    // Lifesteal spell (base 3 + Spell Damage 2 = 5) -> heals 5 (22 -> 27).
    let spell_idx = add_card_to_hand(&mut engine, active, "drain_spell");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: spell_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 21);
    assert_eq!(engine.state.player(active).hero.hp, 27);
}

#[test]
fn poisonous_destroys_minion_on_ge_one_damage_but_not_hero() {
    let defs = vec![
        make_minion(
            "viper",
            None,
            PokemonType::Poison,
            2,
            1,
            5,
            vec![Keyword::Poisonous],
            0,
            0,
        ),
        make_minion("giant", None, PokemonType::Normal, 5, 1, 12, vec![], 0, 0),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(110, HeroClass::DarkPoison, HeroClass::SteelRock, defs);
    let viper1 = summon_ready_minion(&mut engine, active, "viper");
    let viper2 = summon_ready_minion(&mut engine, active, "viper");
    let giant = summon_ready_minion(&mut engine, opp, "giant");

    // 1/5 Poisonous kills 1/12 Giant.
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(viper1),
            defender: TargetRef::Minion(giant),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(engine.state.player(opp).board.is_empty());

    // 1/5 Poisonous attacking enemy Hero deals only 1 damage (does NOT kill Hero).
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(viper2),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 29);
}

#[test]
fn freeze_misses_next_attack_and_thaws_at_controller_turn_end_only_if_could_have_attacked() {
    let defs = vec![
        make_minion(
            "ice_elem",
            None,
            PokemonType::Ice,
            3,
            2,
            6,
            vec![Keyword::Freeze],
            0,
            0,
        ),
        make_minion("bruiser", None, PokemonType::Normal, 2, 2, 8, vec![], 0, 0),
        make_spell("frost_ray", PokemonType::Ice, 1, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(111, HeroClass::Water, HeroClass::Fire, defs);
    engine.register_card_effect("frost_ray", CardEffect::FreezeEnemies { all_enemies: false });

    let bruiser = summon_ready_minion(&mut engine, active, "bruiser");
    let ice_elem = summon_ready_minion(&mut engine, opp, "ice_elem");

    // Bruiser attacks Ice Elemental on active's turn -> Bruiser becomes Frozen AFTER attacking (`attacks_this_turn == 1`).
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(bruiser),
            defender: TargetRef::Minion(ice_elem),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(engine.state.player(active).board[0].frozen);

    // End active's turn: Bruiser ALREADY attacked this turn -> MUST STAY FROZEN!
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    assert!(
        engine.state.player(active).board[0].frozen,
        "minion frozen after attacking must stay frozen for its next turn"
    );

    // End opp's turn -> now active's next turn starts, Bruiser is still frozen and cannot attack.
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    let err = engine.apply_action(GameAction::Attack {
        player: active,
        attacker: TargetRef::Minion(bruiser),
        defender: TargetRef::Hero(opp),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err, Err(EngineError::IllegalAction(_))));

    // End active's turn: Bruiser could have attacked this turn and did not -> THAWS!
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    assert!(
        !engine.state.player(active).board[0].frozen,
        "frozen minion that missed its attack opportunity must thaw at controller's turn end"
    );
}

#[test]
fn silence_strips_all_keywords_buffs_freeze_divine_shield_taunt_deathrattle_and_spell_damage() {
    let defs = vec![
        make_minion(
            "super_unit",
            None,
            PokemonType::Psychic,
            4,
            2,
            3,
            vec![
                Keyword::Taunt,
                Keyword::DivineShield,
                Keyword::Deathrattle,
                Keyword::SpellDamage,
            ],
            2,
            0,
        ),
        make_spell("buff", PokemonType::Normal, 1, vec![], 0),
        make_spell("freeze_one", PokemonType::Ice, 1, vec![], 0),
        make_spell("fire_ping", PokemonType::Fire, 1, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(112, HeroClass::Esper, HeroClass::Fire, defs);
    engine.register_deathrattle(
        "super_unit",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 5,
        },
    );
    engine.register_card_effect(
        "buff",
        CardEffect::BuffMinion {
            attack: 3,
            health: 4,
            grant_keyword: Some(Keyword::Windfury),
        },
    );
    engine.register_card_effect("freeze_one", CardEffect::FreezeEnemies { all_enemies: false });
    engine.register_card_effect(
        "fire_ping",
        CardEffect::DealDamage {
            amount: 1,
            freeze: false,
        },
    );

    let unit = summon_ready_minion(&mut engine, active, "super_unit");

    // Buff to 5/7 + Windfury, then freeze it.
    let buff_idx = add_card_to_hand(&mut engine, active, "buff");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: buff_idx,
            target: Some(TargetRef::Minion(unit)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine.state.player_mut(active).board[0].frozen = true;
    assert_eq!(engine.state.player(active).board[0].attack, 5);
    assert_eq!(engine.state.player(active).board[0].health, 7);
    assert_eq!(engine.state.player(active).board[0].spell_damage, 2);

    // Silence the unit!
    let unit_def = engine.card_def("super_unit").unwrap().clone();
    let defs = std::collections::HashMap::from([(unit_def.id.clone(), unit_def)]);
    pokestone_core::keywords::silence_minion(&mut engine.state, &defs, unit).unwrap();

    let m = &engine.state.player(active).board[0];
    assert!(m.silenced);
    assert!(m.keywords.is_empty());
    assert!(!m.divine_shield);
    assert!(!m.frozen);
    assert!(!m.stealth);
    assert_eq!(m.spell_damage, 0);
    // Base stats restored (2/3, clamped from 7 to 3).
    assert_eq!(m.attack, 2);
    assert_eq!(m.max_health, 3);
    assert_eq!(m.health, 3);

    // Spell Damage +2 is gone -> fire_ping deals only 1 damage to opp hero.
    let ping_idx = add_card_to_hand(&mut engine, active, "fire_ping");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ping_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 29);

    // Killing the silenced unit does NOT trigger its Deathrattle.
    engine.state.player_mut(active).board[0].health = 0;
    engine.resolve_deaths();
    assert_eq!(engine.state.player(opp).hero.hp, 29);
}

#[test]
fn discover_presents_three_class_or_neutral_options_and_adds_choice_to_hand() {
    let defs = vec![
        make_spell("discover_spell", PokemonType::Psychic, 1, vec![Keyword::Discover], 0),
        make_minion("fire_a", Some(HeroClass::Fire), PokemonType::Fire, 1, 2, 1, vec![], 0, 0),
        make_minion("fire_b", Some(HeroClass::Fire), PokemonType::Fire, 2, 3, 2, vec![], 0, 0),
        make_minion("neutral_a", None, PokemonType::Normal, 1, 1, 2, vec![], 0, 0),
        make_minion("water_only", Some(HeroClass::Water), PokemonType::Water, 2, 2, 3, vec![], 0, 0),
    ];

    let (mut engine, active, _opp) = setup_sandbox_match(113, HeroClass::Fire, HeroClass::Water, defs);
    // Force active player's hero class to Fire so Discover filters Fire + Neutral only.
    engine.state.player_mut(active).hero.class = HeroClass::Fire;
    engine.register_card_effect("discover_spell", CardEffect::DiscoverCard { class_filter: None });

    let idx = add_card_to_hand(&mut engine, active, "discover_spell");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    let pending = engine
        .state
        .pending_discover
        .clone()
        .expect("pending_discover must be set");
    assert_eq!(pending.player, active);
    assert_eq!(pending.options.len(), 3);
    // Must never contain Water-only class card.
    assert!(!pending.options.contains(&"water_only".to_string()));

    // Other actions are blocked until Discover is resolved.
    let err = engine.apply_action(GameAction::EndTurn { player: active });
    assert!(matches!(err, Err(EngineError::IllegalAction(_))));

    let chosen_id = pending.options[1].clone();
    engine
        .apply_action(GameAction::ChooseDiscover {
            player: active,
            choice_index: 1,
        })
        .unwrap();

    assert!(engine.state.pending_discover.is_none());
    assert!(engine
        .state
        .player(active)
        .hand
        .iter()
        .any(|c| c.card_id == chosen_id));
}

#[test]
fn overload_locks_mana_next_turn_and_unlocks_following_turn() {
    let defs = vec![make_spell(
        "lightning_bolt",
        PokemonType::Electric,
        1,
        vec![Keyword::Overload],
        2,
    )];

    let (mut engine, active, opp) =
        setup_sandbox_match(114, HeroClass::Electric, HeroClass::Water, defs);
    engine.register_card_effect(
        "lightning_bolt",
        CardEffect::DealDamage {
            amount: 3,
            freeze: false,
        },
    );
    engine.state.player_mut(active).max_mana = 4;
    engine.state.player_mut(active).mana = 4;

    let idx = add_card_to_hand(&mut engine, active, "lightning_bolt");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).next_turn_overload, 2);

    // Next turn for active: max_mana = 5, overloaded = 2 -> available mana = 3.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    assert_eq!(engine.state.player(active).max_mana, 5);
    assert_eq!(engine.state.player(active).overloaded_mana, 2);
    assert_eq!(engine.state.player(active).mana, 3);
    assert_eq!(engine.state.player(active).next_turn_overload, 0);

    // Following turn: overload cleared -> max_mana = 6, mana = 6.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    assert_eq!(engine.state.player(active).max_mana, 6);
    assert_eq!(engine.state.player(active).overloaded_mana, 0);
    assert_eq!(engine.state.player(active).mana, 6);
}

#[test]
fn combo_triggers_bonus_only_when_another_card_was_played_earlier_this_turn() {
    let defs = vec![make_spell(
        "eviscerate",
        PokemonType::Dark,
        2,
        vec![Keyword::Combo],
        0,
    )];

    let (mut engine, active, opp) =
        setup_sandbox_match(115, HeroClass::DarkPoison, HeroClass::Fire, defs);
    engine.register_card_effect(
        "eviscerate",
        CardEffect::Combo {
            base: Box::new(CardEffect::DealDamage {
                amount: 2,
                freeze: false,
            }),
            bonus: Box::new(CardEffect::DealDamage {
                amount: 2,
                freeze: false,
            }),
        },
    );

    // 1st card of the turn -> Combo NOT active -> deals only 2 damage.
    let idx1 = add_card_to_hand(&mut engine, active, "eviscerate");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx1,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 28);

    // 2nd card of the same turn -> Combo ACTIVE -> deals 2 + 2 = 4 damage.
    let idx2 = add_card_to_hand(&mut engine, active, "eviscerate");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx2,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 24);
}

#[test]
fn choose_one_executes_selected_branch_and_rejects_invalid_index() {
    let defs = vec![make_spell(
        "wrath",
        PokemonType::Grass,
        2,
        vec![Keyword::ChooseOne],
        0,
    )];

    let (mut engine, active, opp) = setup_sandbox_match(116, HeroClass::Grass, HeroClass::Fire, defs);
    engine.register_card_effect(
        "wrath",
        CardEffect::ChooseOne {
            option_a: Box::new(CardEffect::DealDamage {
                amount: 3,
                freeze: false,
            }),
            option_b: Box::new(CardEffect::GainArmor { amount: 5 }),
        },
    );

    // Invalid choose_one_index 2 rejected without mutating state.
    let bad_idx = add_card_to_hand(&mut engine, active, "wrath");
    let before = engine.state.clone();
    let err = engine.apply_action(GameAction::PlayCard {
        player: active,
        hand_index: bad_idx,
        target: Some(TargetRef::Hero(opp)),
        position: None,
        choose_one_index: Some(2),
        apply_type_effectiveness: false,
    });
    assert!(matches!(err, Err(EngineError::IllegalAction(_))));
    assert_eq!(engine.state, before);

    // Option A (0): deal 3 damage.
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: bad_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: Some(0),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 27);
    assert_eq!(engine.state.player(active).hero.armor, 0);

    // Option B (1): gain 5 armor.
    let idx_b = add_card_to_hand(&mut engine, active, "wrath");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx_b,
            target: None,
            position: None,
            choose_one_index: Some(1),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 27);
    assert_eq!(engine.state.player(active).hero.armor, 5);
}

#[test]
fn spell_damage_stacks_for_spells_only_and_not_battlecries() {
    let defs = vec![
        make_minion("sd_1", None, PokemonType::Psychic, 2, 2, 2, vec![Keyword::SpellDamage], 1, 0),
        make_minion("sd_2", None, PokemonType::Psychic, 3, 2, 3, vec![Keyword::SpellDamage], 2, 0),
        make_minion("bc_ping", None, PokemonType::Fire, 1, 1, 1, vec![Keyword::Battlecry], 0, 0),
        make_spell("spark", PokemonType::Electric, 1, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(117, HeroClass::Esper, HeroClass::Fire, defs);
    engine.register_card_effect("bc_ping", CardEffect::DealDamage { amount: 2, freeze: false });
    engine.register_card_effect("spark", CardEffect::DealDamage { amount: 2, freeze: false });

    summon_ready_minion(&mut engine, active, "sd_1");
    summon_ready_minion(&mut engine, active, "sd_2");

    // Spell gets +3 Spell Damage (2 + 3 = 5).
    let s_idx = add_card_to_hand(&mut engine, active, "spark");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: s_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 25);

    // Battlecry does NOT benefit from Spell Damage (deals exact 2).
    let bc_idx = add_card_to_hand(&mut engine, active, "bc_ping");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: bc_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 23);
}

#[test]
fn secrets_trigger_only_on_opponent_turn_explosive_trap_and_vaporize() {
    let defs = vec![
        make_secret("sec_counter", PokemonType::Psychic, 1),
        make_secret("sec_explosive", PokemonType::Fire, 1),
        make_secret("sec_vaporize", PokemonType::Fire, 1),
        make_spell("test_bolt", PokemonType::Fire, 1, vec![], 0),
        make_minion("fragile_atk", None, PokemonType::Normal, 1, 4, 2, vec![], 0, 0),
        make_minion("big_atk", None, PokemonType::Normal, 3, 6, 8, vec![], 0, 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(118, HeroClass::Fire, HeroClass::Esper, defs);
    engine.register_secret_behavior("sec_counter", SecretBehavior::Counterspell);
    engine.register_secret_behavior("sec_explosive", SecretBehavior::ExplosiveTrap { damage: 2 });
    engine.register_secret_behavior("sec_vaporize", SecretBehavior::Vaporize);
    engine.register_card_effect("test_bolt", CardEffect::DealDamage { amount: 3, freeze: false });

    // Active plays Counterspell, then casts a spell on their OWN turn -> own Counterspell MUST NOT trigger!
    let sc_idx = add_card_to_hand(&mut engine, active, "sec_counter");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: sc_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let bolt_idx = add_card_to_hand(&mut engine, active, "test_bolt");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: bolt_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 27);
    assert_eq!(engine.state.player(active).secrets.len(), 1);

    // Active also plays Explosive Trap, then ends turn.
    let exp_idx = add_card_to_hand(&mut engine, active, "sec_explosive");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: exp_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    // On opp's turn, opp's 4/2 attacks active's Hero -> Explosive Trap deals 2 to all enemies,
    // killing the 4/2 BEFORE it hits active's Hero!
    let fragile = summon_ready_minion(&mut engine, opp, "fragile_atk");
    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Minion(fragile),
            defender: TargetRef::Hero(active),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.hp, 30);
    assert_eq!(engine.state.player(opp).hero.hp, 25); // 27 - 2 from Explosive Trap
    assert!(engine.state.player(opp).board.is_empty());

    // Now test Vaporize on active's side against opp's 6/8 minion.
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    let vap_idx = add_card_to_hand(&mut engine, active, "sec_vaporize");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: vap_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    let big = summon_ready_minion(&mut engine, opp, "big_atk");
    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Minion(big),
            defender: TargetRef::Hero(active),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.hp, 30);
    assert!(engine.state.player(opp).board.is_empty());
}

// ============================================================================
// PART B: COMPLETE 2x/GAME TYPE EFFECTIVENESS INTERACTION MATRIX
// ============================================================================

#[test]
fn type_burst_allows_two_uses_and_rejects_third_without_mutating_state() {
    let defs = vec![
        make_spell("flame", PokemonType::Fire, 1, vec![], 0),
        make_minion("grass_dummy", None, PokemonType::Grass, 1, 1, 15, vec![], 0, 0),
    ];
    let (mut engine, active, opp) = setup_sandbox_match(201, HeroClass::Fire, HeroClass::Grass, defs);
    engine.register_card_effect("flame", CardEffect::DealDamage { amount: 2, freeze: false });
    let grass = summon_ready_minion(&mut engine, opp, "grass_dummy");

    assert_eq!(engine.state.player(active).hero.type_burst_charges, 2);

    // 1st activation: Fire -> Grass minion = x2 -> 4 damage (15 -> 11).
    let i1 = add_card_to_hand(&mut engine, active, "flame");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: i1,
            target: Some(TargetRef::Minion(grass)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.type_burst_charges, 1);
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == grass).unwrap().health,
        11
    );

    // 2nd activation: Fire -> Grass minion = x2 -> 4 damage (11 -> 7).
    let i2 = add_card_to_hand(&mut engine, active, "flame");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: i2,
            target: Some(TargetRef::Minion(grass)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.type_burst_charges, 0);
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == grass).unwrap().health,
        7
    );

    // 3rd activation MUST be rejected with NoTypeBurstCharges without mutating state!
    let i3 = add_card_to_hand(&mut engine, active, "flame");
    let snapshot = engine.state.clone();
    let err = engine.apply_action(GameAction::PlayCard {
        player: active,
        hand_index: i3,
        target: Some(TargetRef::Minion(grass)),
        position: None,
        choose_one_index: None,
        apply_type_effectiveness: true,
    });
    assert_eq!(err, Err(EngineError::NoTypeBurstCharges));
    assert_eq!(engine.state, snapshot);
}

#[test]
fn type_burst_adds_spell_damage_before_multiplier_x2_half_min1_and_x0() {
    let defs = vec![
        make_minion("sd_plus2", None, PokemonType::Psychic, 2, 1, 3, vec![Keyword::SpellDamage], 2, 0),
        make_minion("grass_m", None, PokemonType::Grass, 1, 1, 15, vec![], 0, 0),
        make_minion("water_m", None, PokemonType::Water, 1, 1, 15, vec![], 0, 0),
        make_minion("ground_m", None, PokemonType::Ground, 1, 1, 15, vec![], 0, 0),
        make_spell("fire_3", PokemonType::Fire, 1, vec![], 0),
        make_spell("fire_1", PokemonType::Fire, 1, vec![], 0),
        make_spell("elec_4", PokemonType::Electric, 1, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(202, HeroClass::Fire, HeroClass::Water, defs);
    engine.register_card_effect("fire_3", CardEffect::DealDamage { amount: 3, freeze: false });
    engine.register_card_effect("fire_1", CardEffect::DealDamage { amount: 1, freeze: false });
    engine.register_card_effect("elec_4", CardEffect::DealDamage { amount: 4, freeze: false });

    let grass = summon_ready_minion(&mut engine, opp, "grass_m");
    let water = summon_ready_minion(&mut engine, opp, "water_m");
    let ground = summon_ready_minion(&mut engine, opp, "ground_m");

    // First test x0.5 floor min 1 with 0 Spell Damage: base 1 Fire vs Water -> floor(1/2) min 1 = 1!
    let f1 = add_card_to_hand(&mut engine, active, "fire_1");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: f1,
            target: Some(TargetRef::Minion(water)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == water).unwrap().health,
        14
    );

    // Add Spell Damage +2 minion.
    summon_ready_minion(&mut engine, active, "sd_plus2");

    // Fire base 3 + Spell Damage 2 = 5 -> x2 vs Grass = 10 (NOT 3*2 + 2 = 8!).
    let f3 = add_card_to_hand(&mut engine, active, "fire_3");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: f3,
            target: Some(TargetRef::Minion(grass)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == grass).unwrap().health,
        5
    );

    // Refill 2 charges to test x0.5 and x0 with Spell Damage +2.
    engine.state.player_mut(active).hero.type_burst_charges = 2;

    // Fire base 3 + Spell Damage 2 = 5 -> x0.5 vs Water = floor(5/2) = 2 (14 -> 12).
    let f3_w = add_card_to_hand(&mut engine, active, "fire_3");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: f3_w,
            target: Some(TargetRef::Minion(water)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == water).unwrap().health,
        12
    );

    // Electric base 4 + Spell Damage 2 = 6 -> x0 Immune vs Ground = 0 (15 -> 15).
    let e4 = add_card_to_hand(&mut engine, active, "elec_4");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: e4,
            target: Some(TargetRef::Minion(ground)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == ground).unwrap().health,
        15
    );
}

#[test]
fn type_burst_aoe_uses_one_charge_for_all_per_target_multipliers() {
    let defs = vec![
        make_minion("sd_1", None, PokemonType::Psychic, 1, 1, 2, vec![Keyword::SpellDamage], 1, 0),
        make_minion("grass_m", None, PokemonType::Grass, 1, 1, 10, vec![], 0, 0),
        make_minion("water_m", None, PokemonType::Water, 1, 1, 10, vec![], 0, 0),
        make_minion("normal_m", None, PokemonType::Normal, 1, 1, 10, vec![], 0, 0),
        make_spell("fire_wave", PokemonType::Fire, 3, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(203, HeroClass::Fire, HeroClass::Grass, defs);
    engine.register_card_effect(
        "fire_wave",
        CardEffect::DealDamageAoe {
            amount: 3,
            include_hero: true,
            freeze: false,
        },
    );
    // Ensure opponent hero is Grass primary type.
    engine.state.player_mut(opp).hero.class = HeroClass::Grass;
    engine.state.player_mut(opp).hero.primary_type = PokemonType::Grass;

    summon_ready_minion(&mut engine, active, "sd_1");
    let grass = summon_ready_minion(&mut engine, opp, "grass_m");
    let water = summon_ready_minion(&mut engine, opp, "water_m");
    let normal = summon_ready_minion(&mut engine, opp, "normal_m");

    let wave_idx = add_card_to_hand(&mut engine, active, "fire_wave");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: wave_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();

    // Strictly ONE charge consumed for all 4 struck targets!
    assert_eq!(engine.state.player(active).hero.type_burst_charges, 1);

    // Base 3 + Spell Damage 1 = 4:
    // - Grass minion: 4 * 2 = 8 -> 2 HP
    // - Water minion: 4 / 2 = 2 -> 8 HP
    // - Normal minion: 4 * 1 = 4 -> 6 HP
    // - Grass hero (defensively typeless): 4 * 1 = 4 -> 26 HP
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == grass).unwrap().health,
        2
    );
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == water).unwrap().health,
        8
    );
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == normal).unwrap().health,
        6
    );
    assert_eq!(engine.state.player(opp).hero.hp, 26);
}

#[test]
fn type_burst_immune_x0_never_pops_divine_shield_triggers_lifesteal_or_kills_via_poisonous() {
    let defs = vec![
        make_minion(
            "elec_assassin",
            None,
            PokemonType::Electric,
            3,
            5,
            5,
            vec![
                Keyword::Lifesteal,
                Keyword::Poisonous,
                Keyword::Freeze,
                Keyword::Stealth,
            ],
            0,
            0,
        ),
        make_minion(
            "ground_ds",
            None,
            PokemonType::Ground,
            2,
            0,
            6,
            vec![Keyword::DivineShield],
            0,
            0,
        ),
        make_minion("ground_plain", None, PokemonType::Ground, 2, 0, 6, vec![], 0, 0),
        make_spell(
            "elec_toxic_drain",
            PokemonType::Electric,
            2,
            vec![Keyword::Lifesteal, Keyword::Poisonous],
            0,
        ),
    ];

    let (mut engine, active, opp) =
        setup_sandbox_match(204, HeroClass::Electric, HeroClass::SteelRock, defs);
    engine.register_card_effect(
        "elec_toxic_drain",
        CardEffect::DealDamage {
            amount: 4,
            freeze: true,
        },
    );
    engine.state.player_mut(active).hero.hp = 20;

    let assassin = summon_ready_minion(&mut engine, active, "elec_assassin");
    let ground_ds = summon_ready_minion(&mut engine, opp, "ground_ds");
    let ground_plain = summon_ready_minion(&mut engine, opp, "ground_plain");

    // 1. Electric Lifesteal+Poisonous+Freeze+Stealth minion attacks Ground Divine Shield minion with Type Burst (x0 Immune).
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(assassin),
            defender: TargetRef::Minion(ground_ds),
            apply_type_effectiveness: true,
        })
        .unwrap();

    let g_ds = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == ground_ds)
        .expect("ground_ds must survive x0 Immune");
    assert_eq!(g_ds.health, 6);
    assert!(g_ds.divine_shield, "x0 Immune MUST NOT pop Divine Shield");
    assert!(!g_ds.frozen, "x0 Immune MUST NOT Freeze target");
    assert_eq!(
        engine.state.player(active).hero.hp,
        20,
        "x0 Immune MUST NOT trigger Lifesteal"
    );
    assert!(
        engine.state.player(active).board[0].stealth,
        "x0 Immune deals 0 damage so Stealth MUST NOT break"
    );
    assert!(!engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::DivineShieldPopped { .. })));

    // 2. Electric Lifesteal+Poisonous spell hits non-Divine-Shield Ground minion with Type Burst (x0 Immune).
    let spell_idx = add_card_to_hand(&mut engine, active, "elec_toxic_drain");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: spell_idx,
            target: Some(TargetRef::Minion(ground_plain)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();

    let g_plain = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == ground_plain)
        .expect("ground_plain MUST NOT be killed by Poisonous on x0 Immune");
    assert_eq!(g_plain.health, 6);
    assert!(!g_plain.frozen);
    assert_eq!(engine.state.player(active).hero.hp, 20);
}

#[test]
fn type_burst_divine_shield_absorbs_x2_damage_cleanly() {
    let defs = vec![
        make_minion(
            "fire_striker",
            None,
            PokemonType::Fire,
            4,
            6,
            6,
            vec![Keyword::Lifesteal, Keyword::Poisonous],
            0,
            0,
        ),
        make_minion(
            "grass_shield",
            None,
            PokemonType::Grass,
            2,
            1,
            3,
            vec![Keyword::DivineShield],
            0,
            0,
        ),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(205, HeroClass::Fire, HeroClass::Grass, defs);
    engine.state.player_mut(active).hero.hp = 20;

    let striker = summon_ready_minion(&mut engine, active, "fire_striker");
    let shield = summon_ready_minion(&mut engine, opp, "grass_shield");

    // Fire (6 atk) -> Grass with x2 = 12 raw damage, absorbed cleanly by Divine Shield!
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(striker),
            defender: TargetRef::Minion(shield),
            apply_type_effectiveness: true,
        })
        .unwrap();

    let m = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == shield)
        .expect("grass_shield survives x2 hit via Divine Shield");
    assert_eq!(m.health, 3);
    assert!(!m.divine_shield);
    assert_eq!(engine.state.player(active).hero.hp, 20); // 0 actual damage -> 0 Lifesteal
    assert_eq!(engine.state.player(active).hero.type_burst_charges, 1);
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::DivineShieldPopped { entity_id } if *entity_id == shield)));
}

#[test]
fn type_burst_counterspell_still_consumes_charge_and_cancels_spell() {
    let defs = vec![
        make_secret("counterspell", PokemonType::Psychic, 1),
        make_spell("pyroblast", PokemonType::Fire, 2, vec![], 0),
    ];

    let (mut engine, active, opp) = setup_sandbox_match(206, HeroClass::Esper, HeroClass::Fire, defs);
    engine.register_secret_behavior("counterspell", SecretBehavior::Counterspell);
    engine.register_card_effect("pyroblast", CardEffect::DealDamage { amount: 6, freeze: false });

    // `active` plays Counterspell, then ends turn so `opp` casts the spell with Type Burst.
    let cs_idx = add_card_to_hand(&mut engine, active, "counterspell");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: cs_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    assert_eq!(engine.state.player(opp).hero.type_burst_charges, 2);
    let pyro_idx = add_card_to_hand(&mut engine, opp, "pyroblast");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: pyro_idx,
            target: Some(TargetRef::Hero(active)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();

    // Spell was countered (0 damage dealt to active's Hero), Counterspell consumed,
    // AND opp's Type Effectiveness charge was STILL consumed (2 -> 1)!
    assert_eq!(engine.state.player(active).hero.hp, 30);
    assert!(engine.state.player(active).secrets.is_empty());
    assert_eq!(engine.state.player(opp).hero.type_burst_charges, 1);
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::SecretTriggered { card_id, .. } if card_id == "counterspell")));
}

#[test]
fn type_burst_misdirection_recalculates_multiplier_against_redirected_target() {
    let defs = vec![
        make_secret("misdirection", PokemonType::Fire, 1),
        make_weapon("fire_sword", PokemonType::Fire, 1, 4, 2, vec![]),
        make_weapon(
            "elec_sword",
            PokemonType::Electric,
            1,
            4,
            2,
            vec![Keyword::Lifesteal],
        ),
        make_minion("water_tank", None, PokemonType::Water, 2, 1, 10, vec![], 0, 0),
        make_minion(
            "ground_ds",
            None,
            PokemonType::Ground,
            2,
            0,
            10,
            vec![Keyword::DivineShield],
            0,
            0,
        ),
    ];

    // --- Scenario 1: Fire weapon attacking Grass Hero (would be x2 = 8)
    //     Misdirected into Water minion -> recalculated as x0.5 = 2! ---
    let (mut engine, active, opp) = setup_sandbox_match(207, HeroClass::Grass, HeroClass::Fire, defs.clone());
    engine.register_secret_behavior("misdirection", SecretBehavior::Misdirection);
    engine.state.player_mut(active).hero.primary_type = PokemonType::Grass;

    // `active` (Grass hero) plays Misdirection and summons the ONLY minion on board (Water tank),
    // then passes turn to `opp`.
    let mis_idx = add_card_to_hand(&mut engine, active, "misdirection");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: mis_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let water_tank = summon_ready_minion(&mut engine, active, "water_tank");
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    // `opp` equips Fire sword (4 attack) and attacks `active` (Grass hero) with Type Burst.
    // Because attacker=Hero(opp) and original_defender=Hero(active), the ONLY other character
    // on the battlefield is `water_tank`, so Misdirection deterministically redirects to it!
    let sw_idx = add_card_to_hand(&mut engine, opp, "fire_sword");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: sw_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine.state.event_queue.clear();

    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Hero(opp),
            defender: TargetRef::Hero(active),
            apply_type_effectiveness: true,
        })
        .unwrap();

    // Active's Grass hero took 0 damage; Water tank took floor(4/2) = 2 damage (10 -> 8)!
    assert_eq!(engine.state.player(active).hero.hp, 30);
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == water_tank)
            .unwrap()
            .health,
        8
    );
    assert_eq!(engine.state.player(opp).hero.type_burst_charges, 1);
    assert!(engine.state.event_queue.iter().any(|e| matches!(
        e,
        GameEvent::TypeBurstActivated {
            attack_type: PokemonType::Fire,
            defender_type: PokemonType::Water,
            effectiveness: Effectiveness::NotVeryEffective,
            ..
        }
    )));

    // --- Scenario 2: Electric Lifesteal weapon attacking Water Hero (would be x2 = 8)
    //     Misdirected into Ground Divine Shield minion -> recalculated as x0 Immune! ---
    let (mut engine2, active2, opp2) =
        setup_sandbox_match(208, HeroClass::Water, HeroClass::Electric, defs);
    engine2.register_secret_behavior("misdirection", SecretBehavior::Misdirection);
    engine2.state.player_mut(active2).hero.primary_type = PokemonType::Water;

    let mis_idx2 = add_card_to_hand(&mut engine2, active2, "misdirection");
    engine2
        .apply_action(GameAction::PlayCard {
            player: active2,
            hand_index: mis_idx2,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let ground_ds = summon_ready_minion(&mut engine2, active2, "ground_ds");
    engine2.apply_action(GameAction::EndTurn { player: active2 }).unwrap();

    engine2.state.player_mut(opp2).hero.hp = 20;
    let esw_idx = add_card_to_hand(&mut engine2, opp2, "elec_sword");
    engine2
        .apply_action(GameAction::PlayCard {
            player: opp2,
            hand_index: esw_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine2.state.event_queue.clear();

    engine2
        .apply_action(GameAction::Attack {
            player: opp2,
            attacker: TargetRef::Hero(opp2),
            defender: TargetRef::Hero(active2),
            apply_type_effectiveness: true,
        })
        .unwrap();

    let g_ds = engine2
        .state
        .player(active2)
        .board
        .iter()
        .find(|m| m.entity_id == ground_ds)
        .unwrap();
    assert_eq!(g_ds.health, 10);
    assert!(g_ds.divine_shield, "Misdirected x0 Immune must NOT pop Divine Shield");
    assert_eq!(
        engine2.state.player(opp2).hero.hp,
        20,
        "Misdirected x0 Immune must NOT trigger Lifesteal"
    );
    assert!(engine2.state.event_queue.iter().any(|e| matches!(
        e,
        GameEvent::TypeBurstActivated {
            attack_type: PokemonType::Electric,
            defender_type: PokemonType::Ground,
            effectiveness: Effectiveness::Immune,
            ..
        }
    )));
}

// ============================================================================
// PART C: HERO TYPELESSNESS, TYPE GUARD, COUNTERPLAY CARDS & ENGINE FIXES
// ============================================================================

#[test]
fn heroes_are_defensively_typeless_even_under_type_burst() {
    let defs = vec![make_spell("flame_6", PokemonType::Fire, 3, vec![], 0)];
    let (mut engine, active, opp) = setup_sandbox_match(301, HeroClass::Fire, HeroClass::Grass, defs);
    engine.state.player_mut(opp).hero.class = HeroClass::Grass;
    engine.state.player_mut(opp).hero.primary_type = PokemonType::Grass;
    engine.register_card_effect("flame_6", CardEffect::DealDamage { amount: 6, freeze: false });

    let idx = add_card_to_hand(&mut engine, active, "flame_6");
    // Valid actions should NOT advertise Type Burst for a Hero target.
    let hero_action = engine
        .compute_valid_actions(active)
        .into_iter()
        .find(|va| {
            matches!(
                va.action,
                GameAction::PlayCard {
                    hand_index,
                    target: Some(TargetRef::Hero(h)),
                    ..
                } if hand_index == idx && h == opp
            )
        })
        .expect("spell can target enemy hero");
    assert!(!hero_action.can_apply_type_effectiveness);

    // Even if forced, Hero still takes exact neutral x1 damage (6, NOT 12).
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 24);
}

#[test]
fn type_guard_cancels_enemy_burst_activates_resist_and_immune_and_expires_next_turn() {
    let defs = vec![
        make_minion("grass_tank", None, PokemonType::Grass, 3, 2, 10, vec![], 0, 0),
        make_minion("ground_wall", None, PokemonType::Ground, 3, 2, 10, vec![], 0, 0),
        make_minion("water_wall", None, PokemonType::Water, 3, 2, 10, vec![], 0, 0),
        make_spell("fire_4", PokemonType::Fire, 1, vec![], 0),
        make_spell("elec_4", PokemonType::Electric, 1, vec![], 0),
    ];
    let (mut engine, active, opp) = setup_sandbox_match(302, HeroClass::Grass, HeroClass::Fire, defs);
    engine.register_card_effect("fire_4", CardEffect::DealDamage { amount: 4, freeze: false });
    engine.register_card_effect("elec_4", CardEffect::DealDamage { amount: 4, freeze: false });

    let grass = summon_ready_minion(&mut engine, active, "grass_tank");
    let ground = summon_ready_minion(&mut engine, active, "ground_wall");
    let water = summon_ready_minion(&mut engine, active, "water_wall");

    // Guard grass (1 charge) and ground (2nd charge), then give water Type Guard via state for resist test.
    engine
        .apply_action(GameAction::ActivateTypeGuard {
            player: active,
            target: TargetRef::Minion(grass),
        })
        .unwrap();
    engine
        .apply_action(GameAction::ActivateTypeGuard {
            player: active,
            target: TargetRef::Minion(ground),
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.type_burst_charges, 0);
    engine.state.player_mut(active).board[2].type_guard = true;

    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    // 1. Enemy Fire Burst (4 -> would be 8) into Guarded Grass -> canceled to x1 (4 damage: 10 -> 6)!
    let f1 = add_card_to_hand(&mut engine, opp, "fire_4");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: f1,
            target: Some(TargetRef::Minion(grass)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == grass).unwrap().health,
        6
    );

    // 2. Enemy Electric (4, NO burst!) into Guarded Ground -> x0 Immune (0 damage: 10 -> 10)!
    let e1 = add_card_to_hand(&mut engine, opp, "elec_4");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: e1,
            target: Some(TargetRef::Minion(ground)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == ground).unwrap().health,
        10
    );

    // 3. Enemy Fire (4, NO burst!) into Guarded Water -> x0.5 Resisted (2 damage: 10 -> 8)!
    let f2 = add_card_to_hand(&mut engine, opp, "fire_4");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: f2,
            target: Some(TargetRef::Minion(water)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == water).unwrap().health,
        8
    );

    // 4. End opponent's turn -> Type Guard expires at the start of active's next turn.
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    assert!(engine.state.player(active).board.iter().all(|m| !m.type_guard));
}

#[test]
fn inverse_room_flips_matchups_including_immune_to_super_effective() {
    let mut defs: Vec<_> = pokestone_core::CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|c| c.def.clone())
        .collect();
    defs.push(make_minion("dark_target", None, PokemonType::Dark, 2, 1, 10, vec![], 0, 0));
    defs.push(make_spell("psy_3", PokemonType::Psychic, 1, vec![], 0));

    let (mut engine, active, opp) = setup_sandbox_match(303, HeroClass::Esper, HeroClass::DarkPoison, defs);
    engine.register_card_effect("psy_3", CardEffect::DealDamage { amount: 3, freeze: false });
    let dark = summon_ready_minion(&mut engine, opp, "dark_target");

    // Cast neutral_81 (Inverse Room): Psychic -> Dark (normally x0 Immune) becomes x2 Super Effective!
    let inv_idx = add_card_to_hand(&mut engine, active, "neutral_81");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: inv_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.inverse_type_turns, 1);

    let psy_idx = add_card_to_hand(&mut engine, active, "psy_3");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: psy_idx,
            target: Some(TargetRef::Minion(dark)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).board.iter().find(|m| m.entity_id == dark).unwrap().health,
        4
    );

    // Ends cleanly when turn ends.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    assert_eq!(engine.state.inverse_type_turns, 0);
}

#[test]
fn resist_berry_weakness_policy_soak_conversion_rhyperior_and_spiritomb_work() {
    let defs: Vec<_> = pokestone_core::CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|c| c.def.clone())
        .collect();
    let (mut engine, active, opp) = setup_sandbox_match(304, HeroClass::Grass, HeroClass::Fire, defs);

    // 1. Spiritomb (neutral_83) removes 1 Type Energy from opponent.
    assert_eq!(engine.state.player(opp).hero.type_burst_charges, 2);
    let sp_idx = add_card_to_hand(&mut engine, active, "neutral_83");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: sp_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.type_burst_charges, 1);

    // 2. Soak (neutral_78) changes a minion's type to Water; Conversion (neutral_79) changes friendly to Normal +2/+2.
    let ally = summon_ready_minion(&mut engine, active, "grass_06"); // Chikorita 3/5 Grass
    let soak_idx = add_card_to_hand(&mut engine, active, "neutral_78");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: soak_idx,
            target: Some(TargetRef::Minion(ally)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == ally).unwrap().pokemon_type,
        PokemonType::Water
    );

    let conv_idx = add_card_to_hand(&mut engine, active, "neutral_79");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: conv_idx,
            target: Some(TargetRef::Minion(ally)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let ally_after = engine.state.player(active).board.iter().find(|m| m.entity_id == ally).unwrap();
    assert_eq!(ally_after.pokemon_type, PokemonType::Normal);
    assert_eq!((ally_after.attack, ally_after.health), (5, 7));

    // 3. Resist Berry (neutral_76) cancels incoming Super Effective burst and draws a card.
    let grass_m = summon_ready_minion(&mut engine, active, "grass_09"); // Exeggutor 5/6 Grass
    let berry_idx = add_card_to_hand(&mut engine, active, "neutral_76");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: berry_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let hand_before = engine.state.player(active).hand.len();
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();

    // Opp casts Ember (fire_03: 3 dmg) with Type Burst on Exeggutor (6 HP) -> Resist Berry cancels x2 to 3 dmg!
    let ember_idx = add_card_to_hand(&mut engine, opp, "fire_03");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: ember_idx,
            target: Some(TargetRef::Minion(grass_m)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == grass_m).unwrap().health,
        3
    );
    assert_eq!(engine.state.player(active).hand.len(), hand_before + 1);

    // 4. Rhyperior (neutral_82) Solid Rock aura prevents Super Effective bonus on friendly minions.
    engine.state.player_mut(opp).hero.type_burst_charges = 2;
    summon_ready_minion(&mut engine, active, "neutral_82");
    let ember_idx2 = add_card_to_hand(&mut engine, opp, "fire_03");
    let grass_m2 = summon_ready_minion(&mut engine, active, "grass_09");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: ember_idx2,
            target: Some(TargetRef::Minion(grass_m2)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(active).board.iter().find(|m| m.entity_id == grass_m2).unwrap().health,
        3,
        "Rhyperior Solid Rock aura must cap Fire->Grass burst at x1 (3 dmg)"
    );
}

#[test]
fn shipped_deathrattles_water_totems_and_grass_hero_power_work_in_engine() {
    let defs: Vec<_> = pokestone_core::CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|c| c.def.clone())
        .collect();
    let (mut engine, active, opp) = setup_sandbox_match(305, HeroClass::Grass, HeroClass::Water, defs);
    engine.state.player_mut(active).hero.class = HeroClass::Grass;
    engine.state.player_mut(active).hero.primary_type = PokemonType::Grass;

    // 1. Grass Hero Power grants +1 Armor AND +1 temp_attack allowing immediate hero attack without weapon.
    engine
        .apply_action(GameAction::UseHeroPower {
            player: active,
            target: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hero.armor, 1);
    assert_eq!(engine.state.player(active).hero.temp_attack, 1);
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Hero(active),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, 29);

    // 2. Shipped Deathrattle (water_05 Magikarp: Deathrattle draw a card) triggers without manual registration.
    let karp = summon_ready_minion(&mut engine, active, "water_05");
    let hand_before = engine.state.player(active).hand.len();
    engine.state.player_mut(active).board.iter_mut().find(|m| m.entity_id == karp).unwrap().health = 0;
    engine.resolve_deaths();
    assert_eq!(engine.state.player(active).hand.len(), hand_before + 1);

    // 3. Water Hero Power summons one of the 4 canonical WATER_TOTEM_IDS (not generic 1/1).
    engine.state.player_mut(opp).hero.class = HeroClass::Water;
    engine.state.player_mut(opp).hero.primary_type = PokemonType::Water;
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine
        .apply_action(GameAction::UseHeroPower {
            player: opp,
            target: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let totem = engine.state.player(opp).board.last().expect("water totem summoned");
    assert!(
        pokestone_core::cards::WATER_TOTEM_IDS.contains(&totem.card_id.as_str()),
        "Water Hero Power must summon one of the 4 canonical Water Totems, got {}",
        totem.card_id
    );
}

#[test]
fn spell_damage_applies_to_damaging_secrets_and_stacks_with_passives() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) = setup_sandbox_match(301, HeroClass::Fire, HeroClass::Electric, defs);

    // Give active Spell Damage +1 from Kadabra (board) and +1 from PassiveSpellDamage = +2 total.
    summon_ready_minion(&mut engine, active, "esper_02");
    engine
        .state
        .player_mut(active)
        .active_passives
        .push(pokestone_core::PassiveEffect::PassiveSpellDamage { amount: 1 });

    // Play Fire Spin (base 2 AoE) and Thunder Wave (base 1 + Freeze on enemy play minion).
    let fs_idx = add_card_to_hand(&mut engine, active, "fire_07");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: fs_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let tw_idx = add_card_to_hand(&mut engine, active, "electric_17");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: tw_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.state.player_mut(opp).mana = 10;

    // Opponent plays a 5/6 minion (neutral_18 Machoke) -> Thunder Wave deals 1 + 2 = 3 damage (6 -> 3) and Paralyzes it.
    let m_idx = add_card_to_hand(&mut engine, opp, "neutral_18");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: m_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let played = engine.state.player(opp).board.last().expect("minion alive");
    assert_eq!(played.health, 3, "Thunder Wave must deal 1 + 2 Spell Damage = 3");
    assert!(played.is_paralyzed());

    // Opponent summons a 4-HP Charge minion (fire_05 Ponyta has 2 HP, fire_08 Rapidash has 5 HP) and attacks active's hero.
    // Fire Spin deals 2 + 2 = 4 damage to all enemies: kills 3-HP Machoke, drops 5-HP Rapidash to 1, and deals 4 to opp hero (30 -> 26).
    let rapidash = summon_ready_minion(&mut engine, opp, "fire_08");
    let opp_hp_before = engine.state.player(opp).hero.hp;
    engine
        .apply_action(GameAction::Attack {
            player: opp,
            attacker: TargetRef::Minion(rapidash),
            defender: TargetRef::Hero(active),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).hero.hp,
        opp_hp_before - 4,
        "Fire Spin must deal 2 + 2 Spell Damage = 4 to enemy hero"
    );
    assert_eq!(
        engine.state.player(opp).board.len(),
        1,
        "3-HP Machoke must die to 4-damage Fire Spin, leaving only Rapidash"
    );
    assert_eq!(engine.state.player(opp).board[0].health, 1);
}

#[test]
fn poison_sting_combo_applies_spell_damage_once_as_single_hit() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(302, HeroClass::DarkPoison, HeroClass::Fire, defs);

    // Give Spell Damage +2 (Kadabra +1 board + PassiveSpellDamage +1).
    summon_ready_minion(&mut engine, active, "esper_02");
    engine
        .state
        .player_mut(active)
        .active_passives
        .push(pokestone_core::PassiveEffect::PassiveSpellDamage { amount: 1 });
    let opp_hp_before = engine.state.player(opp).hero.hp;

    // Activate Combo by playing a 0-mana Growth spell first.
    let g_idx = add_card_to_hand(&mut engine, active, "grass_01");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: g_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();

    // Play Poison Sting (base 2, Combo +1 = 3) + Spell Damage +2 => EXACTLY 5 (NOT 7!).
    let ps_idx = add_card_to_hand(&mut engine, active, "dark_poison_01");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ps_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).hero.hp,
        opp_hp_before - 5,
        "Poison Sting Combo + Spell Damage +2 must deal 3 + 2 = 5 (single hit, not 7)"
    );

    // Against a Divine Shield minion, Poison Sting Combo must be absorbed as ONE hit (not pop + kill).
    let shielded = summon_ready_minion(&mut engine, opp, "electric_01"); // 1/1 Divine Shield Taunt
    let ps_idx2 = add_card_to_hand(&mut engine, active, "dark_poison_01");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ps_idx2,
            target: Some(TargetRef::Minion(shielded)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let survivor = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == shielded)
        .expect("Divine Shield must absorb the entire single combined Combo hit");
    assert!(!survivor.divine_shield);
    assert_eq!(survivor.health, 1);
}

#[test]
fn pokemon_burn_reduces_attack_ticks_at_turn_end_respects_fire_immunity_and_cures_on_evolve() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(401, HeroClass::Water, HeroClass::SteelRock, defs);

    // Enemy Graveler (steel_rock_02: 3/6 Rock) and Fire Charmeleon (fire_02: 4/4 Fire).
    let graveler = summon_ready_minion(&mut engine, opp, "steel_rock_02");
    let charmeleon = summon_ready_minion(&mut engine, opp, "fire_02");

    // Scald (water_17) deals 4 damage + Burn to Graveler (6 -> 2 HP, Attack 3 -> 1).
    let scald_idx = add_card_to_hand(&mut engine, active, "water_17");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: scald_idx,
            target: Some(TargetRef::Minion(graveler)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let g = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == graveler)
        .unwrap();
    assert_eq!(g.health, 2);
    assert_eq!(g.attack, 1, "Burn must reduce 3 Attack by 2 down to 1");
    assert_eq!(
        g.status,
        Some(pokestone_core::PrimaryStatus::Burn { attack_penalty: 2 })
    );

    // Will-O-Wisp (ghost_06) hits Fire Charmeleon: Fire is immune to Burn!
    let wow_idx = add_card_to_hand(&mut engine, active, "ghost_06");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: wow_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    // Graveler (2 HP) died to 2 AoE damage; Charmeleon (4 HP -> 2 HP) survived and is immune to Burn.
    let c = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == charmeleon)
        .expect("Charmeleon survives 2 damage");
    assert_eq!(c.health, 2);
    assert_eq!(c.attack, 4);
    assert!(c.status.is_none(), "Fire Pokemon must be immune to Burn");
    assert!(engine.state.event_queue.iter().any(|e| matches!(
        e,
        GameEvent::StatusImmune {
            target,
            status: pokestone_core::StatusKind::Burn,
            pokemon_type: PokemonType::Fire,
        } if *target == TargetRef::Minion(charmeleon)
    )));

    // Now Burn a friendly Graveler (3/6 -> 1/6), end turn -> takes 1 Burn damage (6 -> 5), then Evolve into Golem (5/7) -> restores full Attack (5 + 1 = 6) and clears Burn!
    let my_graveler = summon_ready_minion(&mut engine, active, "steel_rock_02");
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        my_graveler,
        pokestone_core::StatusKind::Burn
    ));
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == my_graveler)
            .unwrap()
            .attack,
        1
    );

    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    let after_tick = engine
        .state
        .player(active)
        .board
        .iter()
        .find(|m| m.entity_id == my_graveler)
        .unwrap();
    assert_eq!(after_tick.health, 5, "Burn deals 1 damage at controller's turn end");

    // Back to active's turn -> Evolve Graveler into Golem (steel_rock_07: 5/7) -> Attack restores Burn penalty!
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    engine.state.player_mut(active).mana = 10;
    let golem_idx = add_card_to_hand(&mut engine, active, "steel_rock_07");
    engine
        .apply_action(GameAction::Evolve {
            player: active,
            hand_index: golem_idx,
            onto: my_graveler,
            target: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let evolved = engine
        .state
        .player(active)
        .board
        .iter()
        .find(|m| m.entity_id == my_graveler)
        .unwrap();
    assert!(evolved.status.is_none(), "Evolve must cure Burn");
    assert_eq!(
        evolved.attack, 6,
        "Evolve must restore Burn attack penalty before adding +1 evolve bonus (5 + 1 = 6)"
    );
    assert_eq!(evolved.health, 8);
}

#[test]
fn pokemon_toxic_escalates_each_turn_and_respects_poison_and_steel_immunity() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(402, HeroClass::DarkPoison, HeroClass::SteelRock, defs);

    let snorlax = summon_ready_minion(&mut engine, opp, "neutral_59"); // 5/8 Normal
    let muk = summon_ready_minion(&mut engine, opp, "dark_poison_08"); // 5/6 Poison
    let steelix = summon_ready_minion(&mut engine, opp, "steel_rock_11"); // 5/8 Steel

    // Poison and Steel are immune to Toxic.
    assert!(!pokestone_core::apply_status_to_minion(
        &mut engine.state,
        muk,
        pokestone_core::StatusKind::Toxic
    ));
    assert!(!pokestone_core::apply_status_to_minion(
        &mut engine.state,
        steelix,
        pokestone_core::StatusKind::Toxic
    ));

    // Poison Sting on Snorlax (8 -> 6 HP + Toxic).
    let ps_idx = add_card_to_hand(&mut engine, active, "dark_poison_01");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ps_idx,
            target: Some(TargetRef::Minion(snorlax)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine
            .state
            .player(opp)
            .board
            .iter()
            .find(|m| m.entity_id == snorlax)
            .unwrap()
            .status,
        Some(pokestone_core::PrimaryStatus::Toxic { next_damage: 1 })
    );

    // Active ends turn -> opp's turn -> opp ends turn -> Toxic ticks for 1 (6 -> 5, next = 2).
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    let s1 = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == snorlax)
        .unwrap();
    assert_eq!(s1.health, 5);
    assert_eq!(
        s1.status,
        Some(pokestone_core::PrimaryStatus::Toxic { next_damage: 2 })
    );

    // Next opp turn end -> Toxic ticks for 2 (5 -> 3, next = 3).
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    let s2 = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == snorlax)
        .unwrap();
    assert_eq!(s2.health, 3);
    assert_eq!(
        s2.status,
        Some(pokestone_core::PrimaryStatus::Toxic { next_damage: 3 })
    );

    // Third opp turn end -> Toxic ticks for 3 (3 -> 0, dies!).
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    assert!(
        !engine
            .state
            .player(opp)
            .board
            .iter()
            .any(|m| m.entity_id == snorlax),
        "Escalating 1->2->3 Toxic damage must kill 6-HP Snorlax on turn 3"
    );
}

#[test]
fn pokemon_sleep_disables_taunt_attack_and_ongoing_wakes_on_damage_or_two_turns() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(403, HeroClass::Esper, HeroClass::Esper, defs);

    let attacker = summon_ready_minion(&mut engine, active, "neutral_18"); // 5/6
    let taunt_tank = summon_ready_minion(&mut engine, opp, "grass_10"); // Tangela 3/5 Taunt + EndOfYourTurn +1/+1
    assert!(pokestone_core::board_has_active_taunt(&engine.state.player(opp).board));

    // Cast Hypnosis (esper_10) on Tangela -> puts it to Sleep and draws a card.
    let hand_before = engine.state.player(active).hand.len();
    let hyp_idx = add_card_to_hand(&mut engine, active, "esper_10");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: hyp_idx,
            target: Some(TargetRef::Minion(taunt_tank)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hand.len(), hand_before + 1);
    assert!(
        !pokestone_core::board_has_active_taunt(&engine.state.player(opp).board),
        "Sleeping Taunt minion must NOT block attacks"
    );

    // Attacker can now bypass sleeping Taunt and hit enemy hero directly!
    let opp_hp_before = engine.state.player(opp).hero.hp;
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Minion(attacker),
            defender: TargetRef::Hero(opp),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(opp).hero.hp, opp_hp_before - 5);

    // Opp's turn: sleeping Tangela cannot attack AND its EndOfYourTurn +1/+1 trigger is paused.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    let attack_err = engine.apply_action(GameAction::Attack {
        player: opp,
        attacker: TargetRef::Minion(taunt_tank),
        defender: TargetRef::Hero(active),
        apply_type_effectiveness: false,
    });
    assert!(matches!(attack_err, Err(EngineError::IllegalAction(_))));
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    let tangela_after_t1 = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == taunt_tank)
        .unwrap();
    assert_eq!(tangela_after_t1.attack, 3, "Ongoing EndOfYourTurn buff must pause while asleep");
    assert_eq!(
        tangela_after_t1.status,
        Some(pokestone_core::PrimaryStatus::Sleep { turns_left: 1 })
    );

    // Active pings sleeping Tangela with Esper Hero Power (1 dmg) -> wakes up immediately!
    engine.state.player_mut(active).mana = 10;
    engine
        .apply_action(GameAction::UseHeroPower {
            player: active,
            target: Some(TargetRef::Minion(taunt_tank)),
            apply_type_effectiveness: false,
        })
        .unwrap();
    let awake_tangela = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == taunt_tank)
        .unwrap();
    assert!(!awake_tangela.is_asleep(), "Taking damage must wake a sleeping minion immediately");
    assert!(pokestone_core::has_active_taunt(awake_tangela));

    // Also test natural 2-turn wake-up without taking damage.
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        taunt_tank,
        pokestone_core::StatusKind::Sleep
    ));
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap(); // turns_left: 2 -> 1
    assert!(engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == taunt_tank)
        .unwrap()
        .is_asleep());
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap(); // turns_left: 1 -> 0 -> wakes
    assert!(!engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == taunt_tank)
        .unwrap()
        .is_asleep());
}

#[test]
fn pokemon_paralyze_disables_windfury_respects_electric_immunity_and_stalls_deterministically() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();

    // 1. Electric immunity + Windfury disabling.
    let (mut engine, active, opp) =
        setup_sandbox_match(404, HeroClass::Electric, HeroClass::Water, defs.clone());
    let jolteon = summon_ready_minion(&mut engine, opp, "electric_11"); // Electric
    let doduo = summon_ready_minion(&mut engine, active, "neutral_20"); // 2/3 Normal Windfury
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == doduo)
            .unwrap()
            .max_attacks_per_turn(),
        2
    );
    assert!(
        !pokestone_core::apply_status_to_minion(
            &mut engine.state,
            jolteon,
            pokestone_core::StatusKind::Paralyze
        ),
        "Electric Pokemon must be immune to Paralyze"
    );
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        doduo,
        pokestone_core::StatusKind::Paralyze
    ));
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == doduo)
            .unwrap()
            .max_attacks_per_turn(),
        1,
        "Paralyze must disable Windfury extra attack"
    );

    // 2. Across 40 deterministic seeds, Paralyze both stalls (~25%) and succeeds (~75%),
    //    preserving Type Burst and enemy HP when stalled.
    let mut stalled = 0usize;
    let mut connected = 0usize;
    for seed in 1_000..1_040 {
        let (mut eng, act, op) =
            setup_sandbox_match(seed, HeroClass::Fire, HeroClass::Water, defs.clone());
        let attacker = summon_ready_minion(&mut eng, act, "neutral_18"); // 5/6
        let defender = summon_ready_minion(&mut eng, op, "neutral_59"); // 5/8
        assert!(pokestone_core::apply_status_to_minion(
            &mut eng.state,
            attacker,
            pokestone_core::StatusKind::Paralyze
        ));
        let charges_before = eng.state.player(act).hero.type_burst_charges;
        let def_hp_before = eng.state.player(op).board[0].health;
        eng.apply_action(GameAction::Attack {
            player: act,
            attacker: TargetRef::Minion(attacker),
            defender: TargetRef::Minion(defender),
            apply_type_effectiveness: true,
        })
        .unwrap();
        let did_stall = eng.state.event_queue.iter().any(|e| {
            matches!(
                e,
                GameEvent::StatusTriggered {
                    status: pokestone_core::StatusKind::Paralyze,
                    attack_prevented: true,
                    ..
                }
            )
        });
        if did_stall {
            stalled += 1;
            assert_eq!(
                eng.state.player(act).hero.type_burst_charges, charges_before,
                "Paralyzed stall must preserve Type Burst charge"
            );
            assert_eq!(eng.state.player(op).board[0].health, def_hp_before);
            assert_eq!(eng.state.player(act).board[0].attacks_this_turn, 1);
        } else {
            connected += 1;
            assert_eq!(eng.state.player(act).hero.type_burst_charges, charges_before - 1);
            assert!(
                eng.state
                    .player(op)
                    .board
                    .first()
                    .is_none_or(|m| m.health < def_hp_before),
                "Connected attack must damage or defeat the defending minion"
            );
        }
    }
    assert!(stalled > 0 && connected > 0, "expected both stalls ({stalled}) and hits ({connected})");
}

#[test]
fn pokemon_confuse_stacks_with_primary_status_hits_self_and_expires_after_two_turns() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();

    // 1. Confusion stacks alongside Burn, expires after 2 controller turns, and Sweet Kiss inflicts it + draws 1.
    let (mut engine, active, opp) =
        setup_sandbox_match(405, HeroClass::Fairy, HeroClass::Grass, defs.clone());
    let target = summon_ready_minion(&mut engine, opp, "neutral_59"); // 5/8 Normal
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        target,
        pokestone_core::StatusKind::Burn
    ));
    // Primary status limit: cannot overwrite Burn with Paralyze or Freeze.
    assert!(!pokestone_core::apply_status_to_minion(
        &mut engine.state,
        target,
        pokestone_core::StatusKind::Paralyze
    ));
    assert!(!pokestone_core::freeze_target(
        &mut engine.state,
        TargetRef::Minion(target)
    ));
    // Volatile Confuse CAN stack alongside Burn!
    let hand_before = engine.state.player(active).hand.len();
    let sk_idx = add_card_to_hand(&mut engine, active, "fairy_04"); // Sweet Kiss
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: sk_idx,
            target: Some(TargetRef::Minion(target)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(active).hand.len(), hand_before + 1);
    let m = engine.state.player(opp).board.iter().find(|m| m.entity_id == target).unwrap();
    assert!(m.is_burned());
    assert_eq!(m.confused_turns, 2);

    // 2 controller turn ends expire Confusion.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap(); // 2 -> 1
    assert_eq!(engine.state.player(opp).board[0].confused_turns, 1);
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap(); // 1 -> 0
    assert_eq!(engine.state.player(opp).board[0].confused_turns, 0);

    // 2. Across 40 deterministic seeds, Confused attacker hits itself for 2 (~33%) or attacks normally (~67%).
    let mut self_hits = 0usize;
    let mut normal_hits = 0usize;
    for seed in 2_000..2_040 {
        let (mut eng, act, op) =
            setup_sandbox_match(seed, HeroClass::Fairy, HeroClass::Water, defs.clone());
        let attacker = summon_ready_minion(&mut eng, act, "neutral_18"); // 5/6
        assert!(pokestone_core::apply_status_to_minion(
            &mut eng.state,
            attacker,
            pokestone_core::StatusKind::Confuse
        ));
        let opp_hp_before = eng.state.player(op).hero.hp;
        eng.apply_action(GameAction::Attack {
            player: act,
            attacker: TargetRef::Minion(attacker),
            defender: TargetRef::Hero(op),
            apply_type_effectiveness: false,
        })
        .unwrap();
        let hurt_self = eng.state.event_queue.iter().any(|e| {
            matches!(
                e,
                GameEvent::StatusTriggered {
                    status: pokestone_core::StatusKind::Confuse,
                    damage: 2,
                    attack_prevented: true,
                    ..
                }
            )
        });
        if hurt_self {
            self_hits += 1;
            assert_eq!(eng.state.player(act).board[0].health, 4, "Confuse self-hit deals 2 damage");
            assert_eq!(eng.state.player(op).hero.hp, opp_hp_before);
        } else {
            normal_hits += 1;
            assert_eq!(eng.state.player(op).hero.hp, opp_hp_before - 5);
        }
    }
    assert!(self_hits > 0 && normal_hits > 0);
}

#[test]
fn ice_freeze_immunity_flame_fang_weapon_burn_and_darkrai_sleep_order() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(406, HeroClass::Fire, HeroClass::Water, defs);

    // 1. Ice-type minion (Lapras: water_09) is immune to Freeze!
    let lapras = summon_ready_minion(&mut engine, opp, "water_09"); // 5/6 Ice
    let ib_idx = add_card_to_hand(&mut engine, active, "esper_03"); // Ice Beam: 3 dmg + Freeze
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ib_idx,
            target: Some(TargetRef::Minion(lapras)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let l = engine.state.player(opp).board.iter().find(|m| m.entity_id == lapras).unwrap();
    assert_eq!(l.health, 3, "Ice Beam still deals its 3 damage");
    assert!(!l.frozen, "Ice Pokemon must be immune to Freeze");

    // 2. Flame Fang (fire_10: 3/3 Weapon with Burn) burns enemy minion on hit!
    let snorlax = summon_ready_minion(&mut engine, opp, "neutral_59"); // 5/8 Normal
    let ff_idx = add_card_to_hand(&mut engine, active, "fire_10");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ff_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    engine
        .apply_action(GameAction::Attack {
            player: active,
            attacker: TargetRef::Hero(active),
            defender: TargetRef::Minion(snorlax),
            apply_type_effectiveness: false,
        })
        .unwrap();
    let burned_snorlax = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == snorlax)
        .unwrap();
    assert_eq!(burned_snorlax.health, 5);
    assert!(burned_snorlax.is_burned(), "Flame Fang weapon attack must inflict Burn");
    assert_eq!(burned_snorlax.attack, 3);

    // 3. Darkrai (dark_poison_14) deals 2 AoE damage FIRST, then puts surviving enemies to Sleep (without waking them!).
    engine.state.player_mut(active).mana = 10;
    let darkrai_idx = add_card_to_hand(&mut engine, active, "dark_poison_14");
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: darkrai_idx,
            target: None,
            position: Some(0),
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    // Lapras (3 HP -> 1 HP) was unstatused so Darkrai puts it to Sleep; Snorlax (5 -> 3 HP) already had Burn so Burn stays!
    let lapras_after = engine.state.player(opp).board.iter().find(|m| m.entity_id == lapras).unwrap();
    assert_eq!(lapras_after.health, 1);
    assert!(lapras_after.is_asleep(), "Darkrai Battlecry must deal 2 damage THEN put survivors to Sleep");
    let snorlax_after = engine.state.player(opp).board.iter().find(|m| m.entity_id == snorlax).unwrap();
    assert_eq!(snorlax_after.health, 3);
    assert!(snorlax_after.is_burned(), "Existing Burn must not be overwritten by Sleep");
}

#[test]
fn review_regressions_stealth_sleep_divine_shield_burn_and_coin_echo() {
    let db = pokestone_core::CardDatabase::standard_core();
    let defs: Vec<CardDef> = db.all_cards().iter().map(|c| c.def.clone()).collect();
    let (mut engine, active, opp) =
        setup_sandbox_match(515, HeroClass::Water, HeroClass::SteelRock, defs);

    // 1. Targeted spell with target: None must be rejected (cannot bypass Stealth fallback).
    let diglett = summon_ready_minion(&mut engine, opp, "neutral_14"); // 2/1 Stealth
    assert!(engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == diglett)
        .unwrap()
        .stealth);
    engine.state.player_mut(active).mana = 10;
    let scald_idx = add_card_to_hand(&mut engine, active, "water_17"); // Scald: Deal 4 to enemy minion + Burn
    let err = engine.apply_action(GameAction::PlayCard {
        player: active,
        hand_index: scald_idx,
        target: None,
        position: None,
        choose_one_index: None,
        apply_type_effectiveness: false,
    });
    assert!(
        err.is_err(),
        "targeted spell with target: None must fail instead of hitting Stealthed minion"
    );

    // 2. Divine Shield blocks on-hit Burn from compound damage+status spell (Scald).
    let shielded = summon_ready_minion(&mut engine, opp, "neutral_59"); // 5/8 Normal
    engine
        .state
        .player_mut(opp)
        .board
        .iter_mut()
        .find(|m| m.entity_id == shielded)
        .unwrap()
        .divine_shield = true;
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: scald_idx,
            target: Some(TargetRef::Minion(shielded)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let shielded_after = engine
        .state
        .player(opp)
        .board
        .iter()
        .find(|m| m.entity_id == shielded)
        .unwrap();
    assert!(!shielded_after.divine_shield, "Divine Shield should pop");
    assert_eq!(shielded_after.health, 8, "Divine Shield absorbs the 4 damage");
    assert!(
        !shielded_after.is_burned(),
        "Divine Shield absorbing Scald damage must also prevent Burn on-hit status"
    );

    // 3. Sleeping minion's Spell Damage aura is paused while asleep.
    let kadabra = summon_ready_minion(&mut engine, active, "esper_02"); // Spell Damage +1
    assert_eq!(pokestone_core::total_spell_damage(&engine.state, active), 1);
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        kadabra,
        pokestone_core::StatusKind::Sleep
    ));
    assert_eq!(
        pokestone_core::total_spell_damage(&engine.state, active),
        0,
        "Asleep minion must not grant Spell Damage"
    );

    // 4. Burn + Charm attack reduction + Evolve must not grant phantom Attack above applied Burn penalty.
    let graveler = summon_ready_minion(&mut engine, active, "steel_rock_02"); // 3/6 Rock
    assert!(pokestone_core::apply_status_to_minion(
        &mut engine.state,
        graveler,
        pokestone_core::StatusKind::Burn
    ));
    // 3 -> 1 (applied penalty = 2)
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == graveler)
            .unwrap()
            .attack,
        1
    );
    // Opponent plays Charm (-3 Attack) on Burned Graveler (1 -> 0); net attack reduction must persist after Evolve cures Burn.
    engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    engine.state.player_mut(opp).mana = 10;
    let charm_idx = add_card_to_hand(&mut engine, opp, "fairy_16");
    engine
        .apply_action(GameAction::PlayCard {
            player: opp,
            hand_index: charm_idx,
            target: Some(TargetRef::Minion(graveler)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine
            .state
            .player(active)
            .board
            .iter()
            .find(|m| m.entity_id == graveler)
            .unwrap()
            .attack,
        0
    );
    // Back to active's turn: cure Burn -> Attack remains 0 (does not restore unapplied Burn penalty).
    engine.apply_action(GameAction::EndTurn { player: opp }).unwrap();
    {
        let m = engine
            .state
            .player_mut(active)
            .board
            .iter_mut()
            .find(|m| m.entity_id == graveler)
            .unwrap();
        pokestone_core::clear_all_statuses_on_minion(m);
    }
    let after_cure = engine
        .state
        .player(active)
        .board
        .iter()
        .find(|m| m.entity_id == graveler)
        .unwrap()
        .attack;
    assert_eq!(
        after_cure, 0,
        "Burn cure after -3 Charm on 3-ATK minion must stay at 0 (not grant phantom +2 Attack)"
    );

    // 5. EchoFirstSpell passive ignores The Coin so the first real spell still echoes.
    engine
        .state
        .player_mut(active)
        .active_passives
        .push(pokestone_core::PassiveEffect::EchoFirstSpell);
    engine.state.player_mut(active).spells_cast_this_turn = 0;
    engine.state.player_mut(active).mana = 5;
    let opp_hp_before = engine.state.player(opp).hero.hp;
    let coin_idx = add_card_to_hand(&mut engine, active, pokestone_core::THE_COIN_CARD_ID);
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: coin_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let ember_idx = add_card_to_hand(&mut engine, active, "fire_03"); // Deal 3 damage
    engine
        .apply_action(GameAction::PlayCard {
            player: active,
            hand_index: ember_idx,
            target: Some(TargetRef::Hero(opp)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(opp).hero.hp,
        opp_hp_before - 6,
        "The Coin must not consume EchoFirstSpell; Ember should echo for 6 total damage"
    );
}
