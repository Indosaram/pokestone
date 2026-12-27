//! All 135 collectible class cards (15 per class x 9 Pokemon classes), aligned 1:1 with
//! `apps/web/src/assets/manifest.json`.

use crate::cards::{minion, secret, spell, weapon, CardEffect, CardEntry, SecretTrigger};
use crate::types::{HeroClass, Keyword, PokemonType, Rarity};

pub(crate) fn all_class_cards() -> Vec<CardEntry> {
    let mut cards = Vec::with_capacity(135);
    cards.extend(esper_cards());
    cards.extend(steel_rock_cards());
    cards.extend(fire_cards());
    cards.extend(electric_cards());
    cards.extend(fairy_cards());
    cards.extend(dark_poison_cards());
    cards.extend(water_cards());
    cards.extend(ghost_cards());
    cards.extend(grass_cards());
    cards
}

/// Esper (Mage archetype — Sabrina / Mewtwo): Spell Damage, Freeze, direct damage, Secrets, Discover.
fn esper_cards() -> Vec<CardEntry> {
    use HeroClass::Esper;
    use PokemonType::Psychic;
    use Rarity::*;
    vec![
        minion("esper_01", "Abra", 63, Some(Esper), Psychic, Common, 1, 1, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 1 damage to a target.", CardEffect::DealDamage { amount: 1, freeze: false }),
        minion("esper_02", "Kadabra", 64, Some(Esper), Psychic, Common, 2, 2, 2, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1.", CardEffect::Vanilla),
        spell("esper_03", "Drowzee", 96, Some(Esper), Psychic, Common, 2, &[Keyword::Freeze], 0, "Deal 3 damage and Freeze the target.", CardEffect::DealDamage { amount: 3, freeze: true }),
        minion("esper_04", "Hypno", 97, Some(Esper), Psychic, Common, 4, 3, 5, &[Keyword::Battlecry, Keyword::Freeze], 0, 0, "Battlecry: Freeze an enemy.", CardEffect::FreezeEnemies { all_enemies: false }),
        spell("esper_05", "Natu", 177, Some(Esper), Psychic, Common, 3, &[], 0, "Draw 2 cards.", CardEffect::DrawCards { count: 2, self_damage: 0 }),
        minion("esper_06", "Ralts", 280, Some(Esper), Psychic, Common, 1, 1, 3, &[Keyword::Discover], 0, 0, "Battlecry: Discover an Esper card.", CardEffect::DiscoverCard { class_filter: Some(Esper) }),
        secret("esper_07", "Mr. Mime", 122, Some(Esper), Psychic, Rare, 3, "Secret: When an enemy attacks, gain 6 Armor.", SecretTrigger::OnEnemyAttack, CardEffect::GainArmor { amount: 6 }),
        spell("esper_08", "Xatu", 178, Some(Esper), Psychic, Rare, 4, &[], 0, "Deal 6 damage to a target.", CardEffect::DealDamage { amount: 6, freeze: false }),
        minion("esper_09", "Espeon", 196, Some(Esper), Psychic, Rare, 3, 3, 3, &[Keyword::SpellDamage, Keyword::Battlecry], 1, 0, "Spell Damage +1. Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("esper_10", "Kirlia", 281, Some(Esper), Psychic, Rare, 3, &[Keyword::Freeze], 0, "Freeze all enemies.", CardEffect::FreezeEnemies { all_enemies: true }),
        minion("esper_11", "Alakazam", 65, Some(Esper), Psychic, Epic, 5, 4, 5, &[Keyword::SpellDamage, Keyword::Battlecry], 2, 0, "Spell Damage +2. Battlecry: Deal 2 damage.", CardEffect::DealDamage { amount: 2, freeze: false }),
        spell("esper_12", "Gardevoir", 282, Some(Esper), Psychic, Epic, 7, &[], 0, "Deal 4 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 4, include_hero: false, freeze: false }),
        minion("esper_13", "Reuniclus", 579, Some(Esper), Psychic, Epic, 6, 4, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 4 Armor and draw a card.", CardEffect::Compound(vec![CardEffect::GainArmor { amount: 4 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("esper_14", "Mew", 151, Some(Esper), Psychic, Legendary, 6, 5, 5, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a card and draw a card.", CardEffect::Compound(vec![CardEffect::DiscoverCard { class_filter: None }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("esper_15", "Deoxys", 386, Some(Esper), Psychic, Legendary, 9, 7, 7, &[Keyword::SpellDamage, Keyword::Battlecry], 2, 0, "Spell Damage +2. Battlecry: Deal 4 damage to all enemies.", CardEffect::DealDamageAoe { amount: 4, include_hero: true, freeze: false }),
    ]
}

/// SteelRock (Warrior archetype — Steven / Metagross): Armor, Taunt, Weapons, Rush, Whirlwind AoE.
fn steel_rock_cards() -> Vec<CardEntry> {
    use HeroClass::SteelRock;
    use PokemonType::{Rock, Steel};
    use Rarity::*;
    vec![
        minion("steel_rock_01", "Geodude", 74, Some(SteelRock), Rock, Common, 1, 1, 3, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("steel_rock_02", "Graveler", 75, Some(SteelRock), Rock, Common, 3, 2, 5, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 2 Armor.", CardEffect::GainArmor { amount: 2 }),
        minion("steel_rock_03", "Onix", 95, Some(SteelRock), Rock, Common, 4, 2, 7, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        spell("steel_rock_04", "Aron", 304, Some(SteelRock), Steel, Common, 1, &[], 0, "Deal 1 damage to all minions.", CardEffect::DealDamageAllMinions { amount: 1 }),
        weapon("steel_rock_05", "Lairon", 305, Some(SteelRock), Steel, Common, 3, 3, 2, &[], "Equip a 3/2 Iron Blade."),
        spell("steel_rock_06", "Beldum", 374, Some(SteelRock), Steel, Common, 3, &[], 0, "Gain 5 Armor. Draw a card.", CardEffect::Compound(vec![CardEffect::GainArmor { amount: 5 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("steel_rock_07", "Golem", 76, Some(SteelRock), Rock, Rare, 5, 4, 7, &[Keyword::Taunt, Keyword::Deathrattle], 0, 0, "Taunt. Deathrattle: Deal 1 damage to all minions.", CardEffect::DealDamageAllMinions { amount: 1 }),
        minion("steel_rock_08", "Skarmory", 227, Some(SteelRock), Steel, Rare, 4, 4, 3, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        weapon("steel_rock_09", "Metang", 375, Some(SteelRock), Steel, Rare, 5, 5, 2, &[], "Equip a 5/2 Meteor Hammer."),
        minion("steel_rock_10", "Gigalith", 526, Some(SteelRock), Rock, Rare, 6, 5, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 4 Armor.", CardEffect::GainArmor { amount: 4 }),
        minion("steel_rock_11", "Steelix", 208, Some(SteelRock), Steel, Epic, 7, 5, 9, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 5 Armor.", CardEffect::GainArmor { amount: 5 }),
        spell("steel_rock_12", "Aggron", 306, Some(SteelRock), Steel, Epic, 5, &[], 0, "Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        minion("steel_rock_13", "Tyranitar", 248, Some(SteelRock), Rock, Epic, 8, 7, 8, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 2 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }),
        minion("steel_rock_14", "Registeel", 379, Some(SteelRock), Steel, Legendary, 7, 4, 10, &[Keyword::Taunt, Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Taunt. Divine Shield. Battlecry: Gain 8 Armor.", CardEffect::GainArmor { amount: 8 }),
        minion("steel_rock_15", "Jirachi", 385, Some(SteelRock), Steel, Legendary, 8, 6, 6, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a SteelRock card and gain 6 Armor.", CardEffect::Compound(vec![CardEffect::DiscoverCard { class_filter: Some(SteelRock) }, CardEffect::GainArmor { amount: 6 }])),
    ]
}

/// Fire (Hunter archetype — Red / Charizard): Charge, Rush, Face damage, Secrets, tempo.
fn fire_cards() -> Vec<CardEntry> {
    use HeroClass::Fire;
    use PokemonType::Fire as FireType;
    use Rarity::*;
    vec![
        minion("fire_01", "Charmander", 4, Some(Fire), FireType, Common, 1, 2, 1, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 1 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 1 }),
        minion("fire_02", "Charmeleon", 5, Some(Fire), FireType, Common, 3, 4, 3, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        spell("fire_03", "Vulpix", 37, Some(Fire), FireType, Common, 2, &[], 0, "Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        minion("fire_04", "Growlithe", 58, Some(Fire), FireType, Common, 2, 3, 2, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("fire_05", "Ponyta", 77, Some(Fire), FireType, Common, 3, 3, 2, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        spell("fire_06", "Cyndaquil", 155, Some(Fire), FireType, Common, 3, &[], 0, "Deal 5 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 5 }),
        secret("fire_07", "Ninetales", 38, Some(Fire), FireType, Rare, 2, "Secret: When an enemy attacks, deal 2 damage to all enemies.", SecretTrigger::OnEnemyAttack, CardEffect::DealDamageAoe { amount: 2, include_hero: true, freeze: false }),
        minion("fire_08", "Rapidash", 78, Some(Fire), FireType, Rare, 5, 5, 3, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("fire_09", "Magmar", 126, Some(Fire), FireType, Rare, 4, 4, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 2 damage to a target.", CardEffect::DealDamage { amount: 2, freeze: false }),
        weapon("fire_10", "Flareon", 136, Some(Fire), FireType, Rare, 3, 3, 2, &[], "Equip a 3/2 Flame Fang."),
        minion("fire_11", "Arcanine", 59, Some(Fire), FireType, Epic, 6, 6, 5, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 3 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 3 }),
        spell("fire_12", "Typhlosion", 157, Some(Fire), FireType, Epic, 5, &[], 0, "Deal 3 damage to all enemies.", CardEffect::DealDamageAoe { amount: 3, include_hero: true, freeze: false }),
        minion("fire_13", "Blaziken", 257, Some(Fire), FireType, Epic, 6, 6, 4, &[Keyword::Charge, Keyword::Windfury], 0, 0, "Charge. Windfury.", CardEffect::Vanilla),
        minion("fire_14", "Moltres", 146, Some(Fire), FireType, Legendary, 8, 7, 6, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 4 damage to all enemies.", CardEffect::DealDamageAoe { amount: 4, include_hero: true, freeze: false }),
        minion("fire_15", "Entei", 244, Some(Fire), FireType, Legendary, 9, 8, 8, &[Keyword::Charge, Keyword::Battlecry], 0, 0, "Charge. Battlecry: Deal 3 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 3 }),
    ]
}

/// Electric (Paladin archetype — Surge / Pikachu): Divine Shield, Buffs, Pichu tokens, Weapons, Secrets.
fn electric_cards() -> Vec<CardEntry> {
    use HeroClass::Electric;
    use PokemonType::Electric as ElecType;
    use Rarity::*;
    vec![
        minion("electric_01", "Magnemite", 81, Some(Electric), ElecType, Common, 1, 1, 1, &[Keyword::DivineShield, Keyword::Taunt], 0, 0, "Divine Shield. Taunt.", CardEffect::Vanilla),
        spell("electric_02", "Voltorb", 100, Some(Electric), ElecType, Common, 1, &[], 0, "Give a friendly minion +2/+2.", CardEffect::BuffMinion { attack: 2, health: 2, grant_keyword: None }),
        minion("electric_03", "Mareep", 179, Some(Electric), ElecType, Common, 2, 2, 2, &[Keyword::DivineShield], 0, 0, "Divine Shield.", CardEffect::Vanilla),
        spell("electric_04", "Flaaffy", 180, Some(Electric), ElecType, Common, 3, &[], 0, "Summon three 1/1 Pichu tokens.", CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 3 }),
        minion("electric_05", "Electrike", 309, Some(Electric), ElecType, Common, 2, 3, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Give a friendly minion +1/+1.", CardEffect::BuffMinion { attack: 1, health: 1, grant_keyword: None }),
        minion("electric_06", "Shinx", 403, Some(Electric), ElecType, Common, 3, 3, 3, &[Keyword::DivineShield], 0, 0, "Divine Shield.", CardEffect::Vanilla),
        weapon("electric_07", "Raichu", 26, Some(Electric), ElecType, Rare, 4, 4, 2, &[Keyword::Lifesteal], "Lifesteal. Equip a 4/2 Volt Blade."),
        spell("electric_08", "Magneton", 82, Some(Electric), ElecType, Rare, 4, &[], 0, "Give a friendly minion +4/+4 and Divine Shield.", CardEffect::BuffMinion { attack: 4, health: 4, grant_keyword: Some(Keyword::DivineShield) }),
        secret("electric_09", "Electrode", 101, Some(Electric), ElecType, Rare, 1, "Secret: When an enemy attacks, summon a 1/1 Pichu.", SecretTrigger::OnEnemyAttack, CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 1 }),
        minion("electric_10", "Electabuzz", 125, Some(Electric), ElecType, Rare, 4, 4, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Summon a 1/1 Pichu.", CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 1 }),
        minion("electric_11", "Jolteon", 135, Some(Electric), ElecType, Epic, 5, 4, 4, &[Keyword::Charge, Keyword::DivineShield], 0, 0, "Charge. Divine Shield.", CardEffect::Vanilla),
        spell("electric_12", "Ampharos", 181, Some(Electric), ElecType, Epic, 5, &[], 0, "Give all friendly minions +2/+2.", CardEffect::BuffAllFriendly { attack: 2, health: 2 }),
        minion("electric_13", "Luxray", 405, Some(Electric), ElecType, Epic, 6, 5, 6, &[Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Divine Shield. Battlecry: Give all friendly minions +1/+1.", CardEffect::BuffAllFriendly { attack: 1, health: 1 }),
        minion("electric_14", "Zapdos", 145, Some(Electric), ElecType, Legendary, 8, 6, 6, &[Keyword::DivineShield, Keyword::Taunt, Keyword::Deathrattle], 0, 0, "Divine Shield. Taunt. Deathrattle: Equip a 5/3 Thunder Lance.", CardEffect::EquipWeapon { attack: 5, durability: 3 }),
        minion("electric_15", "Raikou", 243, Some(Electric), ElecType, Legendary, 7, 5, 7, &[Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Divine Shield. Battlecry: Summon two 1/1 Pichus and give all friendly minions +1/+1.", CardEffect::Compound(vec![CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 2 }, CardEffect::BuffAllFriendly { attack: 1, health: 1 }])),
    ]
}

/// Fairy (Priest archetype — Valerie / Sylveon): Healing, Lifesteal, Silence, Health buffs, control.
fn fairy_cards() -> Vec<CardEntry> {
    use HeroClass::Fairy;
    use PokemonType::Fairy as FairyType;
    use Rarity::*;
    vec![
        minion("fairy_01", "Clefairy", 35, Some(Fairy), FairyType, Common, 1, 1, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 2 Health to a target.", CardEffect::RestoreHealth { amount: 2 }),
        spell("fairy_02", "Jigglypuff", 39, Some(Fairy), FairyType, Common, 1, &[], 0, "Give a friendly minion +0/+2. Draw a card.", CardEffect::Compound(vec![CardEffect::BuffMinion { attack: 0, health: 2, grant_keyword: None }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("fairy_03", "Cleffa", 173, Some(Fairy), FairyType, Common, 1, 1, 2, &[Keyword::Lifesteal], 0, 0, "Lifesteal.", CardEffect::Vanilla),
        spell("fairy_04", "Igglybuff", 174, Some(Fairy), FairyType, Common, 2, &[Keyword::Silence], 0, "Silence an enemy minion. Draw a card.", CardEffect::Compound(vec![CardEffect::SilenceTarget, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("fairy_05", "Togepi", 175, Some(Fairy), FairyType, Common, 2, 1, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 3 Health to your hero.", CardEffect::RestoreHealth { amount: 3 }),
        minion("fairy_06", "Snubbull", 209, Some(Fairy), FairyType, Common, 3, 3, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Give a friendly minion +0/+3.", CardEffect::BuffMinion { attack: 0, health: 3, grant_keyword: None }),
        spell("fairy_07", "Clefable", 36, Some(Fairy), FairyType, Rare, 3, &[], 0, "Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        minion("fairy_08", "Wigglytuff", 40, Some(Fairy), FairyType, Rare, 4, 3, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Restore 3 Health to all friendly characters.", CardEffect::RestoreAllFriendly { amount: 3 }),
        minion("fairy_09", "Togetic", 176, Some(Fairy), FairyType, Rare, 4, 3, 5, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("fairy_10", "Granbull", 210, Some(Fairy), FairyType, Rare, 5, &[], 0, "Deal 2 damage to all enemy minions and restore 2 Health to all friendly characters.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }, CardEffect::RestoreAllFriendly { amount: 2 }])),
        minion("fairy_11", "Togekiss", 468, Some(Fairy), FairyType, Epic, 6, 5, 7, &[Keyword::DivineShield, Keyword::Lifesteal], 0, 0, "Divine Shield. Lifesteal.", CardEffect::Vanilla),
        spell("fairy_12", "Florges", 671, Some(Fairy), FairyType, Epic, 6, &[], 0, "Restore 8 Health to all friendly characters.", CardEffect::RestoreAllFriendly { amount: 8 }),
        minion("fairy_13", "Mimikyu", 778, Some(Fairy), FairyType, Epic, 5, 4, 5, &[Keyword::DivineShield, Keyword::Battlecry, Keyword::Silence], 0, 0, "Divine Shield. Battlecry: Silence an enemy minion.", CardEffect::SilenceTarget),
        minion("fairy_14", "Xerneas", 716, Some(Fairy), FairyType, Legendary, 8, 6, 9, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Restore 6 Health to all friendly characters and give them +1/+2.", CardEffect::Compound(vec![CardEffect::RestoreAllFriendly { amount: 6 }, CardEffect::BuffAllFriendly { attack: 1, health: 2 }])),
        minion("fairy_15", "Diancie", 719, Some(Fairy), FairyType, Legendary, 7, 5, 8, &[Keyword::DivineShield, Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Divine Shield. Lifesteal. Battlecry: Discover a Fairy card.", CardEffect::DiscoverCard { class_filter: Some(Fairy) }),
    ]
}

/// DarkPoison (Rogue archetype — Giovanni / Greninja): Combo, Stealth, Poisonous, Weapons, draw.
fn dark_poison_cards() -> Vec<CardEntry> {
    use HeroClass::DarkPoison;
    use PokemonType::{Dark, Poison};
    use Rarity::*;
    vec![
        spell("dark_poison_01", "Ekans", 23, Some(DarkPoison), Poison, Common, 1, &[Keyword::Combo], 0, "Deal 2 damage. Combo: Deal 2 more damage.", CardEffect::Combo { base: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }), bonus: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }) }),
        minion("dark_poison_02", "Zubat", 41, Some(DarkPoison), Poison, Common, 1, 2, 1, &[Keyword::Stealth], 0, 0, "Stealth.", CardEffect::Vanilla),
        minion("dark_poison_03", "Grimer", 88, Some(DarkPoison), Poison, Common, 2, 1, 3, &[Keyword::Poisonous], 0, 0, "Poisonous.", CardEffect::Vanilla),
        spell("dark_poison_04", "Koffing", 109, Some(DarkPoison), Poison, Common, 2, &[], 0, "Deal 1 damage to all enemy minions. Draw a card.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 1, include_hero: false, freeze: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("dark_poison_05", "Murkrow", 198, Some(DarkPoison), Dark, Common, 2, 3, 2, &[Keyword::Stealth], 0, 0, "Stealth.", CardEffect::Vanilla),
        minion("dark_poison_06", "Sneasel", 215, Some(DarkPoison), Dark, Common, 3, 3, 3, &[Keyword::Combo], 0, 0, "Combo: Deal 2 damage.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }) }),
        minion("dark_poison_07", "Arbok", 24, Some(DarkPoison), Poison, Rare, 4, 3, 4, &[Keyword::Poisonous, Keyword::Rush], 0, 0, "Poisonous. Rush.", CardEffect::Vanilla),
        minion("dark_poison_08", "Muk", 89, Some(DarkPoison), Poison, Rare, 5, 4, 6, &[Keyword::Poisonous, Keyword::Taunt], 0, 0, "Poisonous. Taunt.", CardEffect::Vanilla),
        spell("dark_poison_09", "Weezing", 110, Some(DarkPoison), Poison, Rare, 4, &[], 0, "Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        weapon("dark_poison_10", "Umbreon", 197, Some(DarkPoison), Dark, Rare, 4, 3, 4, &[], "Equip a 3/4 Night Blade."),
        minion("dark_poison_11", "Crobat", 169, Some(DarkPoison), Poison, Epic, 5, 5, 4, &[Keyword::Stealth, Keyword::Combo], 0, 0, "Stealth. Combo: Draw 2 cards.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::DrawCards { count: 2, self_damage: 0 }) }),
        minion("dark_poison_12", "Absol", 359, Some(DarkPoison), Dark, Epic, 4, 5, 3, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: Deal 2 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 2 }),
        minion("dark_poison_13", "Weavile", 461, Some(DarkPoison), Dark, Epic, 6, 5, 4, &[Keyword::Rush, Keyword::Combo], 0, 0, "Rush. Combo: Destroy a target enemy minion.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::DestroyTargetMinion) }),
        minion("dark_poison_14", "Darkrai", 491, Some(DarkPoison), Dark, Legendary, 7, 6, 6, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: Deal 3 damage to all enemy minions and Freeze them.", CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: true }),
        minion("dark_poison_15", "Yveltal", 717, Some(DarkPoison), Dark, Legendary, 8, 7, 6, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Destroy a target enemy minion and draw a card.", CardEffect::Compound(vec![CardEffect::DestroyTargetMinion, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
    ]
}

/// Water (Shaman archetype — Misty / Gyarados): Overload, Windfury, Spell Damage, Totem synergy, AoE.
fn water_cards() -> Vec<CardEntry> {
    use HeroClass::Water;
    use PokemonType::Water as WaterType;
    use Rarity::*;
    vec![
        spell("water_01", "Squirtle", 7, Some(Water), WaterType, Common, 1, &[Keyword::Overload], 1, "Deal 3 damage. Overload: (1).", CardEffect::DealDamage { amount: 3, freeze: false }),
        minion("water_02", "Wartortle", 8, Some(Water), WaterType, Common, 3, 3, 4, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("water_03", "Psyduck", 54, Some(Water), WaterType, Common, 2, 2, 2, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1.", CardEffect::Vanilla),
        minion("water_04", "Staryu", 120, Some(Water), WaterType, Common, 2, 2, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Summon a 0/2 Poliwag Totem.", CardEffect::SummonToken { token_card_id: "token_water_totem_healing".to_string(), count: 1 }),
        minion("water_05", "Magikarp", 129, Some(Water), WaterType, Common, 1, 1, 2, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("water_06", "Totodile", 158, Some(Water), WaterType, Common, 2, 3, 3, &[Keyword::Overload], 0, 1, "Overload: (1).", CardEffect::Vanilla),
        spell("water_07", "Golduck", 55, Some(Water), WaterType, Rare, 3, &[Keyword::Overload], 2, "Deal 3 damage to all enemy minions. Overload: (2).", CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: false }),
        minion("water_08", "Starmie", 121, Some(Water), WaterType, Rare, 4, 3, 4, &[Keyword::Windfury, Keyword::SpellDamage], 1, 0, "Windfury. Spell Damage +1.", CardEffect::Vanilla),
        minion("water_09", "Lapras", 131, Some(Water), WaterType, Rare, 5, 4, 6, &[Keyword::Taunt, Keyword::Freeze, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Freeze an enemy.", CardEffect::FreezeEnemies { all_enemies: false }),
        spell("water_10", "Vaporeon", 134, Some(Water), WaterType, Rare, 3, &[], 0, "Restore 6 Health to a target.", CardEffect::RestoreHealth { amount: 6 }),
        minion("water_11", "Blastoise", 9, Some(Water), WaterType, Epic, 6, 6, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        weapon("water_12", "Feraligatr", 160, Some(Water), WaterType, Epic, 5, 2, 6, &[Keyword::Windfury], "Windfury. Equip a 2/6 Hydro Hammer."),
        minion("water_13", "Milotic", 350, Some(Water), WaterType, Epic, 6, 4, 8, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 5 Health to all friendly characters.", CardEffect::RestoreAllFriendly { amount: 5 }),
        minion("water_14", "Suicune", 245, Some(Water), WaterType, Legendary, 8, 5, 7, &[Keyword::Charge, Keyword::Windfury, Keyword::DivineShield, Keyword::Taunt], 0, 0, "Charge. Windfury. Divine Shield. Taunt.", CardEffect::Vanilla),
        minion("water_15", "Kyogre", 382, Some(Water), WaterType, Legendary, 10, 8, 9, &[Keyword::Battlecry, Keyword::Overload], 0, 2, "Battlecry: Deal 4 damage to all enemies and summon a Horsea Totem. Overload: (2).", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 4, include_hero: true, freeze: false }, CardEffect::SummonToken { token_card_id: "token_water_totem_spell".to_string(), count: 1 }])),
    ]
}

/// Ghost (Warlock archetype — Agatha / Gengar): Self-damage draw, Lifesteal, Deathrattle, board clears.
fn ghost_cards() -> Vec<CardEntry> {
    use HeroClass::Ghost;
    use PokemonType::Ghost as GhostType;
    use Rarity::*;
    vec![
        minion("ghost_01", "Gastly", 92, Some(Ghost), GhostType, Common, 1, 3, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 2 damage to your hero.", CardEffect::DrawCards { count: 0, self_damage: 2 }),
        minion("ghost_02", "Haunter", 93, Some(Ghost), GhostType, Common, 3, 4, 3, &[Keyword::Stealth], 0, 0, "Stealth.", CardEffect::Vanilla),
        spell("ghost_03", "Misdreavus", 200, Some(Ghost), GhostType, Common, 2, &[], 0, "Deal 2 damage to a target and restore 2 Health to your hero.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 2, freeze: false }, CardEffect::RestoreHealth { amount: 2 }])),
        minion("ghost_04", "Shuppet", 353, Some(Ghost), GhostType, Common, 2, 2, 2, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("ghost_05", "Duskull", 355, Some(Ghost), GhostType, Common, 1, 1, 3, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        spell("ghost_06", "Litwick", 607, Some(Ghost), GhostType, Common, 4, &[], 0, "Deal 3 damage to all minions.", CardEffect::DealDamageAllMinions { amount: 3 }),
        minion("ghost_07", "Banette", 354, Some(Ghost), GhostType, Rare, 4, 4, 4, &[Keyword::Lifesteal], 0, 0, "Lifesteal.", CardEffect::Vanilla),
        minion("ghost_08", "Dusclops", 356, Some(Ghost), GhostType, Rare, 5, 4, 6, &[Keyword::Taunt, Keyword::Lifesteal], 0, 0, "Taunt. Lifesteal.", CardEffect::Vanilla),
        minion("ghost_09", "Drifblim", 426, Some(Ghost), GhostType, Rare, 4, 3, 5, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Deal 2 damage to all enemies.", CardEffect::DealDamageAoe { amount: 2, include_hero: true, freeze: false }),
        spell("ghost_10", "Lampent", 608, Some(Ghost), GhostType, Rare, 3, &[], 0, "Draw 2 cards and take 2 damage.", CardEffect::DrawCards { count: 2, self_damage: 2 }),
        spell("ghost_11", "Mismagius", 429, Some(Ghost), GhostType, Epic, 6, &[], 0, "Destroy a target enemy minion and restore 3 Health to your hero.", CardEffect::Compound(vec![CardEffect::DestroyTargetMinion, CardEffect::RestoreHealth { amount: 3 }])),
        minion("ghost_12", "Dusknoir", 477, Some(Ghost), GhostType, Epic, 7, 5, 8, &[Keyword::Taunt, Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Taunt. Lifesteal. Battlecry: Deal 2 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }),
        minion("ghost_13", "Chandelure", 609, Some(Ghost), GhostType, Epic, 6, 5, 5, &[Keyword::SpellDamage, Keyword::Lifesteal], 2, 0, "Spell Damage +2. Lifesteal.", CardEffect::Vanilla),
        minion("ghost_14", "Giratina", 487, Some(Ghost), GhostType, Legendary, 9, 8, 8, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Deal 3 damage to all minions and draw 2 cards.", CardEffect::Compound(vec![CardEffect::DealDamageAllMinions { amount: 3 }, CardEffect::DrawCards { count: 2, self_damage: 0 }])),
        minion("ghost_15", "Marshadow", 802, Some(Ghost), GhostType, Legendary, 7, 6, 5, &[Keyword::Stealth, Keyword::Rush, Keyword::Battlecry], 0, 0, "Stealth. Rush. Battlecry: Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
    ]
}

/// Grass (Druid archetype — Erika / Venusaur): Choose One, Mana Ramp, Taunt, AoE buffs, Armor.
fn grass_cards() -> Vec<CardEntry> {
    use HeroClass::Grass;
    use PokemonType::Grass as GrassType;
    use Rarity::*;
    vec![
        spell("grass_01", "Bulbasaur", 1, Some(Grass), GrassType, Common, 1, &[], 0, "Gain 1 Mana Crystal this turn only.", CardEffect::GainTempMana { amount: 1 }),
        spell("grass_02", "Ivysaur", 2, Some(Grass), GrassType, Common, 3, &[], 0, "Gain an empty Mana Crystal.", CardEffect::RampMana { amount: 1 }),
        minion("grass_03", "Oddish", 43, Some(Grass), GrassType, Common, 1, 2, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 1 Health to your hero.", CardEffect::RestoreHealth { amount: 1 }),
        spell("grass_04", "Gloom", 44, Some(Grass), GrassType, Common, 2, &[Keyword::ChooseOne], 0, "Choose One: Deal 3 damage; or Deal 1 damage and draw a card.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::DealDamage { amount: 3, freeze: false }), option_b: Box::new(CardEffect::Compound(vec![CardEffect::DealDamage { amount: 1, freeze: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])) }),
        minion("grass_05", "Bellsprout", 69, Some(Grass), GrassType, Common, 2, 2, 3, &[Keyword::ChooseOne], 0, 0, "Choose One: Give all friendly minions +1/+1; or Gain 3 Armor.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::BuffAllFriendly { attack: 1, health: 1 }), option_b: Box::new(CardEffect::GainArmor { amount: 3 }) }),
        minion("grass_06", "Chikorita", 152, Some(Grass), GrassType, Common, 3, 2, 4, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 2 Armor.", CardEffect::GainArmor { amount: 2 }),
        spell("grass_07", "Vileplume", 45, Some(Grass), GrassType, Rare, 4, &[], 0, "Deal 4 damage to a target and 1 damage to all enemy minions.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 4, freeze: false }, CardEffect::DealDamageAoe { amount: 1, include_hero: false, freeze: false }])),
        minion("grass_08", "Victreebel", 71, Some(Grass), GrassType, Rare, 4, 4, 4, &[Keyword::Poisonous, Keyword::Rush], 0, 0, "Poisonous. Rush.", CardEffect::Vanilla),
        minion("grass_09", "Exeggutor", 103, Some(Grass), GrassType, Rare, 5, 4, 6, &[Keyword::Taunt, Keyword::ChooseOne], 0, 0, "Taunt. Choose One: Gain 4 Armor; or Draw a card.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::GainArmor { amount: 4 }), option_b: Box::new(CardEffect::DrawCards { count: 1, self_damage: 0 }) }),
        minion("grass_10", "Tangela", 114, Some(Grass), GrassType, Rare, 4, 3, 6, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("grass_11", "Meganium", 154, Some(Grass), GrassType, Epic, 7, 5, 8, &[Keyword::Taunt, Keyword::ChooseOne], 0, 0, "Taunt. Choose One: Restore 5 Health to all friendly characters; or Draw 2 cards.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::RestoreAllFriendly { amount: 5 }), option_b: Box::new(CardEffect::DrawCards { count: 2, self_damage: 0 }) }),
        minion("grass_12", "Sceptile", 254, Some(Grass), GrassType, Epic, 6, 6, 4, &[Keyword::Charge, Keyword::ChooseOne], 0, 0, "Charge. Choose One: Give all friendly minions +1/+1; or Deal 2 damage.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::BuffAllFriendly { attack: 1, health: 1 }), option_b: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }) }),
        spell("grass_13", "Leafeon", 470, Some(Grass), GrassType, Epic, 5, &[], 0, "Give all friendly minions +2/+2 and gain 3 Armor.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 2, health: 2 }, CardEffect::GainArmor { amount: 3 }])),
        minion("grass_14", "Celebi", 251, Some(Grass), GrassType, Legendary, 8, 5, 7, &[Keyword::Battlecry, Keyword::ChooseOne], 0, 0, "Choose One: Gain 2 Mana Crystals and draw 2 cards; or Restore 8 Health to all friendly characters.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::Compound(vec![CardEffect::RampMana { amount: 2 }, CardEffect::DrawCards { count: 2, self_damage: 0 }])), option_b: Box::new(CardEffect::RestoreAllFriendly { amount: 8 }) }),
        minion("grass_15", "Shaymin", 492, Some(Grass), GrassType, Legendary, 6, 4, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Give all friendly minions +2/+2 and restore 4 Health to your hero.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 2, health: 2 }, CardEffect::RestoreHealth { amount: 4 }])),
    ]
}
