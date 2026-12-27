//! Collection-aware 30-card Hearthstone-rules deck validator.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::CardDatabase;
use crate::types::{CardFinish, HeroClass};

/// Exact number of cards required in a constructed Pokestone deck.
pub const DECK_SIZE: usize = 30;

/// A single slot in a player's deck list, carrying both card identity and finish.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeckEntry {
    pub card_id: String,
    pub finish: CardFinish,
}

impl DeckEntry {
    pub fn new(card_id: impl Into<String>, finish: CardFinish) -> Self {
        Self {
            card_id: card_id.into(),
            finish,
        }
    }

    pub fn normal(card_id: impl Into<String>) -> Self {
        Self::new(card_id, CardFinish::Normal)
    }

    pub fn golden(card_id: impl Into<String>) -> Self {
        Self::new(card_id, CardFinish::Golden)
    }
}

/// Player's owned inventory keyed by `(card_id, CardFinish) -> owned_count`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedCollection {
    counts: HashMap<(String, CardFinish), usize>,
}

impl OwnedCollection {
    /// Creates an empty collection.
    pub fn new() -> Self {
        Self {
            counts: HashMap::new(),
        }
    }

    /// Creates a collection from an explicit `(card_id, finish) -> count` map.
    pub fn from_map(counts: HashMap<(String, CardFinish), usize>) -> Self {
        Self { counts }
    }

    /// Adds `count` copies of `(card_id, finish)` to the collection.
    pub fn add(&mut self, card_id: impl Into<String>, finish: CardFinish, count: usize) {
        *self.counts.entry((card_id.into(), finish)).or_insert(0) += count;
    }

    /// Sets the exact owned count for `(card_id, finish)`.
    pub fn set(&mut self, card_id: impl Into<String>, finish: CardFinish, count: usize) {
        if count == 0 {
            self.counts.remove(&(card_id.into(), finish));
        } else {
            self.counts.insert((card_id.into(), finish), count);
        }
    }

    /// Returns the number of owned copies for a specific `(card_id, finish)`.
    pub fn count(&self, card_id: &str, finish: CardFinish) -> usize {
        self.counts
            .get(&(card_id.to_string(), finish))
            .copied()
            .unwrap_or(0)
    }

    /// Returns total owned copies of `card_id` across both Normal and Golden finishes.
    pub fn total_owned(&self, card_id: &str) -> usize {
        self.count(card_id, CardFinish::Normal) + self.count(card_id, CardFinish::Golden)
    }

    /// Builds a complete playset collection (2 of each non-Legendary, 1 of each Legendary)
    /// in the requested finish.
    pub fn complete_playset(finish: CardFinish) -> Self {
        let mut collection = Self::new();
        for card in CardDatabase::standard_core().collectible_cards() {
            collection.set(
                card.def.id.clone(),
                finish,
                card.def.rarity.max_copies_in_deck(),
            );
        }
        collection
    }
}

/// Validation errors returned by [`validate_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum DeckError {
    #[error("wrong deck size: expected {expected}, got {actual}")]
    WrongDeckSize { expected: usize, actual: usize },

    #[error("unknown card id: {card_id}")]
    UnknownCard { card_id: String },

    #[error("non-collectible card cannot be placed in a deck: {card_id}")]
    NonCollectibleCard { card_id: String },

    #[error("cross-class card {card_id}: belongs to {card_class:?}, deck class is {deck_class:?}")]
    CrossClassCard {
        card_id: String,
        card_class: HeroClass,
        deck_class: HeroClass,
    },

    #[error("copy limit exceeded for {card_id}: max {max_allowed}, got {actual}")]
    CopyLimitExceeded {
        card_id: String,
        max_allowed: usize,
        actual: usize,
    },

    #[error("card {card_id} is not owned in collection")]
    UnownedCard { card_id: String },

    #[error("insufficient owned copies of {card_id} ({finish:?}): needed {needed}, owned {owned}")]
    UnownedCardFinish {
        card_id: String,
        finish: CardFinish,
        needed: usize,
        owned: usize,
    },
}

/// Validates a constructed deck against Hearthstone + Pokestone rules and owned collection inventory:
/// - Exact 30 cards
/// - All cards exist and are collectible
/// - Only cards belonging to `hero_class` or Neutral
/// - Combined Normal + Golden copies <= 2 for Common/Rare/Epic and <= 1 for Legendary
/// - Owned inventory satisfies the exact requested count per `(card_id, finish)`
pub fn validate_deck(
    hero_class: HeroClass,
    deck_entries: &[DeckEntry],
    owned_collection: &OwnedCollection,
) -> Result<(), DeckError> {
    if deck_entries.len() != DECK_SIZE {
        return Err(DeckError::WrongDeckSize {
            expected: DECK_SIZE,
            actual: deck_entries.len(),
        });
    }

    let db = CardDatabase::standard_core();
    let mut combined_counts: HashMap<&str, usize> = HashMap::new();
    let mut finish_counts: HashMap<(&str, CardFinish), usize> = HashMap::new();

    // Pass 1: existence, collectibility, class eligibility, and copy counts.
    for entry in deck_entries {
        let card = db.get(&entry.card_id).ok_or_else(|| DeckError::UnknownCard {
            card_id: entry.card_id.clone(),
        })?;

        if !card.def.collectible {
            return Err(DeckError::NonCollectibleCard {
                card_id: entry.card_id.clone(),
            });
        }

        if let Some(card_class) = card.def.class {
            if card_class != hero_class {
                return Err(DeckError::CrossClassCard {
                    card_id: entry.card_id.clone(),
                    card_class,
                    deck_class: hero_class,
                });
            }
        }

        *combined_counts.entry(card.def.id.as_str()).or_insert(0) += 1;
        *finish_counts
            .entry((card.def.id.as_str(), entry.finish))
            .or_insert(0) += 1;
    }

    // Pass 2: combined Normal + Golden copy limits (deterministic order by deck_entries).
    for entry in deck_entries {
        let card = db.get(&entry.card_id).expect("verified in pass 1");
        let actual = combined_counts[card.def.id.as_str()];
        let max_allowed = card.def.rarity.max_copies_in_deck();
        if actual > max_allowed {
            return Err(DeckError::CopyLimitExceeded {
                card_id: entry.card_id.clone(),
                max_allowed,
                actual,
            });
        }
    }

    // Pass 3: collection ownership per (card_id, finish).
    for entry in deck_entries {
        let card_id = entry.card_id.as_str();
        if owned_collection.total_owned(card_id) == 0 {
            return Err(DeckError::UnownedCard {
                card_id: entry.card_id.clone(),
            });
        }
        let needed = finish_counts[&(card_id, entry.finish)];
        let owned = owned_collection.count(card_id, entry.finish);
        if needed > owned {
            return Err(DeckError::UnownedCardFinish {
                card_id: entry.card_id.clone(),
                finish: entry.finish,
                needed,
                owned,
            });
        }
    }

    Ok(())
}
