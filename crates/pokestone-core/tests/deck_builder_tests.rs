use std::collections::HashMap;

use pokestone_core::{
    ai::choose_action, auto_build_deck, validate_deck, AutoBuildError, AutoBuildOptions,
    CardDatabase, CardDef, CardFinish, DeckArchetype, DeckEntry, DeckError, GameEngine, GamePhase,
    HeroClass, OwnedCollection, PlayerId, Rarity, DECK_SIZE,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Reproduces the legacy naive sequential slice algorithm for head-to-head benchmarking.
fn legacy_naive_deck(hero_class: HeroClass, owned: &OwnedCollection) -> Vec<DeckEntry> {
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(DECK_SIZE);
    for card in db
        .class_cards(hero_class)
        .into_iter()
        .chain(db.neutral_cards())
    {
        if deck.len() >= DECK_SIZE {
            break;
        }
        let cap = card.def.rarity.max_copies_in_deck();
        let g = owned.count(&card.def.id, CardFinish::Golden);
        let n = owned.count(&card.def.id, CardFinish::Normal);
        let mut rem = cap.min(DECK_SIZE - deck.len());
        let gt = g.min(rem);
        for _ in 0..gt {
            deck.push(DeckEntry::golden(card.def.id.clone()));
        }
        rem -= gt;
        let nt = n.min(rem);
        for _ in 0..nt {
            deck.push(DeckEntry::normal(card.def.id.clone()));
        }
    }
    deck
}

/// Simulates a realistic mid-progression collection (~45-55 owned usable slots per class,
/// including a mix of Class commons/rares and Neutral commons/rares/epics/legendaries).
fn simulated_progression_collection(hero_class: HeroClass, seed: u64) -> OwnedCollection {
    let db = CardDatabase::standard_core();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut owned = OwnedCollection::new();

    // Give a realistic partial class pool (~12-16 class slots)
    let class_cards = db.class_cards(hero_class);
    for card in &class_cards {
        let chance = match card.def.rarity {
            Rarity::Common => 0.70,
            Rarity::Rare => 0.45,
            Rarity::Epic => 0.25,
            Rarity::Legendary => 0.20,
        };
        for _ in 0..card.def.rarity.max_copies_in_deck() {
            if rng.gen_bool(chance) {
                let finish = if rng.gen_bool(0.05) {
                    CardFinish::Golden
                } else {
                    CardFinish::Normal
                };
                owned.add(card.def.id.clone(), finish, 1);
            }
        }
    }

    // Give a realistic partial neutral pool (many low commons + some rares/epics/legendaries!)
    let neutrals = db.neutral_cards();
    for card in &neutrals {
        let chance = match card.def.rarity {
            Rarity::Common => 0.60,
            Rarity::Rare => 0.35,
            Rarity::Epic => 0.25,
            Rarity::Legendary => 0.25,
        };
        for _ in 0..card.def.rarity.max_copies_in_deck() {
            if rng.gen_bool(chance) {
                let finish = if rng.gen_bool(0.05) {
                    CardFinish::Golden
                } else {
                    CardFinish::Normal
                };
                owned.add(card.def.id.clone(), finish, 1);
            }
        }
    }

    // Guarantee >= 30 usable slots
    for card in class_cards.into_iter().chain(neutrals) {
        let usable: usize = db
            .collectible_cards()
            .filter(|c| c.def.class.is_none() || c.def.class == Some(hero_class))
            .map(|c| owned.total_owned(&c.def.id).min(c.def.rarity.max_copies_in_deck()))
            .sum();
        if usable >= 36 {
            break;
        }
        if owned.total_owned(&card.def.id) < card.def.rarity.max_copies_in_deck() {
            owned.add(card.def.id.clone(), CardFinish::Normal, 1);
        }
    }
    owned
}

#[test]
fn full_collection_builds_legal_balanced_diverse_decks_for_all_9_classes() {
    let owned = OwnedCollection::complete_playset(CardFinish::Normal);
    let db = CardDatabase::standard_core();

    for hero_class in HeroClass::ALL {
        let auto_res = auto_build_deck(hero_class, &owned, &AutoBuildOptions::default())
            .expect("auto build succeeds on full collection");
        assert_eq!(auto_res.cards.len(), DECK_SIZE);
        validate_deck(hero_class, &auto_res.cards, &owned)
            .expect("auto-built deck must pass validate_deck");

        // Must blend both Class AND Neutral cards (legacy algorithm produced 0 Neutrals!).
        assert!(
            auto_res.summary.class_card_count >= 10,
            "{hero_class:?} should preserve class identity (got {})",
            auto_res.summary.class_card_count
        );
        assert!(
            auto_res.summary.neutral_card_count >= 4,
            "{hero_class:?} should include strong neutral cards instead of 30 class-only (got {})",
            auto_res.summary.neutral_card_count
        );

        // Must never jam passive 0-attack Metapod into a full-collection optimal deck!
        assert!(
            !auto_res.cards.iter().any(|c| c.card_id == "neutral_02"),
            "{hero_class:?} should not pick 0/5 Metapod in full collection"
        );

        // Healthy minion count and reasonable mana curve
        assert!(
            auto_res.summary.minion_count >= 14 && auto_res.summary.minion_count <= 25,
            "{hero_class:?} minion count out of healthy range: {}",
            auto_res.summary.minion_count
        );
        assert!(
            auto_res.summary.average_cost >= 2.2 && auto_res.summary.average_cost <= 4.8,
            "{hero_class:?} average cost out of healthy range: {}",
            auto_res.summary.average_cost
        );

        // Compare archetypes: Aggro avg cost < Midrange avg cost < Control avg cost
        let aggro = auto_build_deck(
            hero_class,
            &owned,
            &AutoBuildOptions {
                archetype: DeckArchetype::Aggro,
                ..Default::default()
            },
        )
        .expect("aggro build");
        let mid = auto_build_deck(
            hero_class,
            &owned,
            &AutoBuildOptions {
                archetype: DeckArchetype::Midrange,
                ..Default::default()
            },
        )
        .expect("midrange build");
        let ctrl = auto_build_deck(
            hero_class,
            &owned,
            &AutoBuildOptions {
                archetype: DeckArchetype::Control,
                ..Default::default()
            },
        )
        .expect("control build");

        validate_deck(hero_class, &aggro.cards, &owned).expect("aggro legal");
        validate_deck(hero_class, &mid.cards, &owned).expect("midrange legal");
        validate_deck(hero_class, &ctrl.cards, &owned).expect("control legal");

        assert!(
            aggro.summary.average_cost < mid.summary.average_cost,
            "{hero_class:?}: Aggro ({}) must be faster than Midrange ({})",
            aggro.summary.average_cost,
            mid.summary.average_cost
        );
        assert!(
            mid.summary.average_cost < ctrl.summary.average_cost,
            "{hero_class:?}: Midrange ({}) must be faster than Control ({})",
            mid.summary.average_cost,
            ctrl.summary.average_cost
        );

        // Print concise inspection table when run with --nocapture
        let evo_names: Vec<String> = auto_res
            .summary
            .evolution_pairs
            .iter()
            .map(|p| {
                let b = db.get(&p.base_card_id).unwrap().def.name.as_str();
                let e = db.get(&p.evolved_card_id).unwrap().def.name.as_str();
                format!("{b}->{e}")
            })
            .collect();
        println!(
            "{hero_class:?}: Auto={:?} (score={}, avg={:.1}, M={} S={} W={} Sec={}, cls/neu={}/{}, evos=[{}], tags={:?}) | Aggro={:.1} Mid={:.1} Ctrl={:.1}",
            auto_res.summary.resolved_archetype,
            auto_res.summary.score,
            auto_res.summary.average_cost,
            auto_res.summary.minion_count,
            auto_res.summary.spell_count,
            auto_res.summary.weapon_count,
            auto_res.summary.secret_count,
            auto_res.summary.class_card_count,
            auto_res.summary.neutral_card_count,
            evo_names.join(", "),
            auto_res.summary.synergy_tags,
            aggro.summary.average_cost,
            mid.summary.average_cost,
            ctrl.summary.average_cost,
        );
    }
}

#[test]
fn partial_collection_includes_high_rarity_neutrals_instead_of_neutral_01_spam() {
    let db = CardDatabase::standard_core();
    let mut owned = OwnedCollection::new();

    // Give 10 Fire class slots + ALL 32 neutral commons (neutral_01..32) + top neutral Epics/Legendaries!
    // Legacy algorithm would take 10 Fire cards + neutral_01..neutral_10 (Caterpie, Metapod, Weedle...)
    // and ZERO Epics/Legendaries.
    for card in db.class_cards(HeroClass::Fire).into_iter().take(5) {
        owned.add(card.def.id.clone(), CardFinish::Normal, 2);
    }
    for card in db.neutral_cards() {
        if card.def.rarity == Rarity::Common {
            owned.add(card.def.id.clone(), CardFinish::Normal, 2);
        }
    }
    for id in [
        "neutral_58", // Aerodactyl (Epic Charge)
        "neutral_60", // Scizor (Epic DS Rush)
        "neutral_63", // Garchomp (Epic Rush Battlecry)
        "neutral_64", // Lucario (Epic DS Lifesteal Rush)
        "neutral_72", // Latios (Legendary Charge)
        "neutral_70", // Salamence (Legendary Rush AoE)
        "neutral_75", // Arceus (Legendary)
    ] {
        let cap = db.get(id).unwrap().def.rarity.max_copies_in_deck();
        owned.add(id, CardFinish::Normal, cap);
    }

    let legacy = legacy_naive_deck(HeroClass::Fire, &owned);
    let legacy_high_rarity = legacy
        .iter()
        .filter(|e| {
            matches!(
                db.get(&e.card_id).unwrap().def.rarity,
                Rarity::Epic | Rarity::Legendary
            )
        })
        .count();
    assert_eq!(
        legacy_high_rarity, 0,
        "sanity check: legacy builder completely ignores all Epic/Legendary neutrals"
    );

    let res = auto_build_deck(HeroClass::Fire, &owned, &AutoBuildOptions::default())
        .expect("new builder succeeds");
    validate_deck(HeroClass::Fire, &res.cards, &owned).expect("deck legal");

    let new_high_rarity = res
        .cards
        .iter()
        .filter(|e| {
            matches!(
                db.get(&e.card_id).unwrap().def.rarity,
                Rarity::Epic | Rarity::Legendary
            )
        })
        .count();
    assert!(
        new_high_rarity >= 3,
        "new Auto builder must fill its top-end slots with pulled Epic/Legendary neutrals (got {new_high_rarity})"
    );
    assert!(
        !res.cards.iter().any(|e| e.card_id == "neutral_02"),
        "new builder must not fill with 0/5 Metapod when strong cards are available"
    );

    let mid_res = auto_build_deck(
        HeroClass::Fire,
        &owned,
        &AutoBuildOptions {
            archetype: DeckArchetype::Midrange,
            ..Default::default()
        },
    )
    .expect("midrange build succeeds");
    validate_deck(HeroClass::Fire, &mid_res.cards, &owned).expect("midrange deck legal");
    let mid_high_rarity = mid_res
        .cards
        .iter()
        .filter(|e| {
            matches!(
                db.get(&e.card_id).unwrap().def.rarity,
                Rarity::Epic | Rarity::Legendary
            )
        })
        .count();
    assert!(
        mid_high_rarity >= 5,
        "Midrange build should adopt >= 5 pulled Epic/Legendary neutrals (got {mid_high_rarity})"
    );
}

#[test]
fn locked_cards_are_preserved_verbatim_and_invalid_locked_cards_are_rejected() {
    let mut owned = OwnedCollection::complete_playset(CardFinish::Normal);
    owned.set("esper_14", CardFinish::Golden, 1); // Golden Mew
    owned.set("esper_11", CardFinish::Golden, 1); // Golden Alakazam

    let locked = vec![
        DeckEntry::golden("esper_14"), // Mew
        DeckEntry::golden("esper_11"), // Alakazam
        DeckEntry::normal("esper_01"), // Abra
        DeckEntry::normal("esper_02"), // Kadabra
    ];

    let res = auto_build_deck(
        HeroClass::Esper,
        &owned,
        &AutoBuildOptions {
            archetype: DeckArchetype::Auto,
            locked_cards: locked.clone(),
            prefer_golden: true,
            seed: None,
        },
    )
    .expect("locked auto-fill succeeds");

    validate_deck(HeroClass::Esper, &res.cards, &owned).expect("valid deck");
    for req in &locked {
        assert!(
            res.cards.contains(req),
            "locked card {req:?} must be preserved verbatim"
        );
    }
    // Evolution pairs Abra -> Kadabra -> Alakazam must be detected in summary
    assert!(
        res.summary
            .evolution_pairs
            .iter()
            .any(|p| p.base_card_id == "esper_01" && p.evolved_card_id == "esper_02"),
        "Abra -> Kadabra evolution pair must be reported"
    );
    assert!(
        res.summary
            .evolution_pairs
            .iter()
            .any(|p| p.base_card_id == "esper_02" && p.evolved_card_id == "esper_11"),
        "Kadabra -> Alakazam evolution pair must be reported"
    );

    // Cross-class locked card -> rejected with DeckError::CrossClassCard
    let cross_err = auto_build_deck(
        HeroClass::Esper,
        &owned,
        &AutoBuildOptions {
            locked_cards: vec![DeckEntry::normal("fire_01")],
            ..Default::default()
        },
    );
    assert!(matches!(
        cross_err,
        Err(AutoBuildError::InvalidLockedCards(
            DeckError::CrossClassCard { .. }
        ))
    ));

    // Unowned finish locked card -> rejected with DeckError::UnownedCardFinish
    let finish_err = auto_build_deck(
        HeroClass::Esper,
        &owned,
        &AutoBuildOptions {
            locked_cards: vec![DeckEntry::golden("esper_01")],
            ..Default::default()
        },
    );
    assert!(matches!(
        finish_err,
        Err(AutoBuildError::InvalidLockedCards(
            DeckError::UnownedCardFinish { .. }
        ))
    ));
}

#[test]
fn golden_preference_exact_30_edge_case_and_seed_variations_work() {
    // 1. Exact 30 owned usable cards -> succeeds and uses every single usable card
    let db = CardDatabase::standard_core();
    let mut exact30 = OwnedCollection::new();
    let first15: Vec<&str> = db
        .class_cards(HeroClass::Water)
        .into_iter()
        .filter(|c| c.def.rarity != Rarity::Legendary)
        .take(15)
        .map(|c| c.def.id.as_str())
        .collect();
    for (idx, id) in first15.iter().enumerate() {
        if idx == 0 {
            exact30.set(*id, CardFinish::Golden, 1);
            exact30.set(*id, CardFinish::Normal, 1);
        } else {
            exact30.set(*id, CardFinish::Normal, 2);
        }
    }
    let exact_res = auto_build_deck(HeroClass::Water, &exact30, &AutoBuildOptions::default())
        .expect("exact 30 usable cards must succeed");
    validate_deck(HeroClass::Water, &exact_res.cards, &exact30).expect("legal exact 30");
    assert!(
        exact_res
            .cards
            .iter()
            .any(|e| e.card_id == first15[0] && e.finish == CardFinish::Golden),
        "prefer_golden=true must allocate owned Golden copy"
    );

    // 2. 29 usable cards -> InsufficientCollection
    let mut only29 = exact30.clone();
    only29.set(first15[14], CardFinish::Normal, 1);
    let err = auto_build_deck(HeroClass::Water, &only29, &AutoBuildOptions::default());
    assert!(matches!(
        err,
        Err(AutoBuildError::InsufficientCollection {
            owned_usable: 29,
            required: 30
        })
    ));

    // 3. Deterministic when seed=None; produces distinct legal decks when seed varies
    let full = OwnedCollection::complete_playset(CardFinish::Normal);
    let d1 = auto_build_deck(HeroClass::Water, &full, &AutoBuildOptions::default()).unwrap();
    let d2 = auto_build_deck(HeroClass::Water, &full, &AutoBuildOptions::default()).unwrap();
    assert_eq!(d1.cards, d2.cards, "seed=None must be strictly deterministic");

    let mut distinct_variants = 0usize;
    for s in 1..=6u64 {
        let v = auto_build_deck(
            HeroClass::Water,
            &full,
            &AutoBuildOptions {
                archetype: DeckArchetype::Midrange,
                seed: Some(s),
                ..Default::default()
            },
        )
        .unwrap();
        validate_deck(HeroClass::Water, &v.cards, &full).expect("seeded variant legal");
        if v.cards != d1.cards {
            distinct_variants += 1;
        }
    }
    assert!(
        distinct_variants >= 1,
        "varying seeds should explore at least one distinct legal deck variation"
    );
}

#[test]
fn fuzz_100_random_progression_collections_always_produce_legal_decks() {
    for i in 0..99u64 {
        let hero_class = HeroClass::ALL[(i as usize) % HeroClass::ALL.len()];
        let owned = simulated_progression_collection(hero_class, 9000 + i);
        let res = auto_build_deck(hero_class, &owned, &AutoBuildOptions::default())
            .expect("simulated progression collection has >=36 usable cards");
        validate_deck(hero_class, &res.cards, &owned)
            .expect("every fuzzed collection must yield a 100% legal deck");
    }
}

fn run_ai_match(
    seed: u64,
    p1_class: HeroClass,
    p2_class: HeroClass,
    p1_deck: &[(String, CardFinish)],
    p2_deck: &[(String, CardFinish)],
    defs: &[CardDef],
) -> Option<PlayerId> {
    let mut engine = GameEngine::new_match(
        seed,
        p1_class,
        p2_class,
        p1_deck.to_vec(),
        p2_deck.to_vec(),
        defs.to_vec(),
    )
    .expect("legal decks start match");

    for pid in [PlayerId::P1, PlayerId::P2] {
        let action = choose_action(&engine, pid);
        engine.apply_action(action).expect("legal mulligan");
    }
    for _ in 0..3000 {
        if matches!(engine.state.phase, GamePhase::GameOver { .. }) {
            break;
        }
        let action = choose_action(&engine, engine.state.active_player);
        engine.apply_action(action).expect("legal action");
    }
    match engine.state.phase {
        GamePhase::GameOver { winner } => winner,
        _ => None,
    }
}

#[test]
fn ai_vs_ai_benchmark_new_builder_beats_legacy_naive_builder_on_progression_collections() {
    let defs: Vec<CardDef> = CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|c| c.def.clone())
        .collect();

    let mut new_wins = 0usize;
    let mut legacy_wins = 0usize;
    let mut per_class: HashMap<HeroClass, (usize, usize)> = HashMap::new();

    // Test 2 mirrored matches (P1/P2 swapped to eliminate coin bias) across all 9 classes
    // on realistic progression collections (where legacy spams neutral_01..15!).
    for (ci, &hero_class) in HeroClass::ALL.iter().enumerate() {
        for sample in 0..2u64 {
            let owned = simulated_progression_collection(hero_class, 42_000 + (ci as u64) * 10 + sample);
            let new_deck: Vec<(String, CardFinish)> =
                auto_build_deck(hero_class, &owned, &AutoBuildOptions::default())
                    .unwrap()
                    .cards
                    .into_iter()
                    .map(|e| (e.card_id, e.finish))
                    .collect();
            let old_deck: Vec<(String, CardFinish)> = legacy_naive_deck(hero_class, &owned)
                .into_iter()
                .map(|e| (e.card_id, e.finish))
                .collect();

            // Game A: New as P1 vs Legacy as P2
            let seed_a = 1000 + (ci as u64) * 100 + sample * 2;
            match run_ai_match(seed_a, hero_class, hero_class, &new_deck, &old_deck, &defs) {
                Some(PlayerId::P1) => {
                    new_wins += 1;
                    per_class.entry(hero_class).or_default().0 += 1;
                }
                Some(PlayerId::P2) => {
                    legacy_wins += 1;
                    per_class.entry(hero_class).or_default().1 += 1;
                }
                None => {}
            }

            // Game B: Legacy as P1 vs New as P2
            let seed_b = seed_a + 1;
            match run_ai_match(seed_b, hero_class, hero_class, &old_deck, &new_deck, &defs) {
                Some(PlayerId::P2) => {
                    new_wins += 1;
                    per_class.entry(hero_class).or_default().0 += 1;
                }
                Some(PlayerId::P1) => {
                    legacy_wins += 1;
                    per_class.entry(hero_class).or_default().1 += 1;
                }
                None => {}
            }
        }
    }

    let decided = (new_wins + legacy_wins).max(1);
    let win_rate = 100.0 * (new_wins as f64) / (decided as f64);
    println!(
        "AI-vs-AI Benchmark (Progression Collections, mirror matchups): New={new_wins} vs Legacy={legacy_wins} ({win_rate:.1}% win rate)"
    );
    for hc in HeroClass::ALL {
        let (w, l) = per_class.get(&hc).copied().unwrap_or_default();
        println!("  {hc:?}: New {w} - {l} Legacy");
    }

    assert!(
        new_wins > legacy_wins,
        "new deck builder must outperform legacy sequential builder (got {new_wins} vs {legacy_wins})"
    );
}
