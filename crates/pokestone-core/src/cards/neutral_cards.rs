//! All 85 collectible Neutral cards, aligned 1:1 with `apps/web/src/assets/manifest.json`
//! and balanced across mana costs 1–10 and rarities (36 Common, 24 Rare, 15 Epic, 10 Legendary),
//! including 10 Type Counterplay, Manipulation & Universal Utility cards (`neutral_76` .. `neutral_85`).

use crate::cards::{minion, secret, spell, CardEffect, CardEntry, SecretTrigger};
use crate::mechanics::{CardAura, TriggerEffect, TriggerEvent};
use crate::types::{Keyword, PokemonType, Rarity};

pub(crate) fn all_neutral_cards() -> Vec<CardEntry> {
    use PokemonType::*;
    use Rarity::*;

    vec![
        // --- 32 Common Neutral Cards (neutral_01 .. neutral_32) ---
        minion("neutral_01", "Caterpie", 10, None, Bug, Common, 1, 1, 3, &[], 0, 0, "After another friendly Pokemon evolves, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouEvolve, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("neutral_02", "Metapod", 11, None, Bug, Common, 1, 0, 5, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("neutral_03", "Weedle", 13, None, Bug, Common, 1, 1, 1, &[Keyword::Poisonous], 0, 0, "Poisonous.", CardEffect::Vanilla),
        minion("neutral_04", "Pidgey", 16, None, Flying, Common, 1, 2, 2, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("neutral_05", "Pidgeotto", 17, None, Flying, Common, 3, 4, 3, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("neutral_06", "Rattata", 19, None, Normal, Common, 1, 2, 2, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Deal 1 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 1 }),
        minion("neutral_07", "Raticate", 20, None, Normal, Common, 3, 4, 3, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("neutral_08", "Spearow", 21, None, Flying, Common, 2, 3, 3, &[], 0, 0, "After you play another Flying Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Flying), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("neutral_09", "Sandshrew", 27, None, Ground, Common, 2, 2, 3, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("neutral_10", "Nidoran-F", 29, None, Poison, Common, 2, 2, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Give a friendly minion +0/+1.", CardEffect::BuffMinion { attack: 0, health: 1, grant_keyword: None }),
        minion("neutral_11", "Nidoran-M", 32, None, Poison, Common, 2, 3, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Give a friendly minion +1/+0.", CardEffect::BuffMinion { attack: 1, health: 0, grant_keyword: None }),
        minion("neutral_12", "Paras", 46, None, Bug, Common, 2, 2, 2, &[Keyword::Lifesteal], 0, 0, "Lifesteal.", CardEffect::Vanilla),
        minion("neutral_13", "Venonat", 48, None, Bug, Common, 2, 2, 3, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1.", CardEffect::Vanilla),
        minion("neutral_14", "Diglett", 50, None, Ground, Common, 1, 2, 1, &[Keyword::Stealth], 0, 0, "Stealth.", CardEffect::Vanilla),
        minion("neutral_15", "Meowth", 52, None, Normal, Common, 2, 2, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Gain 1 Mana Crystal this turn only.", CardEffect::GainTempMana { amount: 1 }),
        minion("neutral_16", "Mankey", 56, None, Fighting, Common, 2, 3, 3, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("neutral_17", "Machop", 66, None, Fighting, Common, 2, 2, 3, &[], 0, 0, "Whenever this takes damage, gain +1 Attack.", CardEffect::Vanilla).whenever(TriggerEvent::ThisTakesDamage, TriggerEffect::BuffSelf { attack: 1, health: 0 }),
        minion("neutral_18", "Machoke", 67, None, Fighting, Common, 4, 5, 6, &[], 0, 0, "A powerhouse Fighting minion.", CardEffect::Vanilla),
        minion("neutral_19", "Farfetchd", 83, None, Normal, Common, 3, 4, 2, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("neutral_20", "Doduo", 84, None, Normal, Common, 3, 2, 3, &[Keyword::Windfury], 0, 0, "Windfury.", CardEffect::Vanilla),
        minion("neutral_21", "Seel", 86, None, Water, Common, 2, 2, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 2 Health to your hero.", CardEffect::RestoreHeroHealth { amount: 2 }),
        minion("neutral_22", "Cubone", 104, None, Ground, Common, 2, 2, 2, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("neutral_23", "Rhyhorn", 111, None, Ground, Common, 4, 3, 5, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("neutral_24", "Goldeen", 118, None, Water, Common, 2, 2, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 1 damage.", CardEffect::DealDamage { amount: 1, freeze: false }),
        minion("neutral_25", "Eevee", 133, None, Normal, Common, 2, 2, 2, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a card.", CardEffect::DiscoverCard { class_filter: None }),
        minion("neutral_26", "Dratini", 147, None, Dragon, Common, 2, 2, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("neutral_27", "Sentret", 161, None, Normal, Common, 1, 1, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Gain 1 Armor.", CardEffect::GainArmor { amount: 1 }),
        minion("neutral_28", "Hoothoot", 163, None, Normal, Common, 2, 2, 1, &[Keyword::Battlecry, Keyword::Silence], 0, 0, "Battlecry: Silence an enemy minion.", CardEffect::SilenceTarget),
        minion("neutral_29", "Swinub", 220, None, Ice, Common, 2, 2, 2, &[Keyword::Battlecry, Keyword::Freeze], 0, 0, "Battlecry: Freeze an enemy.", CardEffect::FreezeEnemies { all_enemies: false }),
        minion("neutral_30", "Phanpy", 231, None, Ground, Common, 3, 2, 4, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 2 Armor.", CardEffect::GainArmor { amount: 2 }),
        minion("neutral_31", "Bagon", 371, None, Dragon, Common, 3, 4, 4, &[], 0, 0, "After you play another Dragon Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Dragon), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("neutral_32", "Gible", 443, None, Dragon, Common, 3, 4, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 1 damage.", CardEffect::DealDamage { amount: 1, freeze: false }),

        // --- 20 Rare Neutral Cards (neutral_33 .. neutral_52) ---
        minion("neutral_33", "Butterfree", 12, None, Bug, Rare, 4, 3, 4, &[Keyword::SpellDamage, Keyword::Battlecry], 1, 0, "Spell Damage +1. Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("neutral_34", "Beedrill", 15, None, Bug, Rare, 4, 3, 2, &[Keyword::Poisonous, Keyword::Rush], 0, 0, "Poisonous. Rush.", CardEffect::Vanilla),
        minion("neutral_35", "Pidgeot", 18, None, Flying, Rare, 5, 3, 4, &[Keyword::Rush, Keyword::DivineShield], 0, 0, "Rush. Divine Shield.", CardEffect::Vanilla),
        minion("neutral_36", "Fearow", 22, None, Flying, Rare, 4, 4, 4, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("neutral_37", "Sandslash", 28, None, Ground, Rare, 4, 3, 4, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Deal 1 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 1, include_hero: false, freeze: false }),
        minion("neutral_38", "Dugtrio", 51, None, Ground, Rare, 4, 4, 3, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: Deal 2 damage.", CardEffect::DealDamage { amount: 2, freeze: false }),
        minion("neutral_39", "Persian", 53, None, Normal, Rare, 4, 4, 4, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: Gain 1 Mana Crystal this turn.", CardEffect::GainTempMana { amount: 1 }),
        minion("neutral_40", "Primeape", 57, None, Fighting, Rare, 4, 5, 3, &[Keyword::Rush], 0, 0, "Rush. Whenever this takes damage, gain +2 Attack.", CardEffect::Vanilla).whenever(TriggerEvent::ThisTakesDamage, TriggerEffect::BuffSelf { attack: 2, health: 0 }),
        minion("neutral_41", "Dodrio", 85, None, Normal, Rare, 5, 4, 6, &[Keyword::Windfury], 0, 0, "Windfury.", CardEffect::Vanilla),
        minion("neutral_42", "Dewgong", 87, None, Ice, Rare, 4, 3, 5, &[Keyword::Battlecry, Keyword::Freeze], 0, 0, "Battlecry: Deal 2 damage and Freeze the target.", CardEffect::DealDamage { amount: 2, freeze: true }),
        minion("neutral_43", "Marowak", 105, None, Ground, Rare, 4, 4, 4, &[], 0, 0, "After another friendly Pokemon faints, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::FriendlyDies, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("neutral_44", "Hitmonlee", 106, None, Fighting, Rare, 5, 5, 4, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 2 damage to a target.", CardEffect::DealDamage { amount: 2, freeze: false }),
        minion("neutral_45", "Hitmonchan", 107, None, Fighting, Rare, 5, 4, 5, &[Keyword::Windfury, Keyword::DivineShield], 0, 0, "Windfury. Divine Shield.", CardEffect::Vanilla),
        minion("neutral_46", "Chansey", 113, None, Normal, Rare, 5, 2, 8, &[Keyword::Taunt], 0, 0, "Taunt. After another friendly Pokemon evolves, draw a card.", CardEffect::Vanilla).whenever(TriggerEvent::YouEvolve, TriggerEffect::Card(CardEffect::DrawCards { count: 1, self_damage: 0 })),
        minion("neutral_47", "Kangaskhan", 115, None, Normal, Rare, 5, 3, 5, &[], 0, 0, "At the end of your turn, summon a 1/1 Pichu.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 1 })),
        minion("neutral_48", "Scyther", 123, None, Bug, Rare, 4, 4, 3, &[Keyword::Rush, Keyword::Stealth], 0, 0, "Rush. Stealth.", CardEffect::Vanilla),
        minion("neutral_49", "Pinsir", 127, None, Bug, Rare, 5, 6, 4, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        minion("neutral_50", "Tauros", 128, None, Normal, Rare, 5, 5, 4, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("neutral_51", "Ditto", 132, None, Normal, Rare, 3, 2, 2, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a card.", CardEffect::DiscoverCard { class_filter: None }),
        minion("neutral_52", "Dragonair", 148, None, Dragon, Rare, 5, 5, 5, &[Keyword::SpellDamage, Keyword::Battlecry], 1, 0, "Spell Damage +1. Battlecry: If you control another Dragon Pokemon, draw a card.", CardEffect::Vanilla).with_ally(PokemonType::Dragon, CardEffect::DrawCards { count: 1, self_damage: 0 }),

        // --- 13 Epic Neutral Cards (neutral_53 .. neutral_65) ---
        minion("neutral_53", "Nidoqueen", 31, None, Ground, Epic, 6, 4, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Give all friendly minions +1/+1.", CardEffect::BuffAllFriendly { attack: 1, health: 1 }),
        minion("neutral_54", "Nidoking", 34, None, Ground, Epic, 6, 6, 5, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        minion("neutral_55", "Machamp", 68, None, Fighting, Epic, 6, 6, 6, &[Keyword::Rush, Keyword::Windfury], 0, 0, "Rush. Windfury.", CardEffect::Vanilla),
        minion("neutral_56", "Rhydon", 112, None, Ground, Epic, 6, 4, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 4 Armor.", CardEffect::GainArmor { amount: 4 }),
        minion("neutral_57", "Porygon", 137, None, Normal, Epic, 4, 3, 4, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a card and draw a card.", CardEffect::Compound(vec![CardEffect::DiscoverCard { class_filter: None }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("neutral_58", "Aerodactyl", 142, None, Rock, Epic, 6, 6, 4, &[Keyword::Charge, Keyword::Battlecry], 0, 0, "Charge. Battlecry: Deal 2 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 2 }),
        minion("neutral_59", "Snorlax", 143, None, Normal, Epic, 7, 5, 8, &[Keyword::Taunt], 0, 0, "Taunt. At the end of your turn, restore 3 Health to your hero.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::RestoreHeroHealth { amount: 3 })),
        minion("neutral_60", "Scizor", 212, None, Bug, Epic, 6, 5, 5, &[Keyword::DivineShield, Keyword::Rush], 0, 0, "Divine Shield. Rush.", CardEffect::Vanilla),
        minion("neutral_61", "Heracross", 214, None, Bug, Epic, 6, 6, 5, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("neutral_62", "Flygon", 330, None, Dragon, Epic, 6, 5, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 2 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }),
        minion("neutral_63", "Garchomp", 445, None, Dragon, Epic, 7, 7, 6, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        minion("neutral_64", "Lucario", 448, None, Fighting, Epic, 6, 4, 5, &[Keyword::DivineShield, Keyword::Lifesteal, Keyword::Rush], 0, 0, "Divine Shield. Lifesteal. Rush.", CardEffect::Vanilla),
        minion("neutral_65", "Mamoswine", 473, None, Ice, Epic, 7, 5, 6, &[Keyword::Taunt, Keyword::Freeze, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Freeze all enemies.", CardEffect::FreezeEnemies { all_enemies: true }),

        // --- 10 Legendary Neutral Cards (neutral_66 .. neutral_75) ---
        minion("neutral_66", "Articuno", 144, None, Ice, Legendary, 8, 4, 5, &[Keyword::Battlecry, Keyword::Freeze], 0, 0, "Battlecry: Deal 2 damage to all enemies and Freeze them.", CardEffect::DealDamageAoe { amount: 2, include_hero: true, freeze: true }),
        minion("neutral_67", "Dragonite", 149, None, Dragon, Legendary, 8, 6, 5, &[Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Divine Shield. Battlecry: Deal 3 damage to a target and draw a card.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 3, freeze: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("neutral_68", "Lugia", 249, None, Psychic, Legendary, 9, 5, 8, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Restore 6 Health to all friendly characters and gain 5 Armor.", CardEffect::Compound(vec![CardEffect::RestoreAllFriendly { amount: 6 }, CardEffect::GainArmor { amount: 5 }])),
        minion("neutral_69", "Ho-Oh", 250, None, Fire, Legendary, 9, 5, 6, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 5 Health to all friendly characters and deal 3 damage to all enemies.", CardEffect::Compound(vec![CardEffect::RestoreAllFriendly { amount: 5 }, CardEffect::DealDamageAoe { amount: 3, include_hero: true, freeze: false }])),
        minion("neutral_70", "Salamence", 373, None, Dragon, Legendary, 8, 6, 5, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 3 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: false }),
        minion("neutral_71", "Latias", 380, None, Dragon, Legendary, 7, 5, 6, &[Keyword::DivineShield, Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Divine Shield. Lifesteal. Battlecry: Restore 4 Health to your hero.", CardEffect::RestoreHeroHealth { amount: 4 }),
        minion("neutral_72", "Latios", 381, None, Dragon, Legendary, 7, 7, 5, &[Keyword::Charge, Keyword::Battlecry], 0, 0, "Charge. Battlecry: Deal 2 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 2 }),
        minion("neutral_73", "Groudon", 383, None, Ground, Legendary, 10, 8, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Deal 4 damage to all minions and gain 6 Armor.", CardEffect::Compound(vec![CardEffect::DealDamageAllMinions { amount: 4 }, CardEffect::GainArmor { amount: 6 }])),
        minion("neutral_74", "Rayquaza", 384, None, Dragon, Legendary, 9, 5, 5, &[Keyword::Windfury, Keyword::Battlecry], 0, 0, "Windfury. Battlecry: Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        minion("neutral_75", "Arceus", 493, None, Normal, Legendary, 10, 6, 6, &[Keyword::DivineShield, Keyword::Taunt, Keyword::Battlecry], 0, 0, "Divine Shield. Taunt. Battlecry: Give all friendly minions +2/+2, draw 2 cards, and gain 5 Armor.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 2, health: 2 }, CardEffect::DrawCards { count: 2, self_damage: 0 }, CardEffect::GainArmor { amount: 5 }])),

        // --- 8 Neutral Type-Counterplay & Manipulation Cards (neutral_76 .. neutral_83) ---
        secret("neutral_76", "Resist Berry", 213, None, Normal, Common, 1, "Secret: When an enemy deals Super Effective damage, cancel the bonus and draw a card.", SecretTrigger::OnIncomingSuperEffective, CardEffect::DrawCards { count: 1, self_damage: 0 }),
        secret("neutral_77", "Weakness Policy", 202, None, Psychic, Rare, 1, "Secret: After a friendly minion takes Super Effective damage, gain 1 Type Energy and draw 2 cards.", SecretTrigger::OnSuperEffectiveDamageTaken, CardEffect::Compound(vec![CardEffect::GainTypeEnergy { amount: 1 }, CardEffect::DrawCards { count: 2, self_damage: 0 }])),
        spell("neutral_78", "Soak", 184, None, Water, Common, 1, &[], 0, "Change a minion's type to Water. Draw a card.", CardEffect::Compound(vec![CardEffect::ChangeMinionType { new_type: Water, friendly_only: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        spell("neutral_79", "Conversion", 233, None, Normal, Rare, 2, &[], 0, "Change a friendly minion's type to Normal and give it +2/+2.", CardEffect::Compound(vec![CardEffect::ChangeMinionType { new_type: Normal, friendly_only: true }, CardEffect::BuffMinion { attack: 2, health: 2, grant_keyword: None }])),
        spell("neutral_80", "Wide Guard", 226, None, Water, Common, 1, &[], 0, "Give all friendly minions Type Guard. Draw a card.", CardEffect::Compound(vec![CardEffect::GrantAllFriendlyTypeGuard, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        spell("neutral_81", "Inverse Room", 687, None, Psychic, Epic, 2, &[], 0, "Invert type matchups this turn. Draw a card.", CardEffect::Compound(vec![CardEffect::ActivateInverseRoom { turns: 1 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("neutral_82", "Rhyperior", 464, None, Ground, Epic, 7, 5, 8, &[Keyword::Taunt], 0, 0, "Taunt. Friendly minions cannot take Super Effective damage.", CardEffect::Vanilla).with_aura(CardAura::NegateFriendlyWeakness),
        minion("neutral_83", "Spiritomb", 442, None, Ghost, Rare, 4, 4, 5, &[Keyword::Battlecry], 0, 0, "Battlecry: Remove 1 Type Energy from the opponent.", CardEffect::DrainOpponentTypeEnergy { amount: 1 }),
        spell("neutral_84", "Evolution Stone", 235, None, Normal, Rare, 4, &[], 0, "Evolve a friendly minion. If it cannot evolve, give it +3/+3 and draw a card.", CardEffect::EvolveMinion { fallback_attack: 3, fallback_health: 3, fallback_draw: 1 }),
        spell("neutral_85", "Tailwind", 278, None, Flying, Common, 2, &[], 0, "Give all friendly minions +1 Attack and draw a card.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 1, health: 0 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
    ]
}
