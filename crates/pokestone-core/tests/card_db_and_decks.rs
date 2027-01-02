//! Comprehensive TDD verification for the 9 Pokemon classes, 2-mana hero powers,
//! 210-card Standard Core DB (Normal/Golden metadata), manifest 1:1 parity,
//! effect execution smoke harness, and collection-aware 30-card deck validator.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use pokestone_core::cards::{
    all_hero_classes, execute_card_effect, execute_hero_power, hero_class_meta, validate_deck,
    CardDatabase, CardEffect, DeckEntry, DeckError, HeroPowerEffect, OwnedCollection, DECK_SIZE,
    HERO_POWER_COST, TOKEN_PICHU_ID, WATER_TOTEM_IDS,
};
use pokestone_core::types::{
    CardFinish, CardInstance, CardKind, GameState, HeroClass, MinionInstance, PlayerId,
    PokemonType, Rarity, TargetRef, WeaponState,
};
use serde_json::Value;

fn load_manifest() -> Value {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web/src/assets/manifest.json");
    let raw = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    serde_json::from_str(&raw).expect("manifest.json must be valid JSON")
}

fn build_valid_30_card_deck(class: HeroClass) -> (Vec<DeckEntry>, OwnedCollection) {
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(DECK_SIZE);
    let mut owned = OwnedCollection::new();

    // Pick 10 non-Legendary class cards (2 copies each = 20 cards)
    let mut added = 0;
    for card in db.class_cards(class) {
        if card.def.rarity != Rarity::Legendary && added < 10 {
            deck.push(DeckEntry::normal(&card.def.id));
            deck.push(DeckEntry::normal(&card.def.id));
            owned.set(&card.def.id, CardFinish::Normal, 2);
            added += 1;
        }
    }
    // Add 1 Legendary class card (1 copy = 21 cards)
    if let Some(leg) = db
        .class_cards(class)
        .into_iter()
        .find(|c| c.def.rarity == Rarity::Legendary)
    {
        deck.push(DeckEntry::normal(&leg.def.id));
        owned.set(&leg.def.id, CardFinish::Normal, 1);
    }

    // Fill remaining 9 slots with Neutral non-Legendaries (4x2 + 1x1)
    let mut neutral_added = 0;
    for card in db.neutral_cards() {
        if deck.len() == DECK_SIZE {
            break;
        }
        if card.def.rarity != Rarity::Legendary {
            let remaining = DECK_SIZE - deck.len();
            let take = remaining.min(2);
            for _ in 0..take {
                deck.push(DeckEntry::normal(&card.def.id));
            }
            owned.set(&card.def.id, CardFinish::Normal, take);
            neutral_added += take;
        }
    }
    assert!(neutral_added > 0);
    assert_eq!(deck.len(), DECK_SIZE);
    (deck, owned)
}

fn load_card_catalog() -> Value {
    let catalog_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web/src/assets/cardCatalog.json");
    let raw = std::fs::read_to_string(&catalog_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", catalog_path.display()));
    serde_json::from_str(&raw).expect("cardCatalog.json must be valid JSON")
}

#[test]
fn database_has_exact_9_classes_162_class_cards_85_neutral_247_collectible() {
    let db = CardDatabase::standard_core();

    // 9 classes
    let classes = all_hero_classes();
    assert_eq!(classes.len(), 9, "must have exactly 9 Pokemon classes");
    for meta in &classes {
        assert_eq!(meta.hero_power.cost, HERO_POWER_COST);
        let class_cards = db.class_cards(meta.class);
        assert_eq!(
            class_cards.len(),
            18,
            "class {:?} must have exactly 18 collectible cards",
            meta.class
        );
    }

    // 85 neutral cards (75 base + 10 type counterplay/manipulation/utility cards)
    let neutrals = db.neutral_cards();
    assert_eq!(neutrals.len(), 85, "must have exactly 85 neutral cards");

    // 247 total collectible cards (162 class + 85 neutral)
    let collectible: Vec<_> = db.collectible_cards().collect();
    assert_eq!(collectible.len(), 247);

    // Non-collectible tokens exist (Pichu, 4 Water Totems, The Coin)
    let tokens: Vec<_> = db.token_cards().collect();
    assert!(tokens.len() >= 6, "expected at least 6 non-collectible tokens");
    assert!(db.get(TOKEN_PICHU_ID).is_some());
    for totem_id in WATER_TOTEM_IDS {
        assert!(db.get(totem_id).is_some(), "missing water totem {totem_id}");
    }
    assert!(db.get("token_the_coin").is_some());

    // Mana curve covers every cost 1..=10
    let costs: HashSet<u8> = collectible.iter().map(|c| c.def.cost).collect();
    for mana in 1..=10 {
        assert!(
            costs.contains(&mana),
            "collectible mana curve must include cost {mana}"
        );
    }

    // All 4 rarities are represented
    let rarities: HashSet<Rarity> = collectible.iter().map(|c| c.def.rarity).collect();
    assert_eq!(rarities.len(), 4);
}

#[test]
fn every_card_and_hero_matches_manifest_json_one_to_one() {
    let manifest = load_manifest();
    let db = CardDatabase::standard_core();

    // 1. Verify all 9 heroes against manifest["heroes"]
    let manifest_heroes = manifest["heroes"]
        .as_array()
        .expect("manifest.heroes array");
    assert_eq!(manifest_heroes.len(), 9);
    let mut hero_by_id: HashMap<&str, &Value> = HashMap::new();
    for h in manifest_heroes {
        hero_by_id.insert(h["heroId"].as_str().unwrap(), h);
    }
    for meta in all_hero_classes() {
        let mh = hero_by_id
            .get(meta.hero_id.as_str())
            .unwrap_or_else(|| panic!("hero {} missing from manifest.json", meta.hero_id));
        assert_eq!(mh["dexId"].as_u64().unwrap() as u16, meta.dex_id);
        assert_eq!(mh["trainerName"].as_str().unwrap(), meta.trainer_name);
        assert_eq!(mh["pokemonName"].as_str().unwrap(), meta.pokemon_name);
        assert_eq!(mh["heroPowerName"].as_str().unwrap(), meta.hero_power.name);
        assert_eq!(
            mh["assets"]["localGlbRegular"].as_str().unwrap(),
            meta.assets.normal_glb
        );
        assert_eq!(
            mh["assets"]["localGlbShiny"].as_str().unwrap(),
            meta.assets.golden_glb
        );
    }

    // 2. Verify all 247 collectible cards match manifest["cards"] 1:1 on cardId, dexId, name, rarity, primaryType, assets
    let manifest_cards = manifest["cards"].as_array().expect("manifest.cards array");
    assert_eq!(manifest_cards.len(), 247);

    let mut manifest_by_card_id: HashMap<&str, &Value> = HashMap::new();
    let mut all_manifest_dex_ids: HashSet<u16> = HashSet::new();
    for mc in manifest_cards {
        let cid = mc["cardId"].as_str().unwrap();
        let dex = mc["dexId"].as_u64().unwrap() as u16;
        manifest_by_card_id.insert(cid, mc);
        if dex > 0 {
            all_manifest_dex_ids.insert(dex);
        }
    }
    if let Some(tokens) = manifest["tokens"].as_array() {
        for mt in tokens {
            let dex = mt["dexId"].as_u64().unwrap() as u16;
            if dex > 0 {
                all_manifest_dex_ids.insert(dex);
            }
        }
    }

    let mut seen_minion_dex_ids: HashSet<u16> = HashSet::new();
    let mut non_minion_count = 0usize;

    for card in db.collectible_cards() {
        let mc = manifest_by_card_id
            .get(card.def.id.as_str())
            .unwrap_or_else(|| panic!("card {} missing from manifest.json", card.def.id));
        let expected_dex = mc["dexId"].as_u64().unwrap() as u16;
        assert_eq!(
            card.def.dex_id, expected_dex,
            "dex_id mismatch for {}",
            card.def.id
        );
        if card.def.kind == CardKind::Minion {
            assert!(
                card.def.dex_id > 0,
                "minion {} must have positive dex_id",
                card.def.id
            );
            assert!(
                seen_minion_dex_ids.insert(card.def.dex_id),
                "duplicate minion dex_id {} on {}",
                card.def.dex_id,
                card.def.id
            );
            assert!(
                card.assets
                    .normal_artwork
                    .starts_with("/assets/sprites/pokemon/other/official-artwork/"),
                "minion {} must reference self-hosted Pokemon artwork",
                card.def.id
            );
        } else {
            non_minion_count += 1;
            assert_eq!(
                card.def.dex_id, 0,
                "non-minion {} ({:?}) must not carry a Pokemon dex_id",
                card.def.id, card.def.kind
            );
            assert!(
                card.assets.normal_glb.is_empty() && card.assets.golden_glb.is_empty(),
                "non-minion {} must not reference Pokemon 3D GLBs",
                card.def.id
            );
            assert_eq!(
                card.assets.normal_artwork,
                format!("/ui/moves/{}.webp", card.def.id),
                "non-minion {} must use painted move artwork",
                card.def.id
            );
            assert!(
                !card.assets.normal_artwork.contains("PokeAPI")
                    && !card.assets.golden_artwork.contains("PokeAPI")
                    && !card.assets.normal_artwork.contains("/assets/sprites/pokemon/")
                    && !card.assets.golden_artwork.contains("/assets/sprites/pokemon/"),
                "non-minion {} must never reference Pokemon species sprites",
                card.def.id
            );
        }
        assert_eq!(
            card.def.name,
            mc["name"].as_str().unwrap(),
            "name mismatch for {}",
            card.def.id
        );
        assert_eq!(
            format!("{:?}", card.def.rarity),
            mc["rarity"].as_str().unwrap(),
            "rarity mismatch for {}",
            card.def.id
        );
        assert_eq!(
            format!("{:?}", card.def.pokemon_type),
            mc["primaryType"].as_str().unwrap(),
            "primaryType mismatch for {}",
            card.def.id
        );
        let expected_class = mc["heroClass"].as_str().unwrap();
        let actual_class = match card.def.class {
            Some(c) => format!("{c:?}"),
            None => "Neutral".to_string(),
        };
        assert_eq!(
            actual_class, expected_class,
            "heroClass mismatch for {}",
            card.def.id
        );

        // Normal & Golden asset metadata matches manifest
        assert_eq!(
            card.assets.normal_glb,
            mc["assets"]["localGlbRegular"].as_str().unwrap()
        );
        assert_eq!(
            card.assets.golden_glb,
            mc["assets"]["localGlbShiny"].as_str().unwrap()
        );
        assert_eq!(
            card.assets.normal_artwork,
            mc["assets"]["officialArtworkRegular"].as_str().unwrap()
        );
        assert_eq!(
            card.assets.golden_artwork,
            mc["assets"]["officialArtworkShiny"].as_str().unwrap()
        );
        assert_eq!(
            card.assets.normal_sprite,
            mc["assets"]["showdownGifRegular"].as_str().unwrap()
        );
        assert_eq!(
            card.assets.golden_sprite,
            mc["assets"]["showdownGifShiny"].as_str().unwrap()
        );
    }

    assert_eq!(seen_minion_dex_ids.len(), 168);
    assert_eq!(non_minion_count, 79);

    // 3. Every Minion card in the entire database (including tokens) has a dex_id present in manifest.json,
    //    and every non-Minion card (spells/secrets/weapons/coin) strictly has dex_id == 0 and no Pokemon assets.
    for card in db.all_cards() {
        if card.def.kind == CardKind::Minion {
            assert!(
                card.def.dex_id > 0 && all_manifest_dex_ids.contains(&card.def.dex_id),
                "minion card {} has dex_id {} which is not in manifest.json",
                card.def.id,
                card.def.dex_id
            );
        } else {
            assert_eq!(
                card.def.dex_id, 0,
                "non-minion card {} must have dex_id == 0",
                card.def.id
            );
            assert!(
                !card.assets.normal_artwork.contains("PokeAPI")
                    && !card.assets.normal_artwork.contains("/assets/sprites/pokemon/"),
                "non-minion card {} must not link to Pokemon species artwork",
                card.def.id
            );
        }
    }
}

#[test]
fn every_collectible_card_matches_card_catalog_json_one_to_one() {
    let catalog = load_card_catalog();
    let entries = catalog.as_array().expect("cardCatalog.json array");
    let db = CardDatabase::standard_core();
    let collectible: Vec<_> = db.collectible_cards().collect();
    assert_eq!(entries.len(), collectible.len());

    let mut by_id: HashMap<&str, &Value> = HashMap::new();
    for item in entries {
        by_id.insert(item["cardId"].as_str().unwrap(), item);
    }

    for card in collectible {
        let item = by_id
            .get(card.def.id.as_str())
            .unwrap_or_else(|| panic!("card {} missing from cardCatalog.json", card.def.id));
        assert_eq!(item["name"].as_str().unwrap(), card.def.name);
        assert_eq!(item["dexId"].as_u64().unwrap() as u16, card.def.dex_id);
        assert_eq!(item["cost"].as_u64().unwrap() as u8, card.def.cost);
        assert_eq!(item["rarity"].as_str().unwrap(), format!("{:?}", card.def.rarity));
        assert_eq!(item["kind"].as_str().unwrap(), format!("{:?}", card.def.kind));
        assert_eq!(
            item["pokemonType"].as_str().unwrap(),
            format!("{:?}", card.def.pokemon_type)
        );
        assert_eq!(item["text"].as_str().unwrap(), card.def.text);
        let expected_class = match card.def.class {
            Some(c) => format!("{c:?}"),
            None => "Neutral".to_string(),
        };
        assert_eq!(item["heroClass"].as_str().unwrap(), expected_class);
    }
}

#[test]
fn all_nine_hero_powers_execute_exact_hearthstone_effects() {
    // Esper: Deal 1 damage to any target
    let mut s = GameState::new(1, HeroClass::Esper, HeroClass::Fire);
    let out = execute_hero_power(&mut s, PlayerId::P1, Some(TargetRef::Hero(PlayerId::P2)), false)
        .expect("Esper hero power");
    assert_eq!(out.damage_dealt, 1);
    assert_eq!(s.player(PlayerId::P2).hero.hp, 29);

    // SteelRock: Gain 2 Armor
    let mut s = GameState::new(2, HeroClass::SteelRock, HeroClass::Fire);
    let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("SteelRock hero power");
    assert_eq!(out.armor_gained, 2);
    assert_eq!(s.player(PlayerId::P1).hero.armor, 2);

    // Fire: Deal 2 damage to enemy hero
    let mut s = GameState::new(3, HeroClass::Fire, HeroClass::Grass);
    let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("Fire hero power");
    assert_eq!(out.damage_dealt, 2);
    assert_eq!(s.player(PlayerId::P2).hero.hp, 28);

    // Electric: Summon 1/1 Pichu token
    let mut s = GameState::new(4, HeroClass::Electric, HeroClass::Water);
    let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("Electric hero power");
    assert_eq!(out.minions_summoned, 1);
    assert_eq!(s.player(PlayerId::P1).board.len(), 1);
    assert_eq!(s.player(PlayerId::P1).board[0].card_id, TOKEN_PICHU_ID);
    assert_eq!(s.player(PlayerId::P1).board[0].attack, 1);
    assert_eq!(s.player(PlayerId::P1).board[0].health, 1);

    // Fairy: Restore 2 Health to any target
    let mut s = GameState::new(5, HeroClass::Fairy, HeroClass::Ghost);
    s.player_mut(PlayerId::P1).hero.hp = 20;
    let out = execute_hero_power(&mut s, PlayerId::P1, Some(TargetRef::Hero(PlayerId::P1)), false)
        .expect("Fairy hero power");
    assert_eq!(out.healing_applied, 2);
    assert_eq!(s.player(PlayerId::P1).hero.hp, 22);

    // DarkPoison: Equip 1/2 Poison Dagger weapon
    let mut s = GameState::new(6, HeroClass::DarkPoison, HeroClass::Esper);
    let out =
        execute_hero_power(&mut s, PlayerId::P1, None, false).expect("DarkPoison hero power");
    assert!(out.weapon_equipped);
    let weapon = s.player(PlayerId::P1).hero.weapon.as_ref().unwrap();
    assert_eq!(weapon.attack, 1);
    assert_eq!(weapon.durability, 2);

    // Water: Summon 4 random non-duplicate Water Totems, 5th fails
    let mut s = GameState::new(7, HeroClass::Water, HeroClass::Fire);
    let mut summoned = HashSet::new();
    for _ in 0..4 {
        let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("Water totem");
        assert_eq!(out.minions_summoned, 1);
    }
    for m in &s.player(PlayerId::P1).board {
        summoned.insert(m.card_id.clone());
    }
    assert_eq!(summoned.len(), 4, "all 4 Water Totems must be non-duplicate");
    assert!(execute_hero_power(&mut s, PlayerId::P1, None, false).is_err());

    // Ghost: Draw a card and take 2 damage
    let mut s = GameState::new(8, HeroClass::Ghost, HeroClass::Fairy);
    let eid = s.alloc_entity_id();
    s.player_mut(PlayerId::P1).deck.push(CardInstance {
        entity_id: eid,
        card_id: "ghost_01".to_string(),
        finish: CardFinish::Normal,
        cost: 1,
        owner: PlayerId::P1,
    });
    let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("Ghost hero power");
    assert_eq!(out.damage_dealt, 2);
    assert_eq!(out.cards_drawn, 1);
    assert_eq!(s.player(PlayerId::P1).hero.hp, 28);
    assert_eq!(s.player(PlayerId::P1).hand.len(), 1);

    // Grass: +1 Attack this turn and +1 Armor
    let mut s = GameState::new(9, HeroClass::Grass, HeroClass::SteelRock);
    let out = execute_hero_power(&mut s, PlayerId::P1, None, false).expect("Grass hero power");
    assert_eq!(out.armor_gained, 1);
    assert_eq!(out.temp_hero_attack_gained, 1);
    assert_eq!(s.player(PlayerId::P1).hero.armor, 1);

    // Verify metadata enum mapping for Grass
    assert_eq!(
        hero_class_meta(HeroClass::Grass).hero_power.effect,
        HeroPowerEffect::GainAttackAndArmor {
            attack: 1,
            armor: 1
        }
    );
}

#[test]
fn smoke_harness_executes_every_card_effect_without_panic() {
    let db = CardDatabase::standard_core();

    for (idx, card) in db.all_cards().iter().enumerate() {
        let mut state = GameState::new(
            1000 + idx as u64,
            card.def.class.unwrap_or(HeroClass::Esper),
            HeroClass::Fire,
        );
        state.player_mut(PlayerId::P1).hero.hp = 20;
        state.player_mut(PlayerId::P1).hero.armor = 3;
        let w_eid = state.alloc_entity_id();
        state.player_mut(PlayerId::P1).hero.weapon = Some(WeaponState {
            entity_id: w_eid,
            card_id: "steel_rock_05".to_string(),
            pokemon_type: PokemonType::Steel,
            attack: 2,
            durability: 2,
            keywords: Vec::new(),
        });
        state.player_mut(PlayerId::P1).mana = 5;
        state.player_mut(PlayerId::P1).max_mana = 5;
        state.player_mut(PlayerId::P1).cards_played_this_turn = 1; // enables Combo branch too

        // Seed P1 deck with 5 cards so DrawCards effects draw cleanly
        for i in 0..5 {
            let eid = state.alloc_entity_id();
            state.player_mut(PlayerId::P1).deck.push(CardInstance {
                entity_id: eid,
                card_id: format!("neutral_0{}", i + 1),
                finish: CardFinish::Normal,
                cost: 1,
                owner: PlayerId::P1,
            });
        }

        // Seed 1 friendly minion and 2 enemy minions (1 undamaged 5/5 + 1 damaged 5/3 of 5/5)
        // so buffs, evolve, undamaged-only, damaged-only, and 5+ Attack effects all have valid targets.
        let f_eid = state.alloc_entity_id();
        let f_seq = state.alloc_summon_seq();
        state.player_mut(PlayerId::P1).board.push(MinionInstance {
            entity_id: f_eid,
            card_id: "neutral_01".to_string(),
            owner: PlayerId::P1,
            finish: CardFinish::Normal,
            pokemon_type: PokemonType::Bug,
            attack: 2,
            health: 2,
            max_health: 4,
            keywords: Vec::new(),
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
            summon_seq: f_seq,
        });

        let e_eid = state.alloc_entity_id();
        let e_seq = state.alloc_summon_seq();
        state.player_mut(PlayerId::P2).board.push(MinionInstance {
            entity_id: e_eid,
            card_id: "neutral_02".to_string(),
            owner: PlayerId::P2,
            finish: CardFinish::Normal,
            pokemon_type: PokemonType::Bug,
            attack: 5,
            health: 5,
            max_health: 5,
            keywords: Vec::new(),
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
            summon_seq: e_seq,
        });

        let e2_eid = state.alloc_entity_id();
        let e2_seq = state.alloc_summon_seq();
        state.player_mut(PlayerId::P2).board.push(MinionInstance {
            entity_id: e2_eid,
            card_id: "neutral_18".to_string(),
            owner: PlayerId::P2,
            finish: CardFinish::Normal,
            pokemon_type: PokemonType::Fighting,
            attack: 5,
            health: 3,
            max_health: 5,
            keywords: Vec::new(),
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
            summon_seq: e2_seq,
        });

        let outcome = execute_card_effect(&mut state, PlayerId::P1, card, None, Some(0))
            .unwrap_or_else(|err| {
                panic!("card {} ({}) effect failed: {err}", card.def.id, card.def.name)
            });

        // Also exercise ChooseOne option 1 when applicable
        if matches!(card.effect, CardEffect::ChooseOne { .. }) {
            execute_card_effect(&mut state, PlayerId::P1, card, None, Some(1))
                .unwrap_or_else(|err| {
                    panic!(
                        "card {} ({}) ChooseOne option 1 failed: {err}",
                        card.def.id, card.def.name
                    )
                });
        }

        // Non-vanilla effects must produce at least one observable state change
        if !matches!(card.effect, CardEffect::Vanilla) {
            let changed = outcome.damage_dealt > 0
                || outcome.healing_applied > 0
                || outcome.armor_gained > 0
                || outcome.cards_drawn > 0
                || outcome.minions_summoned > 0
                || outcome.minions_buffed > 0
                || outcome.minions_destroyed > 0
                || outcome.minions_bounced > 0
                || outcome.minions_debuffed > 0
                || outcome.minions_evolved > 0
                || outcome.minions_silenced > 0
                || outcome.targets_frozen > 0
                || outcome.statuses_applied > 0
                || outcome.weapon_equipped
                || outcome.weapon_buffed
                || outcome.mana_gained > 0
                || outcome.discover_options_created > 0
                || outcome.secret_registered
                || outcome.type_effects_applied > 0;
            assert!(
                changed,
                "card {} ({}) has non-Vanilla effect {:?} but produced zero observable outcome",
                card.def.id, card.def.name, card.effect
            );
        }
    }
}

#[test]
fn deck_validator_accepts_valid_30_card_deck_with_mixed_finishes() {
    let (mut deck, mut owned) = build_valid_30_card_deck(HeroClass::Esper);
    // Replace 1 Normal copy of esper_01 with 1 Golden copy (total 2: 1 Normal + 1 Golden)
    deck[0] = DeckEntry::golden("esper_01");
    owned.set("esper_01", CardFinish::Normal, 1);
    owned.set("esper_01", CardFinish::Golden, 1);

    assert_eq!(validate_deck(HeroClass::Esper, &deck, &owned), Ok(()));
}

#[test]
fn deck_validator_rejects_wrong_size_29_and_31() {
    let (mut deck29, owned) = build_valid_30_card_deck(HeroClass::Fire);
    deck29.pop();
    assert_eq!(
        validate_deck(HeroClass::Fire, &deck29, &owned),
        Err(DeckError::WrongDeckSize {
            expected: 30,
            actual: 29
        })
    );

    let (mut deck31, owned) = build_valid_30_card_deck(HeroClass::Fire);
    deck31.push(DeckEntry::normal("neutral_32"));
    assert_eq!(
        validate_deck(HeroClass::Fire, &deck31, &owned),
        Err(DeckError::WrongDeckSize {
            expected: 30,
            actual: 31
        })
    );
}

#[test]
fn deck_validator_rejects_cross_class_unknown_and_non_collectible_cards() {
    // Cross-class card
    let (mut deck, mut owned) = build_valid_30_card_deck(HeroClass::Water);
    deck[0] = DeckEntry::normal("fire_01");
    owned.set("fire_01", CardFinish::Normal, 2);
    assert_eq!(
        validate_deck(HeroClass::Water, &deck, &owned),
        Err(DeckError::CrossClassCard {
            card_id: "fire_01".to_string(),
            card_class: HeroClass::Fire,
            deck_class: HeroClass::Water,
        })
    );

    // Unknown card
    let (mut deck, owned) = build_valid_30_card_deck(HeroClass::Water);
    deck[0] = DeckEntry::normal("missingno_999");
    assert_eq!(
        validate_deck(HeroClass::Water, &deck, &owned),
        Err(DeckError::UnknownCard {
            card_id: "missingno_999".to_string(),
        })
    );

    // Non-collectible token
    let (mut deck, mut owned) = build_valid_30_card_deck(HeroClass::Electric);
    deck[0] = DeckEntry::normal(TOKEN_PICHU_ID);
    owned.set(TOKEN_PICHU_ID, CardFinish::Normal, 2);
    assert_eq!(
        validate_deck(HeroClass::Electric, &deck, &owned),
        Err(DeckError::NonCollectibleCard {
            card_id: TOKEN_PICHU_ID.to_string(),
        })
    );
}

#[test]
fn deck_validator_rejects_combined_normal_and_golden_copy_limit_exceeded() {
    // 2 Normal + 1 Golden of same non-Legendary (total 3 > 2)
    let (mut deck, mut owned) = build_valid_30_card_deck(HeroClass::Esper);
    // deck[0] and deck[1] are Normal esper_01; replace deck[2] with Golden esper_01
    deck[2] = DeckEntry::golden("esper_01");
    owned.set("esper_01", CardFinish::Normal, 2);
    owned.set("esper_01", CardFinish::Golden, 1);
    assert_eq!(
        validate_deck(HeroClass::Esper, &deck, &owned),
        Err(DeckError::CopyLimitExceeded {
            card_id: "esper_01".to_string(),
            max_allowed: 2,
            actual: 3,
        })
    );

    // 1 Normal + 1 Golden of same Legendary (total 2 > 1)
    let (mut deck, mut owned) = build_valid_30_card_deck(HeroClass::Esper);
    let leg_pos = deck
        .iter()
        .position(|e| e.card_id == "esper_14")
        .expect("Mew legendary in deck");
    let other_pos = if leg_pos == 0 { 1 } else { 0 };
    deck[other_pos] = DeckEntry::golden("esper_14");
    owned.set("esper_14", CardFinish::Normal, 1);
    owned.set("esper_14", CardFinish::Golden, 1);
    assert_eq!(
        validate_deck(HeroClass::Esper, &deck, &owned),
        Err(DeckError::CopyLimitExceeded {
            card_id: "esper_14".to_string(),
            max_allowed: 1,
            actual: 2,
        })
    );
}

#[test]
fn deck_validator_rejects_unowned_card_and_unowned_golden_finish() {
    // Completely unowned card
    let (deck, mut owned) = build_valid_30_card_deck(HeroClass::Ghost);
    let target_id = deck[0].card_id.clone();
    owned.set(&target_id, CardFinish::Normal, 0);
    assert_eq!(
        validate_deck(HeroClass::Ghost, &deck, &owned),
        Err(DeckError::UnownedCard {
            card_id: target_id,
        })
    );

    // Owns Normal copies, but requests an unowned Golden copy
    let (mut deck, owned) = build_valid_30_card_deck(HeroClass::Ghost);
    let target_id = deck[0].card_id.clone();
    deck[0] = DeckEntry::golden(&target_id);
    assert_eq!(
        validate_deck(HeroClass::Ghost, &deck, &owned),
        Err(DeckError::UnownedCardFinish {
            card_id: target_id,
            finish: CardFinish::Golden,
            needed: 1,
            owned: 0,
        })
    );
}
