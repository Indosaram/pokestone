use pokestone_core::{
    total_spell_damage, CardDatabase, CardDef, CardFinish, CardInstance, DeathrattleEffect,
    GameAction, GameEngine, GameEvent, GamePhase, HeroClass, Keyword, MatchModifiers,
    PassiveEffect, PlayerId, Rarity, TargetRef, TOKEN_POISON_DAGGER_ID, TOKEN_WATER_TOTEM_ID,
    TOWER_ULTRA_BALL_ID,
};

fn simple_deck(card_id: &str) -> Vec<(String, CardFinish)> {
    (0..30)
        .map(|_| (card_id.to_string(), CardFinish::Normal))
        .collect()
}

fn all_core_defs() -> Vec<CardDef> {
    CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|e| e.def.clone())
        .collect()
}

#[test]
fn starting_passives_apply_armor_hp_burst_mana_weapon_token_and_bonus_legendary() {
    let modifiers = MatchModifiers {
        p1: vec![
            PassiveEffect::StartingArmor { amount: 5 },
            PassiveEffect::StartingMaxHp { amount: 10 },
            PassiveEffect::StartingTypeBurstCharges { extra: 2 },
            PassiveEffect::StartingExtraMana { extra: 1 },
            PassiveEffect::StartingWeapon {
                card_id: TOKEN_POISON_DAGGER_ID.to_string(),
                attack: 1,
                durability: 2,
            },
            PassiveEffect::StartingTokenMinion {
                card_id: TOKEN_WATER_TOTEM_ID.to_string(),
            },
            PassiveEffect::StartingBonusLegendary { cost_reduction: 2 },
        ],
        p2: vec![PassiveEffect::PassiveSpellDamage { amount: 2 }],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        42,
        HeroClass::Fire,
        HeroClass::Esper,
        simple_deck("neutral_25"),
        simple_deck("neutral_25"),
        all_core_defs(),
        modifiers,
    )
    .expect("create modified match");

    let p1 = engine.state.player(PlayerId::P1);
    assert_eq!(p1.hero.armor, 5);
    assert_eq!(p1.hero.hp, 40);
    assert_eq!(p1.hero.max_hp, 40);
    assert_eq!(p1.hero.type_burst_charges, 4);
    assert_eq!(p1.max_mana, 1);
    assert!(p1.hero.weapon.is_some());
    assert_eq!(p1.board.len(), 1);
    assert_eq!(total_spell_damage(&engine.state, PlayerId::P2), 2);

    // Finish mulligan -> Master Ball grants a Golden Legendary with reduced cost.
    let hand_before = engine.state.player(PlayerId::P1).hand.len();
    engine.submit_mulligan(PlayerId::P1, vec![]).expect("p1 mulligan");
    engine.submit_mulligan(PlayerId::P2, vec![]).expect("p2 mulligan");
    assert_eq!(engine.state.phase, GamePhase::Main);

    let p1_after = engine.state.player(PlayerId::P1);
    assert!(p1_after.hand.len() > hand_before);
    let granted_leg = p1_after
        .hand
        .iter()
        .find(|c| c.finish == CardFinish::Golden)
        .expect("bonus golden legendary granted");
    let def = engine.card_def(&granted_leg.card_id).expect("card def");
    assert_eq!(def.rarity, Rarity::Legendary);
    assert_eq!(granted_leg.cost, def.cost.saturating_sub(2));
}

#[test]
fn focus_sash_saves_hero_from_lethal_once_and_end_of_turn_heal_restores_hp() {
    let modifiers = MatchModifiers {
        p1: vec![
            PassiveEffect::FocusSash { armor_gain: 3 },
            PassiveEffect::EndOfTurnHeroHeal { amount: 2 },
        ],
        p2: vec![PassiveEffect::HeroPowerBonusDamage { amount: 1 }],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        99,
        HeroClass::Grass,
        HeroClass::Fire,
        simple_deck("neutral_25"),
        simple_deck("neutral_25"),
        all_core_defs(),
        modifiers,
    )
    .expect("init match");

    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    // Ensure P2's turn to blast P1 with Champion Ember Shot (2 + 1 = 3 damage).
    if engine.state.active_player != PlayerId::P2 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }
    engine.state.player_mut(PlayerId::P2).mana = 10;
    engine.state.player_mut(PlayerId::P1).hero.hp = 2;
    engine.state.player_mut(PlayerId::P1).hero.armor = 0;

    engine
        .apply_action(GameAction::UseHeroPower {
            player: PlayerId::P2,
            target: None,
            apply_type_effectiveness: false,
        })
        .expect("fire hero power");

    // Focus Sash triggered: P1 survives at 1 HP with +3 Armor!
    assert_eq!(engine.state.phase, GamePhase::Main);
    assert_eq!(engine.state.player(PlayerId::P1).hero.hp, 1);
    assert_eq!(engine.state.player(PlayerId::P1).hero.armor, 3);
    assert!(engine.state.player(PlayerId::P1).focus_sash_used);
    assert_eq!(engine.state.player(PlayerId::P2).battle_stats.damage_dealt_to_hero, 3);

    // End P2's turn -> P1 ends turn -> EndOfTurnHeroHeal restores +2 HP (1 -> 3).
    engine.apply_action(GameAction::EndTurn { player: PlayerId::P2 }).unwrap();
    engine.apply_action(GameAction::EndTurn { player: PlayerId::P1 }).unwrap();
    assert_eq!(engine.state.player(PlayerId::P1).hero.hp, 3);
}

#[test]
fn choice_band_rare_candy_agatha_ping_and_max_revive_work_deterministically() {
    let modifiers = MatchModifiers {
        p1: vec![
            PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
            PassiveEffect::EvolveBonus {
                cost_reduction: 1,
                bonus_attack: 2,
                bonus_health: 2,
            },
            PassiveEffect::FriendlyDeathEnemyHeroDamage { amount: 1 },
            PassiveEffect::MaxRevive,
        ],
        p2: vec![],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        7,
        HeroClass::Fire,
        HeroClass::Water,
        simple_deck("fire_01"),
        simple_deck("neutral_25"),
        all_core_defs(),
        modifiers,
    )
    .expect("init match");

    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }
    engine.state.player_mut(PlayerId::P1).mana = 10;

    // Put Charmander (fire_01, 1 mana) and Charmeleon (fire_02, 3 mana) in P1's hand.
    let charmander_id = engine.state.alloc_entity_id();
    let charmeleon_id = engine.state.alloc_entity_id();
    let charmander_def = engine.card_def("fire_01").unwrap().clone();
    let charmeleon_def = engine.card_def("fire_02").unwrap().clone();
    engine.state.player_mut(PlayerId::P1).hand = vec![
        CardInstance {
            entity_id: charmander_id,
            card_id: "fire_01".to_string(),
            finish: CardFinish::Normal,
            cost: charmander_def.cost,
            owner: PlayerId::P1,
        },
        CardInstance {
            entity_id: charmeleon_id,
            card_id: "fire_02".to_string(),
            finish: CardFinish::Normal,
            cost: charmeleon_def.cost,
            owner: PlayerId::P1,
        },
    ];

    // Play Charmander -> gets +1 Attack from Choice Band.
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("play charmander");
    let m0 = &engine.state.player(PlayerId::P1).board[0];
    assert_eq!(m0.attack, charmander_def.attack.unwrap() + 1);
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.minions_played, 1);

    // Evolve Charmander -> Charmeleon with Rare Candy (-1 cost, +2/+2 extra on top of +1/+1).
    let expected_cost = charmeleon_def
        .cost
        .saturating_sub(charmander_def.cost)
        .saturating_sub(1);
    let onto_id = m0.entity_id;
    assert_eq!(
        engine.evolve_cost(&engine.state.player(PlayerId::P1).hand[0], m0),
        expected_cost
    );

    let mana_before = engine.state.player(PlayerId::P1).mana;
    engine
        .apply_action(GameAction::Evolve {
            player: PlayerId::P1,
            hand_index: 0,
            onto: onto_id,
            target: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("evolve charmeleon");
    assert_eq!(engine.state.player(PlayerId::P1).mana, mana_before - expected_cost);
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.evolutions_performed, 1);

    let evolved = &engine.state.player(PlayerId::P1).board[0];
    // Attack = Charmeleon base + Choice Band (+1 carried) + EVOLVE_BONUS (+1) + Rare Candy (+2)
    assert_eq!(evolved.attack, charmeleon_def.attack.unwrap() + 4);
    assert_eq!(evolved.max_health, charmeleon_def.health.unwrap() + 3);

    // Kill the evolved minion -> FriendlyDeathEnemyHeroDamage pings P2 for 1 AND MaxRevive re-summons at 1 HP!
    let p2_hp_before = engine.state.player(PlayerId::P2).hero.hp;
    let p2_armor_before = engine.state.player(PlayerId::P2).hero.armor;
    engine.state.player_mut(PlayerId::P1).board[0].health = 0;
    engine.resolve_deaths();

    assert!(engine.state.player(PlayerId::P1).max_revive_used);
    assert_eq!(engine.state.player(PlayerId::P1).board.len(), 1);
    assert_eq!(engine.state.player(PlayerId::P1).board[0].health, 1);
    let p2_total_before = p2_hp_before + p2_armor_before as i32;
    let p2_total_after = engine.state.player(PlayerId::P2).hero.hp
        + engine.state.player(PlayerId::P2).hero.armor as i32;
    assert_eq!(p2_total_after, p2_total_before - 1);
}

#[test]
fn bonus_heal_amount_boosts_fairy_hero_power() {
    let modifiers = MatchModifiers {
        p1: vec![PassiveEffect::BonusHealAmount { amount: 1 }],
        p2: vec![],
    };
    let mut engine = GameEngine::new_match_with_modifiers(
        13,
        HeroClass::Fairy,
        HeroClass::Water,
        simple_deck("neutral_25"),
        simple_deck("neutral_25"),
        all_core_defs(),
        modifiers,
    )
    .expect("init match");
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();
    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }
    engine.state.player_mut(PlayerId::P1).mana = 10;
    engine.state.player_mut(PlayerId::P1).hero.hp = 20;

    engine
        .apply_action(GameAction::UseHeroPower {
            player: PlayerId::P1,
            target: Some(TargetRef::Hero(PlayerId::P1)),
            apply_type_effectiveness: false,
        })
        .expect("wish heal");
    // Base 2 + BonusHealAmount 1 = 3 healed (20 -> 23)
    assert_eq!(engine.state.player(PlayerId::P1).hero.hp, 23);
}

#[test]
fn permanent_inverse_room_choice_scarf_and_shiny_forge_work() {
    let modifiers = MatchModifiers {
        p1: vec![
            PassiveEffect::PermanentInverseRoom,
            PassiveEffect::FirstCardCostReduction { amount: 1 },
            PassiveEffect::GoldenCardStatBonus {
                attack: 1,
                health: 1,
            },
        ],
        p2: vec![],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        55,
        HeroClass::Fire,
        HeroClass::Water,
        simple_deck("neutral_25"),
        simple_deck("neutral_25"),
        all_core_defs(),
        modifiers,
    )
    .expect("init match");

    assert!(engine.state.inverse_type_turns > 0);
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }
    // Inverse room must still stay active across turn transitions!
    assert!(engine.state.inverse_type_turns > 0);

    // Put a 2-cost Golden Eevee (neutral_25) in hand with only 1 mana -> Choice Scarf lets it cost 1!
    let eevee_def = engine.card_def("neutral_25").unwrap().clone();
    let eid = engine.state.alloc_entity_id();
    engine.state.player_mut(PlayerId::P1).mana = eevee_def.cost.saturating_sub(1);
    engine.state.player_mut(PlayerId::P1).hand = vec![CardInstance {
        entity_id: eid,
        card_id: "neutral_25".to_string(),
        finish: CardFinish::Golden,
        cost: eevee_def.cost,
        owner: PlayerId::P1,
    }];

    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("play discounted golden minion");

    let summoned = &engine.state.player(PlayerId::P1).board[0];
    assert_eq!(summoned.attack, eevee_def.attack.unwrap() + 1);
    assert_eq!(summoned.max_health, eevee_def.health.unwrap() + 1);
    assert_eq!(engine.state.player(PlayerId::P1).mana, 0);
}

#[test]
fn extended_battle_stats_track_super_effective_guard_secret_weapon_heal_armor_hp_and_kills() {
    let mut engine = GameEngine::new_match_with_modifiers(
        303,
        HeroClass::Fire,
        HeroClass::Grass,
        simple_deck("fire_01"),
        simple_deck("grass_03"),
        all_core_defs(),
        MatchModifiers::default(),
    )
    .expect("init match");
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();

    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }

    // Seed P1 hand with:
    // 0: fire_03 (Ember: 1 mana Fire spell, 3 damage)
    // 1: fire_07 (Fire Spin: 2 mana Secret, triggers on enemy hero attack)
    // 2: fire_10 (Flame Fang: 3 mana 3/3 Weapon)
    // 3: fire_01 (Charmander: 1 mana Fire minion)
    // 4: steel_rock_06 (Harden: 2 mana +5 Armor + draw)
    let make_card = |e: &mut GameEngine, id: &str, owner: PlayerId| {
        let def = e.card_def(id).expect("card exists").clone();
        CardInstance {
            entity_id: e.state.alloc_entity_id(),
            card_id: id.to_string(),
            finish: CardFinish::Normal,
            cost: def.cost,
            owner,
        }
    };
    let c_ember = make_card(&mut engine, "fire_03", PlayerId::P1);
    let c_secret = make_card(&mut engine, "fire_07", PlayerId::P1);
    let c_weapon = make_card(&mut engine, "fire_10", PlayerId::P1);
    let c_minion = make_card(&mut engine, "fire_01", PlayerId::P1);
    let c_harden = make_card(&mut engine, "steel_rock_06", PlayerId::P1);
    engine.state.player_mut(PlayerId::P1).hand = vec![c_ember, c_secret, c_weapon, c_minion, c_harden];
    engine.state.player_mut(PlayerId::P1).mana = 10;

    // Place a Grass minion (grass_03: Oddish) on P2's board so Fire spell deals x2 Super Effective & kills it.
    let oddish_eid = engine.state.alloc_entity_id();
    let oddish_seq = engine.state.alloc_summon_seq();
    let oddish_def = engine.card_def("grass_03").unwrap().clone();
    engine
        .state
        .player_mut(PlayerId::P2)
        .board
        .push(pokestone_core::MinionInstance {
            entity_id: oddish_eid,
            card_id: oddish_def.id.clone(),
            owner: PlayerId::P2,
            finish: CardFinish::Normal,
            pokemon_type: oddish_def.pokemon_type,
            attack: 2,
            health: 4,
            max_health: 4,
            keywords: vec![],
            spell_damage: 0,
            divine_shield: false,
            stealth: false,
            frozen: false,
            status: None,
            confused_turns: 0,
            silenced: false,
            summoning_sick: false,
            attacks_this_turn: 0,
            type_guard: false,
            summon_seq: oddish_seq,
        });

    // 1. Cast Ember with Type Burst onto Grass Oddish -> Super Effective (6 dmg) + kills it!
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: Some(TargetRef::Minion(oddish_eid)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .expect("cast ember with type burst");
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.super_effective_hits, 1);
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.minions_destroyed, 1);

    // 2. Play Fire Spin secret (now index 0), Flame Fang weapon (now index 0), Charmander (index 0), Harden (index 0).
    for _ in 0..4 {
        engine.state.player_mut(PlayerId::P1).mana = 10;
        engine
            .apply_action(GameAction::PlayCard {
                player: PlayerId::P1,
                hand_index: 0,
                target: None,
                position: None,
                choose_one_index: None,
                apply_type_effectiveness: false,
            })
            .expect("play card");
    }
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.weapons_equipped, 1);
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.armor_gained, 5);

    // 3. Activate Type Guard on P1's Charmander.
    let charm_eid = engine.state.player(PlayerId::P1).board[0].entity_id;
    engine
        .apply_action(GameAction::ActivateTypeGuard {
            player: PlayerId::P1,
            target: TargetRef::Minion(charm_eid),
        })
        .expect("activate type guard");
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.type_guards_used, 1);

    // 4. Use P1 Hero Power.
    engine.state.player_mut(PlayerId::P1).mana = 10;
    engine
        .apply_action(GameAction::UseHeroPower {
            player: PlayerId::P1,
            target: None,
            apply_type_effectiveness: false,
        })
        .expect("use p1 hero power");
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.hero_powers_used, 1);

    // 5. End turn -> P2 uses Grass hero power (+1 attack, +1 armor), heals via Life Dew, and attacks P1 hero triggering Fire Spin!
    engine.apply_action(GameAction::EndTurn { player: PlayerId::P1 }).unwrap();
    engine.state.player_mut(PlayerId::P2).mana = 10;
    engine.state.player_mut(PlayerId::P2).hero.hp = 20;
    let c_heal = make_card(&mut engine, "water_10", PlayerId::P2);
    engine.state.player_mut(PlayerId::P2).hand.insert(0, c_heal);
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P2,
            hand_index: 0,
            target: Some(TargetRef::Hero(PlayerId::P2)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("cast heal spell");
    assert!(engine.state.player(PlayerId::P2).battle_stats.healing_done > 0);

    engine
        .apply_action(GameAction::UseHeroPower {
            player: PlayerId::P2,
            target: None,
            apply_type_effectiveness: false,
        })
        .expect("grass hero power");
    assert_eq!(engine.state.player(PlayerId::P2).battle_stats.hero_powers_used, 1);
    assert_eq!(engine.state.player(PlayerId::P2).battle_stats.armor_gained, 1);

    engine
        .apply_action(GameAction::Attack {
            player: PlayerId::P2,
            attacker: TargetRef::Hero(PlayerId::P2),
            defender: TargetRef::Hero(PlayerId::P1),
            apply_type_effectiveness: false,
        })
        .expect("p2 hero attacks p1 hero to trigger secret");
    assert_eq!(engine.state.player(PlayerId::P1).battle_stats.secrets_triggered, 1);
}

#[test]
fn phase_b_rule_breaking_relic_passives_work() {
    let modifiers = MatchModifiers {
        p1: vec![
            PassiveEffect::FriendlyMinionHealthBonus { amount: 2 },
            PassiveEffect::DoubleBattlecry,
            PassiveEffect::DoubleDeathrattle,
            PassiveEffect::EchoFirstSpell,
            PassiveEffect::EvolveGrantsRushAndDraw,
            PassiveEffect::KingRockFreezeOnAttack,
            PassiveEffect::ShellBellHeroHealOnKill { amount: 2 },
            PassiveEffect::WeaknessOverkillBurst,
            PassiveEffect::EndOfTurnHandDiscount { amount: 1 },
            PassiveEffect::TurnStartTypeBurstRecharge,
            PassiveEffect::MinionSummonDivineShield,
            PassiveEffect::BonusCardDrawOnTurn1 { count: 1 },
        ],
        p2: vec![],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        777,
        HeroClass::Water,
        HeroClass::Grass,
        simple_deck("water_01"),
        simple_deck("grass_06"),
        all_core_defs(),
        modifiers,
    )
    .expect("init match");
    engine.register_deathrattle(
        "fire_01",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 2,
        },
    );

    let p1_hand_before_mull = engine.state.player(PlayerId::P1).hand.len();
    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();
    // BonusCardDrawOnTurn1 drew +1 extra card after mulligan.
    assert!(engine.state.player(PlayerId::P1).hand.len() >= p1_hand_before_mull + 1);

    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }
    // TurnStartTypeBurstRecharge recharged +1 Type Energy on P1's turn start (2 -> 3).
    assert!(engine.state.player(PlayerId::P1).hero.type_burst_charges >= 3);

    let make_card = |e: &mut GameEngine, id: &str| {
        let def = e.card_def(id).expect("card exists").clone();
        CardInstance {
            entity_id: e.state.alloc_entity_id(),
            card_id: id.to_string(),
            finish: CardFinish::Normal,
            cost: def.cost,
            owner: PlayerId::P1,
        }
    };

    // 1. DoubleBattlecry + Eviolite (+2 HP) + Assault Vest (first summon gets Divine Shield):
    // Play Gigalith (steel_rock_10: 5/7 Taunt, Battlecry: Gain 4 Armor) -> 8 Armor, 9 HP, Divine Shield!
    engine.state.player_mut(PlayerId::P1).mana = 10;
    let c_gigalith = make_card(&mut engine, "steel_rock_10");
    let c_squirtle = make_card(&mut engine, "water_01");
    let c_wartortle = make_card(&mut engine, "water_02");
    let c_ember = make_card(&mut engine, "fire_03");
    engine.state.player_mut(PlayerId::P1).hand =
        vec![c_gigalith, c_squirtle, c_wartortle, c_ember];

    let armor_before = engine.state.player(PlayerId::P1).hero.armor;
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("play gigalith");
    assert_eq!(engine.state.player(PlayerId::P1).hero.armor, armor_before + 8);
    let gigalith = &engine.state.player(PlayerId::P1).board[0];
    assert_eq!(gigalith.max_health, 9); // 7 base + 2 Eviolite
    assert!(gigalith.divine_shield); // Assault Vest

    // 2. EvolveGrantsRushAndDraw (Mega Ring): play Squirtle then evolve into Wartortle -> gains Rush & draws 1!
    engine.state.player_mut(PlayerId::P1).mana = 10;
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("play squirtle");
    let squirtle_eid = engine.state.player(PlayerId::P1).board[1].entity_id;
    let hand_before_evolve = engine.state.player(PlayerId::P1).hand.len();
    engine
        .apply_action(GameAction::Evolve {
            player: PlayerId::P1,
            hand_index: 0,
            onto: squirtle_eid,
            target: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("evolve squirtle into wartortle");
    let wartortle_eid = {
        let wartortle = &engine.state.player(PlayerId::P1).board[1];
        assert!(wartortle.keywords.contains(&Keyword::Rush));
        wartortle.entity_id
    };
    assert_eq!(engine.state.player(PlayerId::P1).hand.len(), hand_before_evolve); // -1 played + 1 drawn

    // 3. King's Rock Freeze on Attack + WeaknessOverkillBurst + Shell Bell heal:
    let enemy_chiko_eid = engine.summon_token(PlayerId::P2, "grass_06").unwrap(); // 3/5 Grass
    engine
        .apply_action(GameAction::Attack {
            player: PlayerId::P1,
            attacker: TargetRef::Minion(wartortle_eid),
            defender: TargetRef::Minion(enemy_chiko_eid),
            apply_type_effectiveness: false,
        })
        .expect("rush wartortle attacks chikorita");
    let chiko_after_atk = engine
        .state
        .player(PlayerId::P2)
        .board
        .iter()
        .find(|m| m.entity_id == enemy_chiko_eid)
        .expect("chikorita still alive at 2 HP");
    assert!(chiko_after_atk.frozen);

    // Cast first spell of the turn (Ember: 3 Fire dmg) onto P2 hero -> EchoFirstSpell casts twice (6 dmg)!
    engine.state.player_mut(PlayerId::P2).hero.armor = 0;
    let p2_hp_pre_echo = engine.state.player(PlayerId::P2).hero.hp;
    engine.state.player_mut(PlayerId::P1).mana = 10;
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: Some(TargetRef::Hero(PlayerId::P2)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("cast echoed ember at enemy hero");
    assert_eq!(engine.state.player(PlayerId::P2).hero.hp, p2_hp_pre_echo - 6);

    // Put a fresh 4-HP Grass Bellsprout on P2's board and cast a second Ember with Type Burst!
    // WeaknessOverkillBurst turns 3 -> 6 (x2) -> 9 (x3), killing 4 HP Bellsprout and splashing 5 overkill to P2 hero,
    // while Shell Bell heals P1 hero by +2!
    let c_ember_2 = make_card(&mut engine, "fire_03");
    engine.state.player_mut(PlayerId::P1).hand.insert(0, c_ember_2);
    let enemy_sprout_eid = engine.summon_token(PlayerId::P2, "grass_05").unwrap(); // 2/4 Grass
    engine.state.player_mut(PlayerId::P1).hero.hp = 20;
    let p2_hp_before = engine.state.player(PlayerId::P2).hero.hp;
    engine.state.player_mut(PlayerId::P1).mana = 10;
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: 0,
            target: Some(TargetRef::Minion(enemy_sprout_eid)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: true,
        })
        .expect("cast ember with burst + weakness overkill");
    assert_eq!(engine.state.player(PlayerId::P2).hero.hp, p2_hp_before - 5);
    assert_eq!(engine.state.player(PlayerId::P1).hero.hp, 22); // Shell Bell +2 on enemy kill

    // 4. DoubleDeathrattle: summon fire_01 with Deathrattle (2 dmg to enemy hero) and kill it -> deals 4 total!
    let dr_eid = engine.summon_token(PlayerId::P1, "fire_01").unwrap();
    if let Some(m) = engine
        .state
        .player_mut(PlayerId::P1)
        .board
        .iter_mut()
        .find(|m| m.entity_id == dr_eid)
    {
        m.keywords.push(Keyword::Deathrattle);
        m.health = 0;
    }
    let p2_hp_pre_dr = engine.state.player(PlayerId::P2).hero.hp;
    engine.resolve_deaths();
    assert_eq!(engine.state.player(PlayerId::P2).hero.hp, p2_hp_pre_dr - 4);

    // 5. EndOfTurnHandDiscount (Exp. Share): ending turn reduces cost of a hand card by 1!
    let cost_sum_before: u32 = engine
        .state
        .player(PlayerId::P1)
        .hand
        .iter()
        .map(|c| u32::from(c.cost))
        .sum();
    assert!(cost_sum_before >= 1);
    engine.apply_action(GameAction::EndTurn { player: PlayerId::P1 }).unwrap();
    let cost_sum_after: u32 = engine
        .state
        .player(PlayerId::P1)
        .hand
        .iter()
        .map(|c| u32::from(c.cost))
        .sum();
    assert_eq!(cost_sum_after, cost_sum_before - 1);
}

#[test]
fn tower_wild_encounter_and_catch_ball_captures_without_deathrattle() {
    let modifiers = MatchModifiers {
        p1: vec![PassiveEffect::StartingCatchBall {
            ball_card_id: TOWER_ULTRA_BALL_ID.to_string(),
        }],
        p2: vec![PassiveEffect::WildTowerEncounter {
            card_id: "esper_01".to_string(),
            shiny: true,
            max_attack: 2,
            max_health: 4,
        }],
    };

    let mut engine = GameEngine::new_match_with_modifiers(
        909,
        HeroClass::Fire,
        HeroClass::Water,
        simple_deck("fire_01"),
        simple_deck("water_01"),
        all_core_defs(),
        modifiers,
    )
    .expect("init wild match");
    engine.register_deathrattle(
        "esper_01",
        DeathrattleEffect::DamageHero {
            target_opponent: true,
            amount: 5,
        },
    );

    assert_eq!(engine.state.wild_entity_ids.len(), 1);
    let wild_eid = engine.state.wild_entity_ids[0];
    let wild_minion = engine
        .state
        .player(PlayerId::P2)
        .board
        .iter()
        .find(|m| m.entity_id == wild_eid)
        .expect("wild minion on P2 board");
    assert_eq!(wild_minion.finish, CardFinish::Golden);
    assert!(wild_minion.attack <= 2 && wild_minion.max_health <= 4);

    engine.submit_mulligan(PlayerId::P1, vec![]).unwrap();
    engine.submit_mulligan(PlayerId::P2, vec![]).unwrap();
    if engine.state.active_player != PlayerId::P1 {
        let active = engine.state.active_player;
        engine.apply_action(GameAction::EndTurn { player: active }).unwrap();
    }

    // Ultra Ball was added to P1's hand post-mulligan!
    let ball_idx = engine
        .state
        .player(PlayerId::P1)
        .hand
        .iter()
        .position(|c| c.card_id == TOWER_ULTRA_BALL_ID)
        .expect("ultra ball in hand");

    // Weaken Wild Shiny Abra to 1 HP and attach Deathrattle keyword -> capture is 100% and MUST NOT trigger Deathrattle!
    if let Some(m) = engine
        .state
        .player_mut(PlayerId::P2)
        .board
        .iter_mut()
        .find(|m| m.entity_id == wild_eid)
    {
        m.keywords.push(Keyword::Deathrattle);
        m.health = 1;
    }

    let p1_hp_before = engine.state.player(PlayerId::P1).hero.hp;
    engine.state.player_mut(PlayerId::P1).mana = 5;
    engine
        .apply_action(GameAction::PlayCard {
            player: PlayerId::P1,
            hand_index: ball_idx,
            target: Some(TargetRef::Minion(wild_eid)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("throw ultra ball");

    assert!(engine.state.wild_entity_ids.is_empty());
    assert!(engine.state.player(PlayerId::P2).board.is_empty());
    assert_eq!(engine.state.player(PlayerId::P1).hero.hp, p1_hp_before); // Deathrattle skipped!
    assert_eq!(
        engine.state.player(PlayerId::P1).caught_pokemon,
        vec![("esper_01".to_string(), true)]
    );
    assert!(engine
        .state
        .player(PlayerId::P1)
        .hand
        .iter()
        .any(|c| c.card_id == "esper_01" && c.finish == CardFinish::Golden && c.cost == 0));
    assert!(engine.state.event_queue.iter().any(|e| matches!(
        e,
        GameEvent::WildPokemonCaught {
            player: PlayerId::P1,
            card_id,
            shiny: true,
            ..
        } if card_id == "esper_01"
    )));
}
