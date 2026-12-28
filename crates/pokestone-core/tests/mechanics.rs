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
