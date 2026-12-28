//! Evolution, ongoing abilities and type synergies, played with the shipped cards.

use pokestone_core::ai::choose_action;
use pokestone_core::keywords::silence_minion;
use pokestone_core::{
    CardDatabase, CardDef, CardFinish, CardInstance, EngineError, EntityId, GameAction, GameEngine,
    GameEvent, HeroClass, MinionInstance, PlayerId, TargetRef,
};

const ME: PlayerId = PlayerId::P1;
const FOE: PlayerId = PlayerId::P2;

/// A match in ME's turn with 10 mana, empty hands and empty boards.
fn my_turn() -> GameEngine {
    let defs: Vec<CardDef> =
        CardDatabase::standard_core().all_cards().iter().map(|c| c.def.clone()).collect();
    let deck = vec![("neutral_02".to_string(), CardFinish::Normal); 30];
    let mut engine =
        GameEngine::new_match(7, HeroClass::Water, HeroClass::Fire, deck.clone(), deck, defs)
            .expect("match starts");
    for player in [ME, FOE] {
        engine
            .apply_action(GameAction::Mulligan { player, replace_indices: vec![] })
            .expect("mulligan");
    }
    if engine.state.active_player == FOE {
        engine.apply_action(GameAction::EndTurn { player: FOE }).expect("foe passes");
    }
    for player in [ME, FOE] {
        engine.state.player_mut(player).hand.clear();
    }
    engine.state.player_mut(ME).mana = 10;
    engine
}

fn give(engine: &mut GameEngine, card_id: &str) -> usize {
    let cost = engine.card_def(card_id).expect("card exists").cost;
    let entity_id = engine.state.alloc_entity_id();
    let hand = &mut engine.state.player_mut(ME).hand;
    hand.push(CardInstance {
        entity_id,
        card_id: card_id.to_string(),
        finish: CardFinish::Normal,
        cost,
        owner: ME,
    });
    hand.len() - 1
}

fn play(engine: &mut GameEngine, card_id: &str, target: Option<TargetRef>) {
    let hand_index = give(engine, card_id);
    engine
        .apply_action(GameAction::PlayCard {
            player: ME,
            hand_index,
            target,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("card is playable");
}

fn evolve(engine: &mut GameEngine, card_id: &str, onto: EntityId) -> Result<(), EngineError> {
    let hand_index = give(engine, card_id);
    engine.apply_action(GameAction::Evolve {
        player: ME,
        hand_index,
        onto,
        target: None,
        choose_one_index: None,
        apply_type_effectiveness: false,
    })
}

fn minion(engine: &GameEngine, id: EntityId) -> &MinionInstance {
    let players = &engine.state.players;
    players.iter().flat_map(|p| &p.board).find(|m| m.entity_id == id).expect("minion on board")
}

fn minion_mut(engine: &mut GameEngine, id: EntityId) -> &mut MinionInstance {
    let players = &mut engine.state.players;
    players.iter_mut().flat_map(|p| &mut p.board).find(|m| m.entity_id == id).expect("on board")
}

#[test]
fn evolving_keeps_buffs_heals_readies_and_costs_the_difference() {
    let mut engine = my_turn();
    let id = engine.summon_token(ME, "steel_rock_02").expect("Graveler");
    let before = minion_mut(&mut engine, id);
    before.attack += 2;
    before.max_health += 3;
    before.summoning_sick = false;
    before.attacks_this_turn = 1;
    before.frozen = true;
    let base = before.max_health - 3;
    let golem = engine.card_def("steel_rock_07").expect("Golem").clone();
    let graveler = engine.card_def("steel_rock_02").expect("Graveler").clone();

    evolve(&mut engine, "steel_rock_07", id).expect("Graveler evolves into Golem");

    let after = minion(&engine, id);
    assert_eq!(base, graveler.health.unwrap());
    assert_eq!(after.card_id, "steel_rock_07");
    assert_eq!(after.attack, golem.attack.unwrap() + 2 + 1);
    assert_eq!(after.max_health, golem.health.unwrap() + 3 + 1);
    assert_eq!(after.health, after.max_health, "fully healed");
    assert_eq!((after.summoning_sick, after.frozen, after.attacks_this_turn), (false, false, 0));
    assert_eq!(engine.state.player(ME).mana, 10 - (golem.cost - graveler.cost));
    assert_eq!(engine.state.player(ME).board.len(), 1);
}

#[test]
fn playing_a_pokemon_puts_its_next_stage_on_top_of_the_deck() {
    let mut engine = my_turn();
    let mut graveler = engine.state.player(ME).deck[0].clone();
    graveler.card_id = "steel_rock_02".to_string();
    let wanted = graveler.entity_id;
    engine.state.player_mut(ME).deck[0] = graveler;
    engine.state.player_mut(ME).hand.clear();
    let hand_index = give(&mut engine, "steel_rock_01");
    engine
        .apply_action(GameAction::PlayCard {
            player: ME,
            hand_index,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("Geodude is playable");
    assert_eq!(engine.state.player(ME).deck.last().map(|card| card.entity_id), Some(wanted));
}

#[test]
fn only_the_next_stage_of_the_same_species_evolves() {
    let mut engine = my_turn();
    let id = engine.summon_token(ME, "steel_rock_01").expect("Geodude");
    assert!(matches!(evolve(&mut engine, "steel_rock_07", id), Err(EngineError::IllegalAction(_))));
    assert_eq!(engine.state.player(ME).mana, 10);
}

#[test]
fn a_full_board_can_still_evolve_and_the_offer_is_listed() {
    let mut engine = my_turn();
    let ids: Vec<_> = (0..7).map(|_| engine.summon_token(ME, "steel_rock_01").unwrap()).collect();
    give(&mut engine, "steel_rock_02");
    let offers = engine
        .compute_valid_actions(ME)
        .into_iter()
        .filter(|va| matches!(va.action, GameAction::Evolve { .. }))
        .count();
    assert_eq!(offers, ids.len());
}

#[test]
fn casting_a_spell_sets_off_spell_abilities_unless_silenced() {
    let mut engine = my_turn();
    let ready = engine.summon_token(ME, "esper_01").expect("Abra");
    let silenced = engine.summon_token(ME, "esper_01").expect("Abra");
    let attack = minion(&engine, ready).attack;
    let defs: std::collections::HashMap<_, _> =
        CardDatabase::standard_core().all_cards().iter().map(|c| (c.def.id.clone(), c.def.clone())).collect();
    silence_minion(&mut engine.state, &defs, silenced).expect("minion on board");
    play(&mut engine, "water_06", Some(TargetRef::Hero(FOE)));
    assert_eq!(minion(&engine, ready).attack, attack + 1);
    assert_eq!(minion(&engine, silenced).attack, attack);
}

#[test]
fn playing_a_type_buffs_its_watchers_but_not_itself() {
    let mut engine = my_turn();
    play(&mut engine, "water_01", None);
    let first = engine.state.player(ME).board[0].clone();
    play(&mut engine, "water_01", None);
    let board = &engine.state.player(ME).board;
    assert_eq!(board[0].attack, first.attack + 1);
    assert_eq!(board[1].attack, first.attack);
}

#[test]
fn damage_and_deaths_are_answered_by_survivors() {
    let mut engine = my_turn();
    let onix = engine.summon_token(ME, "steel_rock_03").expect("Onix");
    let duskull = engine.summon_token(ME, "ghost_05").expect("Duskull");
    let doomed = engine.summon_token(ME, "neutral_01").expect("Caterpie");
    minion_mut(&mut engine, doomed).health = 1;
    let (onix_attack, duskull_attack) = (minion(&engine, onix).attack, minion(&engine, duskull).attack);
    play(&mut engine, "steel_rock_04", None);
    assert_eq!(minion(&engine, onix).attack, onix_attack + 1);
    assert_eq!(minion(&engine, duskull).attack, duskull_attack + 1);
}

#[test]
fn end_of_turn_abilities_fire_for_their_owner_only() {
    let mut engine = my_turn();
    engine.summon_token(ME, "electric_10").expect("Electabuzz");
    engine.summon_token(FOE, "electric_10").expect("Electabuzz");
    engine.apply_action(GameAction::EndTurn { player: ME }).expect("turn ends");
    assert_eq!(engine.state.player(ME).board.len(), 2);
    assert_eq!(engine.state.player(FOE).board.len(), 1);
}

#[test]
fn a_synergy_battlecry_needs_another_minion_of_the_type() {
    let mut engine = my_turn();
    play(&mut engine, "electric_05", None);
    assert_eq!(engine.state.player(ME).hand.len(), 0);
    play(&mut engine, "electric_05", None);
    assert_eq!(engine.state.player(ME).hand.len(), 1);
}

#[test]
fn spells_and_battlecries_offer_the_targets_their_text_allows() {
    let mut engine = my_turn();
    let mine = engine.summon_token(ME, "neutral_17").expect("Machop");
    let theirs = engine.summon_token(FOE, "neutral_17").expect("Machop");
    let offered = |engine: &mut GameEngine, card_id: &str| -> Vec<Option<TargetRef>> {
        engine.state.player_mut(ME).hand.clear();
        give(engine, card_id);
        let mut targets: Vec<_> = engine
            .compute_valid_actions(ME)
            .into_iter()
            .filter_map(|va| match va.action {
                GameAction::PlayCard { target, .. } => Some(target),
                _ => None,
            })
            .collect();
        targets.dedup();
        targets
    };
    assert_eq!(offered(&mut engine, "water_06").len(), 4, "any character");
    assert_eq!(offered(&mut engine, "steel_rock_12"), [Some(TargetRef::Minion(theirs))]);
    assert_eq!(offered(&mut engine, "neutral_10"), [Some(TargetRef::Minion(mine))]);
    assert_eq!(offered(&mut engine, "water_03"), [None]);

    engine.state.player_mut(ME).hand.clear();
    let hand_index = give(&mut engine, "steel_rock_12");
    let own_minion = engine.apply_action(GameAction::PlayCard {
        player: ME,
        hand_index,
        target: Some(TargetRef::Minion(mine)),
        position: None,
        choose_one_index: None,
        apply_type_effectiveness: false,
    });
    assert!(matches!(own_minion, Err(EngineError::InvalidTarget(_))));
}

#[test]
fn the_ai_evolves_when_it_can() {
    let mut engine = my_turn();
    engine.summon_token(ME, "ghost_05").expect("Duskull");
    give(&mut engine, "ghost_08");
    engine.state.player_mut(ME).mana = 4;
    let action = choose_action(&engine, ME);
    assert!(matches!(action, GameAction::Evolve { .. }), "{action:?}");
    engine.apply_action(action).expect("legal");
    assert!(engine.state.event_queue.iter().any(|e| matches!(e, GameEvent::MinionEvolved { .. })));
}

#[test]
fn find_next_stage_never_tutors_spells_or_weapons() {
    let mut engine = my_turn();
    // Place `esper_10` (Hypnosis, Spell, dex 281 = Kirlia) in deck, then play `esper_06` (Ralts, dex 280).
    let mut hypnosis = engine.state.player(ME).deck[0].clone();
    hypnosis.card_id = "esper_10".to_string();
    let hypnosis_eid = hypnosis.entity_id;
    engine.state.player_mut(ME).deck[0] = hypnosis;
    play(&mut engine, "esper_06", None);
    assert_ne!(
        engine.state.player(ME).deck.last().map(|c| c.entity_id),
        Some(hypnosis_eid),
        "spells sharing a dex_id with a next stage must not be tutored to top of deck"
    );
}

#[test]
fn secret_triggers_you_cast_spell_and_counterspell_counters_spells_and_secrets() {
    let mut engine = my_turn();
    let abra = engine.summon_token(ME, "esper_01").expect("Abra");
    let atk_before = minion(&engine, abra).attack;
    play(&mut engine, "esper_17", None); // Magic Coat (Counterspell)
    assert_eq!(minion(&engine, abra).attack, atk_before + 1);
    assert_eq!(engine.state.player(ME).battle_stats.spells_cast, 1);

    // End turn so FOE casts a spell into Magic Coat
    engine.apply_action(GameAction::EndTurn { player: ME }).unwrap();
    engine.state.player_mut(FOE).mana = 10;
    let fireball_idx = {
        let eid = engine.state.alloc_entity_id();
        let hand = &mut engine.state.player_mut(FOE).hand;
        hand.push(CardInstance {
            entity_id: eid,
            card_id: "fire_03".to_string(),
            finish: CardFinish::Normal,
            cost: 1,
            owner: FOE,
        });
        hand.len() - 1
    };
    let my_hp_before = engine.state.player(ME).hero.hp;
    engine
        .apply_action(GameAction::PlayCard {
            player: FOE,
            hand_index: fireball_idx,
            target: Some(TargetRef::Hero(ME)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(engine.state.player(ME).hero.hp, my_hp_before);
    assert!(engine.state.player(ME).secrets.is_empty());
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::SpellCountered { card_id, .. } if card_id == "fire_03")));
}

#[test]
fn new_conditional_and_utility_spells_enforce_rules_cleanly() {
    // 1. Heavy Slam (3 mana): gains 3 Armor first, then deals Armor damage to enemy minion.
    let mut engine = my_turn();
    engine.state.player_mut(ME).hero.armor = 2;
    let foe_tank = engine.summon_token(FOE, "neutral_18").expect("Machoke 5/6");
    play(&mut engine, "steel_rock_12", Some(TargetRef::Minion(foe_tank)));
    assert_eq!(engine.state.player(ME).hero.armor, 5);
    assert_eq!(minion(&engine, foe_tank).health, 1);

    // 2. Stone Edge only targets damaged enemy minions.
    let undamaged = engine.summon_token(FOE, "neutral_17").expect("Machop 2/3");
    let stone_idx = give(&mut engine, "steel_rock_16");
    assert!(engine
        .apply_action(GameAction::PlayCard {
            player: ME,
            hand_index: stone_idx,
            target: Some(TargetRef::Minion(undamaged)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .is_err());
    engine
        .apply_action(GameAction::PlayCard {
            player: ME,
            hand_index: stone_idx,
            target: Some(TargetRef::Minion(foe_tank)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .expect("Stone Edge destroys damaged minion");
    assert_eq!(engine.state.player(FOE).board.len(), 1);

    // 3. Sucker Punch (0 mana) targets undamaged enemy minion only; Moonblast requires >= 5 Attack.
    let moon_idx = give(&mut engine, "fairy_07");
    assert!(engine
        .apply_action(GameAction::PlayCard {
            player: ME,
            hand_index: moon_idx,
            target: Some(TargetRef::Minion(undamaged)),
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .is_err());
    engine.state.player_mut(ME).hand.remove(moon_idx);

    play(&mut engine, "dark_poison_16", Some(TargetRef::Minion(undamaged)));
    assert_eq!(minion(&engine, undamaged).health, 1);

    // 4. Shadow Sneak (1 mana): kills 1-HP minion and draws a card.
    let hand_before = engine.state.player(ME).hand.len();
    play(&mut engine, "ghost_16", Some(TargetRef::Minion(undamaged)));
    assert!(engine.state.player(FOE).board.is_empty());
    assert_eq!(engine.state.player(ME).hand.len(), hand_before + 1);

    // 5. U-turn bounces enemy minion to hand (without triggering Deathrattle), or destroys if hand is full.
    let cubone = engine.summon_token(FOE, "neutral_22").expect("Cubone Deathrattle");
    let foe_hand_before = engine.state.player(FOE).hand.len();
    play(&mut engine, "dark_poison_17", Some(TargetRef::Minion(cubone)));
    assert!(engine.state.player(FOE).board.is_empty());
    assert_eq!(engine.state.player(FOE).hand.len(), foe_hand_before + 1);
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::MinionReturnedToHand { card_id, .. } if card_id == "neutral_22")));

    // 6. Iron Head equips 2/2 fallback when unarmed, then buffs +1/+1 when armed.
    engine.state.player_mut(ME).mana = 10;
    assert!(engine.state.player(ME).hero.weapon.is_none());
    play(&mut engine, "steel_rock_17", None);
    let w = engine.state.player(ME).hero.weapon.as_ref().expect("fallback weapon equipped");
    assert_eq!((w.attack, w.durability), (2, 2));
    play(&mut engine, "steel_rock_17", None);
    let w2 = engine.state.player(ME).hero.weapon.as_ref().expect("weapon buffed");
    assert_eq!((w2.attack, w2.durability), (3, 3));

    // 7. Evolution Stone evolves evolvable minion (preserving attacks_this_turn) and buffs+draws on non-evolvable.
    engine.state.player_mut(ME).mana = 10;
    let squirtle = engine.summon_token(ME, "water_01").expect("Squirtle");
    minion_mut(&mut engine, squirtle).attacks_this_turn = 1;
    play(&mut engine, "neutral_84", Some(TargetRef::Minion(squirtle)));
    assert_eq!(minion(&engine, squirtle).card_id, "water_02");
    assert_eq!(
        minion(&engine, squirtle).attacks_this_turn,
        1,
        "spell evolution must not grant a second attack on the same turn"
    );

    let lapras = engine.summon_token(ME, "water_09").expect("Lapras (non-evolvable)");
    let lapras_atk = minion(&engine, lapras).attack;
    let hand_before_fallback = engine.state.player(ME).hand.len();
    play(&mut engine, "neutral_84", Some(TargetRef::Minion(lapras)));
    assert_eq!(minion(&engine, lapras).attack, lapras_atk + 3);
    assert_eq!(engine.state.player(ME).hand.len(), hand_before_fallback + 1);

    // 8. Perish Song destroys all minions regardless of Divine Shield.
    engine.state.player_mut(ME).mana = 10;
    let registeel = engine.summon_token(FOE, "steel_rock_14").expect("Registeel DS");
    assert!(minion(&engine, registeel).divine_shield);
    play(&mut engine, "ghost_18", None);
    assert!(engine.state.player(ME).board.is_empty());
    assert!(engine.state.player(FOE).board.is_empty());

    // 9. U-turn into a full 10-card enemy hand destroys the minion (Hearthstone Vanish/Sap rule).
    engine.state.player_mut(ME).mana = 10;
    while engine.state.player(FOE).hand.len() < 10 {
        let eid = engine.state.alloc_entity_id();
        engine.state.player_mut(FOE).hand.push(CardInstance {
            entity_id: eid,
            card_id: "neutral_01".to_string(),
            finish: CardFinish::Normal,
            cost: 1,
            owner: FOE,
        });
    }
    let doomed = engine.summon_token(FOE, "neutral_18").expect("Machoke");
    play(&mut engine, "dark_poison_17", Some(TargetRef::Minion(doomed)));
    assert!(engine.state.player(FOE).board.is_empty());
    assert_eq!(engine.state.player(FOE).hand.len(), 10);
    assert!(engine
        .state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::MinionDied { entity_id, .. } if *entity_id == doomed)));
}

#[test]
fn fire_spin_only_triggers_on_hero_attack_and_thunder_wave_paralyzes_played_minion() {
    let mut engine = my_turn();
    play(&mut engine, "fire_07", None); // Fire Spin (ExplosiveTrap 2)
    play(&mut engine, "electric_17", None); // Thunder Wave (OnEnemyPlayMinion)
    let my_minion = engine.summon_token(ME, "neutral_18").expect("Machoke 5/6");

    engine.apply_action(GameAction::EndTurn { player: ME }).unwrap();
    engine.state.player_mut(FOE).mana = 10;

    // FOE plays a minion -> Thunder Wave deals 1 damage and Paralyzes it.
    let foe_hand_idx = {
        let eid = engine.state.alloc_entity_id();
        let hand = &mut engine.state.player_mut(FOE).hand;
        hand.push(CardInstance {
            entity_id: eid,
            card_id: "neutral_18".to_string(),
            finish: CardFinish::Normal,
            cost: 4,
            owner: FOE,
        });
        hand.len() - 1
    };
    engine
        .apply_action(GameAction::PlayCard {
            player: FOE,
            hand_index: foe_hand_idx,
            target: None,
            position: None,
            choose_one_index: None,
            apply_type_effectiveness: false,
        })
        .unwrap();
    let played_minion = &engine.state.player(FOE).board[0];
    assert_eq!(played_minion.health, 5, "Thunder Wave deals 1 damage to played minion");
    assert!(played_minion.is_paralyzed(), "Thunder Wave paralyzes played minion");

    // FOE summons a Charge minion and trades into ME's minion -> Fire Spin MUST NOT trigger!
    let charger = engine.summon_token(FOE, "fire_05").expect("Ponyta 4/2 Charge");
    engine
        .apply_action(GameAction::Attack {
            player: FOE,
            attacker: TargetRef::Minion(charger),
            defender: TargetRef::Minion(my_minion),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert_eq!(
        engine.state.player(ME).secrets.len(),
        1,
        "Fire Spin must stay hidden on minion-to-minion trades"
    );

    // FOE summons another Charge minion and attacks ME's hero -> Fire Spin triggers for 2 damage, killing 2-HP Ponyta!
    let face_charger = engine.summon_token(FOE, "fire_05").expect("Ponyta 4/2 Charge");
    let my_hp_before = engine.state.player(ME).hero.hp;
    engine
        .apply_action(GameAction::Attack {
            player: FOE,
            attacker: TargetRef::Minion(face_charger),
            defender: TargetRef::Hero(ME),
            apply_type_effectiveness: false,
        })
        .unwrap();
    assert!(engine.state.player(ME).secrets.is_empty());
    assert_eq!(
        engine.state.player(ME).hero.hp,
        my_hp_before,
        "2-HP attacker dies to Fire Spin before landing hit"
    );
}
