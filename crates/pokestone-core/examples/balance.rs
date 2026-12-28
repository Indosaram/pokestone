//! Plays AI-vs-AI matches with random legal decks and prints win rates.
//!
//! `cargo run --release -p pokestone-core --example balance -- [matches per pairing] [first seed]`

use std::collections::HashMap;
use std::thread;

use pokestone_core::ai::choose_action;
use pokestone_core::cards::hero_powers::all_hero_classes;
use pokestone_core::{
    CardDatabase, CardDef, CardFinish, GameEngine, GamePhase, HeroClass, PlayerId, DECK_SIZE,
};
use rand::{seq::SliceRandom, SeedableRng};
use rand_chacha::ChaCha8Rng;

const CLASS_CARDS: usize = 18;
const MAX_ACTIONS: usize = 4000;

type Deck = Vec<(String, CardFinish)>;

struct Outcome {
    classes: [HeroClass; 2],
    decks: [Deck; 2],
    winner: Option<PlayerId>,
    first: PlayerId,
    turns: u32,
}

/// 18 random class cards and 12 random Neutral cards, within the copy limits.
fn random_deck(class: HeroClass, rng: &mut ChaCha8Rng) -> Deck {
    let db = CardDatabase::standard_core();
    let mut deck = Deck::new();
    for (pool, count) in [
        (db.class_cards(class), CLASS_CARDS),
        (db.neutral_cards(), DECK_SIZE - CLASS_CARDS),
    ] {
        let mut copies: Vec<&str> = pool
            .iter()
            .flat_map(|c| vec![c.def.id.as_str(); c.def.rarity.max_copies_in_deck()])
            .collect();
        copies.shuffle(rng);
        deck.extend(copies[..count].iter().map(|id| (id.to_string(), CardFinish::Normal)));
    }
    deck
}

fn play(seed: u64, classes: [HeroClass; 2], defs: &[CardDef]) -> Outcome {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let decks = classes.map(|class| random_deck(class, &mut rng));
    let mut engine = GameEngine::new_match(
        seed,
        classes[0],
        classes[1],
        decks[0].clone(),
        decks[1].clone(),
        defs.to_vec(),
    )
    .expect("legal decks start a match");
    let first = engine.state.active_player;
    for player in [PlayerId::P1, PlayerId::P2] {
        let mulligan = choose_action(&engine, player);
        engine.apply_action(mulligan).expect("legal mulligan");
    }
    for _ in 0..MAX_ACTIONS {
        if matches!(engine.state.phase, GamePhase::GameOver { .. }) {
            break;
        }
        let action = choose_action(&engine, engine.state.active_player);
        engine.apply_action(action).expect("legal AI action");
    }
    let winner = match engine.state.phase {
        GamePhase::GameOver { winner } => winner,
        _ => None,
    };
    Outcome { classes, decks, winner, first, turns: engine.state.turn_number as u32 }
}

fn percent(wins: u32, games: u32) -> f64 {
    100.0 * f64::from(wins) / f64::from(games.max(1))
}

fn main() {
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().expect("a number"));
    let per_pairing = args.next().unwrap_or(200);
    let first_seed = args.next().unwrap_or(1);
    let classes: Vec<HeroClass> = all_hero_classes().into_iter().map(|m| m.class).collect();
    let defs: Vec<CardDef> =
        CardDatabase::standard_core().all_cards().iter().map(|c| c.def.clone()).collect();

    let mut jobs = Vec::new();
    for (i, &a) in classes.iter().enumerate() {
        for &b in &classes[i + 1..] {
            for _ in 0..per_pairing {
                jobs.push((first_seed + jobs.len() as u64, [a, b]));
            }
        }
    }

    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let outcomes: Vec<Outcome> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let (jobs, defs) = (&jobs, &defs);
                scope.spawn(move || {
                    jobs.iter()
                        .skip(w)
                        .step_by(workers)
                        .map(|&(seed, pair)| play(seed, pair, defs))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("worker finishes")).collect()
    });

    let mut pairings: HashMap<(HeroClass, HeroClass), (u32, u32)> = HashMap::new();
    let mut cards: HashMap<&str, (u32, u32)> = HashMap::new();
    let (mut first_wins, mut decided, mut turns) = (0, 0, 0);
    for outcome in &outcomes {
        turns += outcome.turns;
        let Some(winner) = outcome.winner else { continue };
        decided += 1;
        first_wins += u32::from(winner == outcome.first);
        for (seat, player) in [PlayerId::P1, PlayerId::P2].into_iter().enumerate() {
            let won = u32::from(winner == player);
            let pairing = pairings.entry((outcome.classes[seat], outcome.classes[1 - seat])).or_default();
            pairing.0 += won;
            pairing.1 += 1;
            for (id, _) in &outcome.decks[seat] {
                let card = cards.entry(id).or_default();
                card.0 += won;
                card.1 += 1;
            }
        }
    }

    println!(
        "matches {} | draws or unfinished {} | first player wins {:.1}% | average turns {:.1}",
        outcomes.len(),
        outcomes.len() as u32 - decided,
        percent(first_wins, decided),
        f64::from(turns) / outcomes.len() as f64
    );
    print!("{:<11} {:>6}", "class", "total");
    for class in &classes {
        print!(" {:>10}", format!("{class:?}"));
    }
    println!();
    for &class in &classes {
        let row: Vec<(u32, u32)> =
            classes.iter().map(|&foe| pairings.get(&(class, foe)).copied().unwrap_or_default()).collect();
        let (wins, games) = row.iter().fold((0, 0), |sum, r| (sum.0 + r.0, sum.1 + r.1));
        print!("{:<11} {:>5.1}%", format!("{class:?}"), percent(wins, games));
        for (wins, games) in row {
            if games == 0 {
                print!(" {:>10}", "-");
            } else {
                print!(" {:>9.1}%", percent(wins, games));
            }
        }
        println!();
    }

    // Against its own class average, so a card is not judged by the class it belongs to.
    let class_rate = |class: HeroClass| {
        let (wins, games) = pairings
            .iter()
            .filter(|((c, _), _)| *c == class)
            .fold((0, 0), |sum, (_, r)| (sum.0 + r.0, sum.1 + r.1));
        percent(wins, games)
    };
    let mut lift: Vec<(f64, &CardDef, u32)> = defs
        .iter()
        .filter_map(|def| {
            let &(wins, games) = cards.get(def.id.as_str())?;
            Some((percent(wins, games) - def.class.map_or(50.0, class_rate), def, games))
        })
        .collect();
    lift.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("\ncard win rate against its class average (points)");
    for (points, def, games) in lift {
        println!("{points:>+6.1} {:<15} {:<14} cost {:>2} copies played {games}", def.id, def.name, def.cost);
    }
}
