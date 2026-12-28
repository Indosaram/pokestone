//! All 162 collectible class cards (18 per class x 9 Pokemon classes), aligned 1:1 with
//! `apps/web/src/assets/manifest.json`.

use crate::cards::{
    minion, secret, spell, weapon, CardEffect, CardEntry, SecretTrigger, StatusTargetScope,
};
use crate::mechanics::{TriggerEffect, TriggerEvent};
use crate::types::{HeroClass, Keyword, PokemonType, Rarity, StatusKind};

pub(crate) fn all_class_cards() -> Vec<CardEntry> {
    let mut cards = Vec::with_capacity(162);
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
        minion("esper_01", "Abra", 63, Some(Esper), Psychic, Common, 1, 1, 3, &[], 0, 0, "After you cast a spell, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("esper_02", "Kadabra", 64, Some(Esper), Psychic, Common, 2, 3, 3, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1.", CardEffect::Vanilla),
        spell("esper_03", "Ice Beam", Some(Esper), PokemonType::Ice, Common, 2, &[Keyword::Freeze], 0, "Deal 3 damage and Freeze the target.", CardEffect::DealDamage { amount: 3, freeze: true }),
        minion("esper_04", "Hypno", 97, Some(Esper), Psychic, Common, 4, 5, 6, &[Keyword::Battlecry], 0, 0, "Battlecry: If you control another Psychic Pokemon, draw a card.", CardEffect::Vanilla).with_ally(PokemonType::Psychic, CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("esper_05", "Calm Mind", Some(Esper), Psychic, Common, 2, &[], 0, "Draw 2 cards.", CardEffect::DrawCards { count: 2, self_damage: 0 }),
        minion("esper_06", "Ralts", 280, Some(Esper), Psychic, Common, 1, 1, 3, &[Keyword::Discover], 0, 0, "Battlecry: Discover an Esper card.", CardEffect::DiscoverCard { class_filter: Some(Esper) }),
        secret("esper_07", "Reflect", Some(Esper), Psychic, Rare, 3, "Secret: When an enemy attacks, gain 6 Armor.", SecretTrigger::OnEnemyAttack, CardEffect::GainArmor { amount: 6 }),
        spell("esper_08", "Focus Blast", Some(Esper), PokemonType::Fighting, Rare, 5, &[], 0, "Deal 8 damage to a target.", CardEffect::DealDamage { amount: 8, freeze: false }),
        minion("esper_09", "Espeon", 196, Some(Esper), Psychic, Rare, 3, 3, 4, &[Keyword::SpellDamage, Keyword::Battlecry], 1, 0, "Spell Damage +1. Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("esper_10", "Hypnosis", Some(Esper), Psychic, Rare, 1, &[Keyword::Sleep], 0, "Put an enemy minion to Sleep. Draw a card.", CardEffect::Compound(vec![CardEffect::InflictStatus { status: StatusKind::Sleep, scope: StatusTargetScope::TargetEnemyMinion }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("esper_11", "Alakazam", 65, Some(Esper), Psychic, Epic, 5, 5, 6, &[Keyword::SpellDamage], 2, 0, "Spell Damage +2. After you cast a spell, deal 2 damage to a random enemy.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::DamageRandomEnemy { amount: 2 }),
        spell("esper_12", "Psystrike", Some(Esper), Psychic, Epic, 6, &[], 0, "Deal 4 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 4, include_hero: false, freeze: false }),
        minion("esper_13", "Reuniclus", 579, Some(Esper), Psychic, Epic, 6, 5, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 4 Armor and draw a card.", CardEffect::Compound(vec![CardEffect::GainArmor { amount: 4 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("esper_14", "Mew", 151, Some(Esper), Psychic, Legendary, 6, 5, 5, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a card and draw a card.", CardEffect::Compound(vec![CardEffect::DiscoverCard { class_filter: None }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("esper_15", "Deoxys", 386, Some(Esper), Psychic, Legendary, 9, 7, 8, &[Keyword::SpellDamage, Keyword::Battlecry], 2, 0, "Spell Damage +2. Battlecry: Deal 4 damage to all enemies.", CardEffect::DealDamageAoe { amount: 4, include_hero: true, freeze: false }),
        spell("esper_16", "Psyshock", Some(Esper), Psychic, Common, 1, &[], 0, "Deal 3 damage to an enemy minion.", CardEffect::DealDamageToMinion { amount: 3, undamaged_only: false, draw_if_killed: false }),
        secret("esper_17", "Magic Coat", Some(Esper), Psychic, Rare, 3, "Secret: When your opponent casts a spell, counter it.", SecretTrigger::OnEnemyCastSpell, CardEffect::CounterSpell),
        spell("esper_18", "Future Sight", Some(Esper), Psychic, Epic, 7, &[Keyword::Freeze, Keyword::Discover], 0, "Deal 6 damage to a target, Freeze all enemies, and Discover an Esper card.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 6, freeze: false }, CardEffect::FreezeEnemies { all_enemies: true }, CardEffect::DiscoverCard { class_filter: Some(Esper) }])),
    ]
}

/// SteelRock (Warrior archetype — Steven / Metagross): Armor, Taunt, Weapons, Rush, Whirlwind AoE.
fn steel_rock_cards() -> Vec<CardEntry> {
    use HeroClass::SteelRock;
    use PokemonType::{Rock, Steel};
    use Rarity::*;
    vec![
        minion("steel_rock_01", "Geodude", 74, Some(SteelRock), Rock, Common, 1, 2, 4, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("steel_rock_02", "Graveler", 75, Some(SteelRock), Rock, Common, 3, 3, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: If you control another Rock Pokemon, gain 4 Armor.", CardEffect::Vanilla).with_ally(PokemonType::Rock, CardEffect::GainArmor { amount: 4 }),
        minion("steel_rock_03", "Onix", 95, Some(SteelRock), Rock, Common, 4, 3, 7, &[Keyword::Taunt], 0, 0, "Taunt. Whenever this takes damage, gain +1 Attack.", CardEffect::Vanilla).whenever(TriggerEvent::ThisTakesDamage, TriggerEffect::BuffSelf { attack: 1, health: 0 }),
        spell("steel_rock_04", "Rock Throw", Some(SteelRock), Rock, Common, 1, &[], 0, "Deal 1 damage to all minions.", CardEffect::DealDamageAllMinions { amount: 1 }),
        weapon("steel_rock_05", "Iron Blade", Some(SteelRock), Steel, Common, 3, 3, 3, &[], "Equip a 3/3 Iron Blade."),
        spell("steel_rock_06", "Harden", Some(SteelRock), Steel, Common, 2, &[], 0, "Gain 5 Armor. Draw a card.", CardEffect::Compound(vec![CardEffect::GainArmor { amount: 5 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("steel_rock_07", "Golem", 76, Some(SteelRock), PokemonType::Ground, Rare, 5, 5, 7, &[Keyword::Taunt], 0, 0, "Taunt. Whenever this takes damage, gain 2 Armor.", CardEffect::Vanilla).whenever(TriggerEvent::ThisTakesDamage, TriggerEffect::Card(CardEffect::GainArmor { amount: 2 })),
        minion("steel_rock_08", "Skarmory", 227, Some(SteelRock), Steel, Rare, 4, 4, 5, &[Keyword::Rush], 0, 0, "Rush. After you play another Steel Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Steel), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        weapon("steel_rock_09", "Meteor Hammer", Some(SteelRock), Steel, Rare, 4, 5, 3, &[], "Equip a 5/3 Meteor Hammer."),
        minion("steel_rock_10", "Gigalith", 526, Some(SteelRock), Rock, Rare, 6, 5, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 4 Armor.", CardEffect::GainArmor { amount: 4 }),
        minion("steel_rock_11", "Steelix", 208, Some(SteelRock), Steel, Epic, 7, 5, 8, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Gain 5 Armor.", CardEffect::GainArmor { amount: 5 }),
        spell("steel_rock_12", "Heavy Slam", Some(SteelRock), Steel, Epic, 3, &[], 0, "Gain 3 Armor. Deal damage equal to your Armor to an enemy minion.", CardEffect::Compound(vec![CardEffect::GainArmor { amount: 3 }, CardEffect::DamageByArmor])),
        minion("steel_rock_13", "Tyranitar", 248, Some(SteelRock), Rock, Epic, 8, 7, 8, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Deal 2 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }),
        minion("steel_rock_14", "Registeel", 379, Some(SteelRock), Steel, Legendary, 7, 4, 8, &[Keyword::Taunt, Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Taunt. Divine Shield. Battlecry: Gain 8 Armor.", CardEffect::GainArmor { amount: 8 }),
        minion("steel_rock_15", "Jirachi", 385, Some(SteelRock), Steel, Legendary, 8, 6, 6, &[Keyword::Battlecry, Keyword::Discover], 0, 0, "Battlecry: Discover a SteelRock card and gain 6 Armor.", CardEffect::Compound(vec![CardEffect::DiscoverCard { class_filter: Some(SteelRock) }, CardEffect::GainArmor { amount: 6 }])),
        spell("steel_rock_16", "Stone Edge", Some(SteelRock), Rock, Common, 2, &[], 0, "Destroy a damaged enemy minion.", CardEffect::DestroyDamagedMinion),
        spell("steel_rock_17", "Iron Head", Some(SteelRock), Steel, Rare, 2, &[], 0, "Give your weapon +1/+1 and gain 3 Armor. If you have no weapon, equip a 2/2 Iron Blade.", CardEffect::Compound(vec![CardEffect::UpgradeWeapon { attack: 1, durability: 1, fallback_attack: 2, fallback_durability: 2 }, CardEffect::GainArmor { amount: 3 }])),
        spell("steel_rock_18", "Rock Wrecker", Some(SteelRock), Rock, Epic, 6, &[], 0, "Deal 4 damage to all minions and gain 6 Armor.", CardEffect::Compound(vec![CardEffect::DealDamageAllMinions { amount: 4 }, CardEffect::GainArmor { amount: 6 }])),
    ]
}

/// Fire (Hunter archetype — Red / Charizard): Charge, Rush, Face damage, Secrets, tempo.
fn fire_cards() -> Vec<CardEntry> {
    use HeroClass::Fire;
    use PokemonType::Fire as FireType;
    use Rarity::*;
    vec![
        minion("fire_01", "Charmander", 4, Some(Fire), FireType, Common, 1, 2, 2, &[], 0, 0, "After you cast a spell, deal 1 damage to a random enemy.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::DamageRandomEnemy { amount: 1 }),
        minion("fire_02", "Charmeleon", 5, Some(Fire), FireType, Common, 3, 4, 4, &[Keyword::Rush], 0, 0, "Rush.", CardEffect::Vanilla),
        spell("fire_03", "Ember", Some(Fire), FireType, Common, 1, &[], 0, "Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        minion("fire_04", "Growlithe", 58, Some(Fire), FireType, Common, 2, 3, 2, &[Keyword::Rush], 0, 0, "Rush. After you play another Fire Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Fire), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("fire_05", "Ponyta", 77, Some(Fire), FireType, Common, 3, 4, 2, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        spell("fire_06", "Flamethrower", Some(Fire), FireType, Common, 3, &[], 0, "Deal 6 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 6 }),
        secret("fire_07", "Fire Spin", Some(Fire), FireType, Rare, 2, "Secret: When an enemy attacks your hero, deal 2 damage to all enemies.", SecretTrigger::OnEnemyAttack, CardEffect::ExplosiveTrap { damage: 2 }),
        minion("fire_08", "Rapidash", 78, Some(Fire), FireType, Rare, 5, 5, 5, &[Keyword::Charge], 0, 0, "Charge.", CardEffect::Vanilla),
        minion("fire_09", "Magmar", 126, Some(Fire), FireType, Rare, 4, 4, 4, &[], 0, 0, "At the end of your turn, deal 2 damage to a random enemy.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::DamageRandomEnemy { amount: 2 }),
        weapon("fire_10", "Flame Fang", Some(Fire), FireType, Rare, 3, 3, 3, &[Keyword::Burn], "Burn. Equip a 3/3 Flame Fang."),
        minion("fire_11", "Arcanine", 59, Some(Fire), FireType, Epic, 6, 6, 6, &[Keyword::Rush, Keyword::Battlecry], 0, 0, "Rush. Battlecry: Draw a card. If you control another Fire Pokemon, deal 4 damage to the enemy hero.", CardEffect::DrawCards { count: 1, self_damage: 0 }).with_ally(PokemonType::Fire, CardEffect::DealDamageToEnemyHero { amount: 4 }),
        spell("fire_12", "Heat Wave", Some(Fire), FireType, Epic, 4, &[], 0, "Deal 3 damage to all enemies.", CardEffect::DealDamageAoe { amount: 3, include_hero: true, freeze: false }),
        minion("fire_13", "Blaziken", 257, Some(Fire), PokemonType::Fighting, Epic, 6, 6, 4, &[Keyword::Charge, Keyword::Windfury], 0, 0, "Charge. Windfury.", CardEffect::Vanilla),
        minion("fire_14", "Moltres", 146, Some(Fire), FireType, Legendary, 8, 7, 6, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 4 damage to all enemies.", CardEffect::DealDamageAoe { amount: 4, include_hero: true, freeze: false }),
        minion("fire_15", "Entei", 244, Some(Fire), FireType, Legendary, 8, 8, 8, &[Keyword::Charge, Keyword::Battlecry], 0, 0, "Charge. Battlecry: Deal 3 damage to the enemy hero.", CardEffect::DealDamageToEnemyHero { amount: 3 }),
        spell("fire_16", "Flame Charge", Some(Fire), FireType, Common, 2, &[], 0, "Deal 2 damage to an enemy minion and give all friendly minions +1 Attack.", CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 2, undamaged_only: false, draw_if_killed: false }, CardEffect::BuffAllFriendly { attack: 1, health: 0 }])),
        secret("fire_17", "Mirror Move", Some(Fire), PokemonType::Flying, Rare, 2, "Secret: When an enemy attacks your hero, redirect the attack to a random other character.", SecretTrigger::OnEnemyAttack, CardEffect::RedirectAttack),
        spell("fire_18", "Draco Meteor", Some(Fire), PokemonType::Dragon, Epic, 7, &[], 0, "Deal 4 damage to all minions and 3 damage to the enemy hero.", CardEffect::Compound(vec![CardEffect::DealDamageAllMinions { amount: 4 }, CardEffect::DealDamageToEnemyHero { amount: 3 }])),
    ]
}

/// Electric (Paladin archetype — Surge / Pikachu): Divine Shield, Buffs, Pichu tokens, Weapons, Secrets.
fn electric_cards() -> Vec<CardEntry> {
    use HeroClass::Electric;
    use PokemonType::Electric as ElecType;
    use Rarity::*;
    vec![
        minion("electric_01", "Magnemite", 81, Some(Electric), ElecType, Common, 1, 1, 1, &[Keyword::DivineShield, Keyword::Taunt], 0, 0, "Divine Shield. Taunt.", CardEffect::Vanilla),
        spell("electric_02", "Charge", Some(Electric), ElecType, Common, 1, &[], 0, "Give a friendly minion +2/+2.", CardEffect::BuffMinion { attack: 2, health: 2, grant_keyword: None }),
        minion("electric_03", "Mareep", 179, Some(Electric), ElecType, Common, 2, 2, 3, &[Keyword::DivineShield], 0, 0, "Divine Shield. After you cast a spell, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        spell("electric_04", "Helping Hand", Some(Electric), ElecType, Common, 3, &[], 0, "Summon three 1/1 Pichu tokens.", CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 3 }),
        minion("electric_05", "Electrike", 309, Some(Electric), ElecType, Common, 2, 3, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: If you control another Electric Pokemon, draw a card.", CardEffect::Vanilla).with_ally(PokemonType::Electric, CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("electric_06", "Shinx", 403, Some(Electric), ElecType, Common, 3, 3, 3, &[Keyword::DivineShield], 0, 0, "Divine Shield. After you play another Electric Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Electric), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        weapon("electric_07", "Volt Blade", Some(Electric), ElecType, Rare, 4, 4, 3, &[Keyword::Lifesteal], "Lifesteal. Equip a 4/3 Volt Blade."),
        spell("electric_08", "Magnetic Flux", Some(Electric), ElecType, Rare, 3, &[], 0, "Give a friendly minion +4/+4 and Divine Shield.", CardEffect::BuffMinion { attack: 4, health: 4, grant_keyword: Some(Keyword::DivineShield) }),
        secret("electric_09", "Volt Switch", Some(Electric), ElecType, Rare, 1, "Secret: When an enemy attacks, summon two 1/1 Pichus.", SecretTrigger::OnEnemyAttack, CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 2 }),
        minion("electric_10", "Electabuzz", 125, Some(Electric), ElecType, Rare, 4, 3, 4, &[], 0, 0, "At the end of your turn, summon a 1/1 Pichu.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 1 })),
        minion("electric_11", "Jolteon", 135, Some(Electric), ElecType, Epic, 5, 4, 3, &[Keyword::Charge, Keyword::DivineShield], 0, 0, "Charge. Divine Shield.", CardEffect::Vanilla),
        spell("electric_12", "Electric Terrain", Some(Electric), ElecType, Epic, 3, &[], 0, "Give all friendly minions +2/+2.", CardEffect::BuffAllFriendly { attack: 2, health: 2 }),
        minion("electric_13", "Luxray", 405, Some(Electric), ElecType, Epic, 6, 4, 4, &[Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Divine Shield. Battlecry: Give all friendly minions +1/+1.", CardEffect::BuffAllFriendly { attack: 1, health: 1 }),
        minion("electric_14", "Zapdos", 145, Some(Electric), PokemonType::Flying, Legendary, 8, 5, 6, &[Keyword::DivineShield, Keyword::Taunt, Keyword::Deathrattle], 0, 0, "Divine Shield. Taunt. Deathrattle: Equip a 5/3 Thunder Lance.", CardEffect::EquipWeapon { attack: 5, durability: 3 }),
        minion("electric_15", "Raikou", 243, Some(Electric), ElecType, Legendary, 8, 6, 6, &[Keyword::DivineShield, Keyword::Battlecry], 0, 0, "Divine Shield. Battlecry: Summon two 1/1 Pichus and give all friendly minions +1/+1.", CardEffect::Compound(vec![CardEffect::SummonToken { token_card_id: "token_pichu".to_string(), count: 2 }, CardEffect::BuffAllFriendly { attack: 1, health: 1 }])),
        spell("electric_16", "Thunderbolt", Some(Electric), ElecType, Common, 2, &[], 0, "Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        secret("electric_17", "Thunder Wave", Some(Electric), ElecType, Rare, 1, "Secret: After your opponent plays a minion, deal 1 damage to it and Paralyze it.", SecretTrigger::OnEnemyPlayMinion, CardEffect::Compound(vec![CardEffect::DealDamage { amount: 1, freeze: false }, CardEffect::InflictStatus { status: StatusKind::Paralyze, scope: StatusTargetScope::TargetEnemyMinion }])).with_keyword(Keyword::Paralyze),
        spell("electric_18", "Discharge", Some(Electric), ElecType, Epic, 5, &[Keyword::Paralyze], 0, "Deal 2 damage to all enemy minions, Paralyze a random enemy minion, and give all friendly minions +1/+1.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }, CardEffect::InflictStatus { status: StatusKind::Paralyze, scope: StatusTargetScope::RandomEnemyMinion }, CardEffect::BuffAllFriendly { attack: 1, health: 1 }])),
    ]
}

/// Fairy (Priest archetype — Valerie / Sylveon): Healing, Lifesteal, Silence, Health buffs, control.
fn fairy_cards() -> Vec<CardEntry> {
    use HeroClass::Fairy;
    use PokemonType::Fairy as FairyType;
    use Rarity::*;
    vec![
        minion("fairy_01", "Clefairy", 35, Some(Fairy), FairyType, Common, 1, 1, 3, &[Keyword::Battlecry], 0, 0, "Battlecry: Restore 2 Health to a target.", CardEffect::RestoreHealth { amount: 2 }),
        spell("fairy_02", "Baby-Doll Eyes", Some(Fairy), FairyType, Common, 1, &[], 0, "Give a friendly minion +0/+2. Draw a card.", CardEffect::Compound(vec![CardEffect::BuffMinion { attack: 0, health: 2, grant_keyword: None }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("fairy_03", "Cleffa", 173, Some(Fairy), FairyType, Common, 1, 1, 2, &[Keyword::Lifesteal], 0, 0, "Lifesteal. After you play another Fairy Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Fairy), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        spell("fairy_04", "Sweet Kiss", Some(Fairy), FairyType, Common, 1, &[Keyword::Confuse], 0, "Confuse an enemy minion. Draw a card.", CardEffect::Compound(vec![CardEffect::InflictStatus { status: StatusKind::Confuse, scope: StatusTargetScope::TargetEnemyMinion }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("fairy_05", "Togepi", 175, Some(Fairy), FairyType, Common, 2, 1, 4, &[], 0, 0, "After another friendly Pokemon evolves, draw a card.", CardEffect::Vanilla).whenever(TriggerEvent::YouEvolve, TriggerEffect::Card(CardEffect::DrawCards { count: 1, self_damage: 0 })),
        minion("fairy_06", "Snubbull", 209, Some(Fairy), FairyType, Common, 3, 3, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: If you control another Fairy Pokemon, give all friendly minions +1/+1.", CardEffect::Vanilla).with_ally(PokemonType::Fairy, CardEffect::BuffAllFriendly { attack: 1, health: 1 }),
        spell("fairy_07", "Moonblast", Some(Fairy), FairyType, Rare, 2, &[], 0, "Destroy an enemy minion with 5 or more Attack.", CardEffect::DestroyMinionWithMinAttack { min_attack: 5 }),
        minion("fairy_08", "Wigglytuff", 40, Some(Fairy), FairyType, Rare, 4, 3, 6, &[Keyword::Taunt], 0, 0, "Taunt. At the end of your turn, restore 1 Health to all friendly characters.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::RestoreAllFriendly { amount: 1 })),
        minion("fairy_09", "Togetic", 176, Some(Fairy), FairyType, Rare, 4, 3, 4, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("fairy_10", "Dazzling Gleam", Some(Fairy), FairyType, Rare, 4, &[], 0, "Deal 3 damage to all enemy minions and restore 3 Health to all friendly characters.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: false }, CardEffect::RestoreAllFriendly { amount: 3 }])),
        minion("fairy_11", "Togekiss", 468, Some(Fairy), FairyType, Epic, 6, 5, 5, &[Keyword::DivineShield, Keyword::Lifesteal], 0, 0, "Divine Shield. Lifesteal.", CardEffect::Vanilla),
        spell("fairy_12", "Floral Healing", Some(Fairy), FairyType, Epic, 4, &[], 0, "Restore 6 Health to all friendly characters and draw a card.", CardEffect::Compound(vec![CardEffect::RestoreAllFriendly { amount: 6 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("fairy_13", "Mimikyu", 778, Some(Fairy), PokemonType::Ghost, Epic, 5, 4, 5, &[Keyword::DivineShield, Keyword::Battlecry, Keyword::Silence], 0, 0, "Divine Shield. Battlecry: Silence an enemy minion.", CardEffect::SilenceTarget),
        minion("fairy_14", "Xerneas", 716, Some(Fairy), FairyType, Legendary, 8, 5, 8, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Restore 6 Health to all friendly characters and give them +1/+2.", CardEffect::Compound(vec![CardEffect::RestoreAllFriendly { amount: 6 }, CardEffect::BuffAllFriendly { attack: 1, health: 2 }])),
        minion("fairy_15", "Diancie", 719, Some(Fairy), FairyType, Legendary, 7, 5, 8, &[Keyword::DivineShield, Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Divine Shield. Lifesteal. Battlecry: Discover a Fairy card.", CardEffect::DiscoverCard { class_filter: Some(Fairy) }),
        spell("fairy_16", "Charm", Some(Fairy), FairyType, Common, 2, &[], 0, "Reduce an enemy minion's Attack by 3. Draw a card.", CardEffect::Compound(vec![CardEffect::ReduceAttack { amount: 3 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        spell("fairy_17", "Draining Kiss", Some(Fairy), FairyType, Rare, 2, &[Keyword::Lifesteal], 0, "Lifesteal. Deal 3 damage to an enemy minion.", CardEffect::DealDamageToMinion { amount: 3, undamaged_only: false, draw_if_killed: false }),
        spell("fairy_18", "Moonlight", Some(Fairy), FairyType, Epic, 7, &[], 0, "Destroy a target enemy minion, restore 6 Health to all friendly characters, and draw a card.", CardEffect::Compound(vec![CardEffect::DestroyTargetMinion, CardEffect::RestoreAllFriendly { amount: 6 }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
    ]
}

/// DarkPoison (Rogue archetype — Giovanni / Greninja): Combo, Stealth, Poisonous, Weapons, draw.
fn dark_poison_cards() -> Vec<CardEntry> {
    use HeroClass::DarkPoison;
    use PokemonType::{Dark, Poison};
    use Rarity::*;
    vec![
        spell("dark_poison_01", "Poison Sting", Some(DarkPoison), Poison, Common, 1, &[Keyword::Combo, Keyword::Toxic], 0, "Deal 2 damage and inflict Toxic. Combo: Deal 1 more damage.", CardEffect::Compound(vec![CardEffect::Combo { base: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }), bonus: Box::new(CardEffect::DealDamage { amount: 1, freeze: false }) }, CardEffect::InflictStatus { status: StatusKind::Toxic, scope: StatusTargetScope::TargetEnemyMinion }])),
        minion("dark_poison_02", "Zubat", 41, Some(DarkPoison), Poison, Common, 1, 2, 2, &[Keyword::Stealth], 0, 0, "Stealth. After you cast a spell, gain +1 Attack.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::BuffSelf { attack: 1, health: 0 }),
        minion("dark_poison_03", "Grimer", 88, Some(DarkPoison), Poison, Common, 2, 2, 4, &[Keyword::Poisonous], 0, 0, "Poisonous.", CardEffect::Vanilla),
        spell("dark_poison_04", "Smog", Some(DarkPoison), Poison, Common, 2, &[Keyword::Toxic], 0, "Deal 1 damage to all enemy minions, inflict Toxic on a random enemy minion, and draw a card.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 1, include_hero: false, freeze: false }, CardEffect::InflictStatus { status: StatusKind::Toxic, scope: StatusTargetScope::RandomEnemyMinion }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        minion("dark_poison_05", "Murkrow", 198, Some(DarkPoison), Dark, Common, 2, 3, 3, &[Keyword::Stealth], 0, 0, "Stealth. After you play another Dark Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Dark), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("dark_poison_06", "Sneasel", 215, Some(DarkPoison), Dark, Common, 3, 3, 5, &[Keyword::Combo], 0, 0, "Combo: Deal 2 damage and draw a card.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::Compound(vec![CardEffect::DealDamage { amount: 2, freeze: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])) }),
        minion("dark_poison_07", "Arbok", 24, Some(DarkPoison), Poison, Rare, 4, 4, 5, &[Keyword::Poisonous, Keyword::Rush], 0, 0, "Poisonous. Rush.", CardEffect::Vanilla),
        minion("dark_poison_08", "Muk", 89, Some(DarkPoison), Poison, Rare, 5, 5, 6, &[Keyword::Poisonous, Keyword::Taunt], 0, 0, "Poisonous. Taunt.", CardEffect::Vanilla),
        spell("dark_poison_09", "Sludge Bomb", Some(DarkPoison), Poison, Rare, 4, &[], 0, "Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        weapon("dark_poison_10", "Night Blade", Some(DarkPoison), Dark, Rare, 4, 3, 4, &[Keyword::Lifesteal], "Lifesteal. Equip a 3/4 Night Blade."),
        minion("dark_poison_11", "Crobat", 169, Some(DarkPoison), Poison, Epic, 5, 5, 5, &[Keyword::Stealth, Keyword::Combo], 0, 0, "Stealth. Combo: Draw 2 cards.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::DrawCards { count: 2, self_damage: 0 }) }),
        minion("dark_poison_12", "Absol", 359, Some(DarkPoison), Dark, Epic, 4, 5, 4, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: If you control another Dark Pokemon, deal 4 damage to the enemy hero.", CardEffect::Vanilla).with_ally(PokemonType::Dark, CardEffect::DealDamageToEnemyHero { amount: 4 }),
        minion("dark_poison_13", "Weavile", 461, Some(DarkPoison), Dark, Epic, 6, 6, 5, &[Keyword::Rush, Keyword::Combo], 0, 0, "Rush. Combo: Destroy a target enemy minion.", CardEffect::Combo { base: Box::new(CardEffect::Vanilla), bonus: Box::new(CardEffect::DestroyTargetMinion) }),
        minion("dark_poison_14", "Darkrai", 491, Some(DarkPoison), Dark, Legendary, 7, 5, 5, &[Keyword::Stealth, Keyword::Battlecry, Keyword::Sleep], 0, 0, "Stealth. Battlecry: Deal 2 damage to all enemy minions and put them to Sleep.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }, CardEffect::InflictStatus { status: StatusKind::Sleep, scope: StatusTargetScope::AllEnemyMinions }])),
        minion("dark_poison_15", "Yveltal", 717, Some(DarkPoison), Dark, Legendary, 8, 7, 6, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Destroy a target enemy minion and draw a card.", CardEffect::Compound(vec![CardEffect::DestroyTargetMinion, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        spell("dark_poison_16", "Sucker Punch", Some(DarkPoison), Dark, Common, 0, &[], 0, "Deal 2 damage to an undamaged enemy minion.", CardEffect::DealDamageToMinion { amount: 2, undamaged_only: true, draw_if_killed: false }),
        spell("dark_poison_17", "U-turn", Some(DarkPoison), PokemonType::Bug, Rare, 3, &[Keyword::Combo], 0, "Return an enemy minion to its owner's hand. Combo: Draw a card.", CardEffect::Combo { base: Box::new(CardEffect::BounceToHand), bonus: Box::new(CardEffect::DrawCards { count: 1, self_damage: 0 }) }),
        spell("dark_poison_18", "Dark Pulse", Some(DarkPoison), Dark, Epic, 5, &[Keyword::Combo], 0, "Deal 3 damage to a target. Combo: Deal 2 damage to all enemy minions.", CardEffect::Combo { base: Box::new(CardEffect::DealDamage { amount: 3, freeze: false }), bonus: Box::new(CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }) }),
    ]
}

/// Water (Shaman archetype — Misty / Gyarados): Overload, Windfury, Spell Damage, Totem synergy, AoE.
fn water_cards() -> Vec<CardEntry> {
    use HeroClass::Water;
    use PokemonType::Water as WaterType;
    use Rarity::*;
    vec![
        minion("water_01", "Squirtle", 7, Some(Water), WaterType, Common, 1, 2, 2, &[], 0, 0, "After you play another Water Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Water), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("water_02", "Wartortle", 8, Some(Water), WaterType, Common, 3, 2, 6, &[Keyword::Taunt], 0, 0, "Taunt.", CardEffect::Vanilla),
        minion("water_03", "Psyduck", 54, Some(Water), WaterType, Common, 2, 2, 3, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1.", CardEffect::Vanilla),
        minion("water_04", "Staryu", 120, Some(Water), WaterType, Common, 2, 2, 4, &[Keyword::Battlecry], 0, 0, "Battlecry: Summon a 0/2 Poliwag Totem.", CardEffect::SummonToken { token_card_id: "token_water_totem_healing".to_string(), count: 1 }),
        minion("water_05", "Magikarp", 129, Some(Water), WaterType, Common, 1, 1, 4, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("water_06", "Water Gun", Some(Water), WaterType, Common, 1, &[Keyword::Overload], 1, "Deal 4 damage. Overload: (1).", CardEffect::DealDamage { amount: 4, freeze: false }),
        spell("water_07", "Surf", Some(Water), WaterType, Rare, 3, &[Keyword::Overload], 1, "Deal 3 damage to all enemy minions. Overload: (1).", CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: false }),
        minion("water_08", "Starmie", 121, Some(Water), WaterType, Rare, 4, 4, 6, &[Keyword::SpellDamage], 1, 0, "Spell Damage +1. After you cast a spell, deal 2 damage to a random enemy.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::DamageRandomEnemy { amount: 2 }),
        minion("water_09", "Lapras", 131, Some(Water), PokemonType::Ice, Rare, 5, 5, 6, &[Keyword::Taunt, Keyword::Freeze, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Freeze an enemy.", CardEffect::FreezeEnemies { all_enemies: false }),
        spell("water_10", "Life Dew", Some(Water), WaterType, Rare, 1, &[], 0, "Restore 8 Health to a target.", CardEffect::RestoreHealth { amount: 8 }),
        minion("water_11", "Blastoise", 9, Some(Water), WaterType, Epic, 6, 5, 7, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Deal 3 damage to a target.", CardEffect::DealDamage { amount: 3, freeze: false }),
        weapon("water_12", "Hydro Hammer", Some(Water), WaterType, Epic, 5, 3, 5, &[Keyword::Windfury], "Windfury. Equip a 3/5 Hydro Hammer."),
        minion("water_13", "Milotic", 350, Some(Water), WaterType, Epic, 6, 4, 7, &[], 0, 0, "At the end of your turn, restore 2 Health to all friendly characters.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::RestoreAllFriendly { amount: 2 })),
        minion("water_14", "Suicune", 245, Some(Water), WaterType, Legendary, 8, 5, 7, &[Keyword::Charge, Keyword::Windfury, Keyword::DivineShield, Keyword::Taunt], 0, 0, "Charge. Windfury. Divine Shield. Taunt.", CardEffect::Vanilla),
        minion("water_15", "Kyogre", 382, Some(Water), WaterType, Legendary, 10, 7, 9, &[Keyword::Battlecry, Keyword::Overload], 0, 2, "Battlecry: Deal 3 damage to all enemies and summon a Horsea Totem. Overload: (2).", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 3, include_hero: true, freeze: false }, CardEffect::SummonToken { token_card_id: "token_water_totem_spell".to_string(), count: 1 }])),
        spell("water_16", "Aqua Jet", Some(Water), WaterType, Common, 1, &[Keyword::Overload], 1, "Deal 2 damage to an enemy minion and draw a card. Overload: (1).", CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 2, undamaged_only: false, draw_if_killed: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])),
        spell("water_17", "Scald", Some(Water), WaterType, Rare, 3, &[Keyword::Burn], 0, "Deal 4 damage to an enemy minion and Burn it.", CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 4, undamaged_only: false, draw_if_killed: false }, CardEffect::InflictStatus { status: StatusKind::Burn, scope: StatusTargetScope::TargetEnemyMinion }])),
        spell("water_18", "Hydro Pump", Some(Water), WaterType, Epic, 7, &[Keyword::Overload], 2, "Deal 6 damage to a target and 3 damage to all enemy minions. Overload: (2).", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 6, freeze: false }, CardEffect::DealDamageAoe { amount: 3, include_hero: false, freeze: false }])),
    ]
}

/// Ghost (Warlock archetype — Agatha / Gengar): Self-damage draw, Lifesteal, Deathrattle, board clears.
fn ghost_cards() -> Vec<CardEntry> {
    use HeroClass::Ghost;
    use PokemonType::Ghost as GhostType;
    use Rarity::*;
    vec![
        minion("ghost_01", "Gastly", 92, Some(Ghost), GhostType, Common, 1, 3, 2, &[Keyword::Battlecry], 0, 0, "Battlecry: Deal 2 damage to your hero.", CardEffect::DrawCards { count: 0, self_damage: 2 }),
        minion("ghost_02", "Haunter", 93, Some(Ghost), GhostType, Common, 3, 4, 4, &[Keyword::Stealth, Keyword::Battlecry], 0, 0, "Stealth. Battlecry: If you control another Ghost Pokemon, draw a card.", CardEffect::Vanilla).with_ally(PokemonType::Ghost, CardEffect::DrawCards { count: 1, self_damage: 0 }),
        spell("ghost_03", "Astonish", Some(Ghost), GhostType, Common, 2, &[], 0, "Deal 2 damage to a target and restore 2 Health to your hero.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 2, freeze: false }, CardEffect::RestoreHeroHealth { amount: 2 }])),
        minion("ghost_04", "Shuppet", 353, Some(Ghost), GhostType, Common, 2, 2, 2, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Draw a card.", CardEffect::DrawCards { count: 1, self_damage: 0 }),
        minion("ghost_05", "Duskull", 355, Some(Ghost), GhostType, Common, 1, 1, 3, &[Keyword::Taunt], 0, 0, "Taunt. After another friendly Pokemon faints, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::FriendlyDies, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        spell("ghost_06", "Will-O-Wisp", Some(Ghost), PokemonType::Fire, Common, 4, &[Keyword::Burn], 0, "Deal 2 damage to all enemy minions and Burn them.", CardEffect::Compound(vec![CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }, CardEffect::InflictStatus { status: StatusKind::Burn, scope: StatusTargetScope::AllEnemyMinions }])),
        minion("ghost_07", "Banette", 354, Some(Ghost), GhostType, Rare, 4, 3, 4, &[Keyword::Lifesteal], 0, 0, "Lifesteal. After another friendly Pokemon faints, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::FriendlyDies, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("ghost_08", "Dusclops", 356, Some(Ghost), GhostType, Rare, 5, 4, 7, &[Keyword::Taunt, Keyword::Lifesteal], 0, 0, "Taunt. Lifesteal.", CardEffect::Vanilla),
        minion("ghost_09", "Drifblim", 426, Some(Ghost), GhostType, Rare, 4, 3, 5, &[Keyword::Deathrattle], 0, 0, "Deathrattle: Deal 2 damage to all enemies.", CardEffect::DealDamageAoe { amount: 2, include_hero: true, freeze: false }),
        spell("ghost_10", "Curse", Some(Ghost), GhostType, Rare, 2, &[], 0, "Draw 2 cards and take 2 damage.", CardEffect::DrawCards { count: 2, self_damage: 2 }),
        spell("ghost_11", "Destiny Bond", Some(Ghost), GhostType, Epic, 5, &[], 0, "Destroy a target enemy minion and restore 3 Health to your hero.", CardEffect::Compound(vec![CardEffect::DestroyTargetMinion, CardEffect::RestoreHeroHealth { amount: 3 }])),
        minion("ghost_12", "Dusknoir", 477, Some(Ghost), GhostType, Epic, 7, 5, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Deal 2 damage to all enemy minions.", CardEffect::DealDamageAoe { amount: 2, include_hero: false, freeze: false }),
        minion("ghost_13", "Chandelure", 609, Some(Ghost), GhostType, Epic, 6, 5, 5, &[Keyword::SpellDamage, Keyword::Lifesteal], 1, 0, "Spell Damage +1. Lifesteal. After you cast a spell, deal 2 damage to a random enemy.", CardEffect::Vanilla).whenever(TriggerEvent::YouCastSpell, TriggerEffect::DamageRandomEnemy { amount: 2 }),
        minion("ghost_14", "Giratina", 487, Some(Ghost), GhostType, Legendary, 9, 7, 7, &[Keyword::Lifesteal, Keyword::Battlecry], 0, 0, "Lifesteal. Battlecry: Deal 3 damage to all minions and draw 2 cards.", CardEffect::Compound(vec![CardEffect::DealDamageAllMinions { amount: 3 }, CardEffect::DrawCards { count: 2, self_damage: 0 }])),
        minion("ghost_15", "Marshadow", 802, Some(Ghost), GhostType, Legendary, 7, 6, 5, &[Keyword::Stealth, Keyword::Rush, Keyword::Battlecry], 0, 0, "Stealth. Rush. Battlecry: Destroy a target enemy minion.", CardEffect::DestroyTargetMinion),
        spell("ghost_16", "Shadow Sneak", Some(Ghost), GhostType, Common, 1, &[], 0, "Deal 1 damage to an enemy minion. If that kills it, draw a card.", CardEffect::DealDamageToMinion { amount: 1, undamaged_only: false, draw_if_killed: true }),
        spell("ghost_17", "Night Shade", Some(Ghost), GhostType, Rare, 3, &[], 0, "Deal 3 damage to an enemy minion and remove 1 Type Energy from the opponent.", CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 3, undamaged_only: false, draw_if_killed: false }, CardEffect::DrainOpponentTypeEnergy { amount: 1 }])),
        spell("ghost_18", "Perish Song", Some(Ghost), GhostType, Epic, 7, &[], 0, "Destroy all minions.", CardEffect::DestroyAllMinions),
    ]
}

/// Grass (Druid archetype — Erika / Venusaur): Choose One, Mana Ramp, Taunt, AoE buffs, Armor.
fn grass_cards() -> Vec<CardEntry> {
    use HeroClass::Grass;
    use PokemonType::Grass as GrassType;
    use Rarity::*;
    vec![
        spell("grass_01", "Growth", Some(Grass), GrassType, Common, 0, &[], 0, "Gain 1 Mana Crystal this turn only.", CardEffect::GainTempMana { amount: 1 }),
        spell("grass_02", "Ingrain", Some(Grass), GrassType, Common, 2, &[], 0, "Gain an empty Mana Crystal.", CardEffect::RampMana { amount: 1 }),
        minion("grass_03", "Oddish", 43, Some(Grass), GrassType, Common, 1, 1, 3, &[], 0, 0, "After you play another Grass Pokemon, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::YouPlay(PokemonType::Grass), TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        spell("grass_04", "Razor Leaf", Some(Grass), GrassType, Common, 2, &[Keyword::ChooseOne], 0, "Choose One: Deal 3 damage; or Deal 1 damage and draw a card.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::DealDamage { amount: 3, freeze: false }), option_b: Box::new(CardEffect::Compound(vec![CardEffect::DealDamage { amount: 1, freeze: false }, CardEffect::DrawCards { count: 1, self_damage: 0 }])) }),
        minion("grass_05", "Bellsprout", 69, Some(Grass), GrassType, Common, 2, 2, 4, &[Keyword::ChooseOne], 0, 0, "Choose One: Give all friendly minions +1/+1; or Gain 3 Armor.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::BuffAllFriendly { attack: 1, health: 1 }), option_b: Box::new(CardEffect::GainArmor { amount: 3 }) }),
        minion("grass_06", "Chikorita", 152, Some(Grass), GrassType, Common, 3, 3, 5, &[Keyword::Taunt], 0, 0, "Taunt. At the end of your turn, restore 2 Health to your hero.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::Card(CardEffect::RestoreHeroHealth { amount: 2 })),
        spell("grass_07", "Earth Power", Some(Grass), PokemonType::Ground, Rare, 4, &[], 0, "Deal 4 damage to a target and 1 damage to all enemy minions.", CardEffect::Compound(vec![CardEffect::DealDamage { amount: 4, freeze: false }, CardEffect::DealDamageAoe { amount: 1, include_hero: false, freeze: false }])),
        minion("grass_08", "Victreebel", 71, Some(Grass), GrassType, Rare, 4, 4, 4, &[Keyword::Poisonous, Keyword::Rush], 0, 0, "Poisonous. Rush.", CardEffect::Vanilla),
        minion("grass_09", "Exeggutor", 103, Some(Grass), GrassType, Rare, 5, 5, 6, &[Keyword::Taunt, Keyword::ChooseOne], 0, 0, "Taunt. Choose One: Gain 4 Armor; or Draw a card.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::GainArmor { amount: 4 }), option_b: Box::new(CardEffect::DrawCards { count: 1, self_damage: 0 }) }),
        minion("grass_10", "Tangela", 114, Some(Grass), GrassType, Rare, 4, 3, 5, &[Keyword::Taunt], 0, 0, "Taunt. At the end of your turn, gain +1/+1.", CardEffect::Vanilla).whenever(TriggerEvent::EndOfYourTurn, TriggerEffect::BuffSelf { attack: 1, health: 1 }),
        minion("grass_11", "Meganium", 154, Some(Grass), GrassType, Epic, 7, 5, 8, &[Keyword::Taunt, Keyword::ChooseOne], 0, 0, "Taunt. Choose One: Restore 5 Health to all friendly characters; or Draw 2 cards.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::RestoreAllFriendly { amount: 5 }), option_b: Box::new(CardEffect::DrawCards { count: 2, self_damage: 0 }) }),
        minion("grass_12", "Sceptile", 254, Some(Grass), GrassType, Epic, 6, 5, 6, &[Keyword::Charge, Keyword::ChooseOne], 0, 0, "Charge. Choose One: Give all friendly minions +1/+1; or Deal 2 damage.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::BuffAllFriendly { attack: 1, health: 1 }), option_b: Box::new(CardEffect::DealDamage { amount: 2, freeze: false }) }),
        spell("grass_13", "Grassy Terrain", Some(Grass), GrassType, Epic, 4, &[], 0, "Give all friendly minions +2/+2 and gain 3 Armor.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 2, health: 2 }, CardEffect::GainArmor { amount: 3 }])),
        minion("grass_14", "Celebi", 251, Some(Grass), GrassType, Legendary, 8, 6, 8, &[Keyword::Battlecry, Keyword::ChooseOne], 0, 0, "Choose One: Gain 2 Mana Crystals and draw 2 cards; or Restore 8 Health to all friendly characters.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::Compound(vec![CardEffect::RampMana { amount: 2 }, CardEffect::DrawCards { count: 2, self_damage: 0 }])), option_b: Box::new(CardEffect::RestoreAllFriendly { amount: 8 }) }),
        minion("grass_15", "Shaymin", 492, Some(Grass), GrassType, Legendary, 6, 4, 6, &[Keyword::Taunt, Keyword::Battlecry], 0, 0, "Taunt. Battlecry: Give all friendly minions +2/+2 and restore 4 Health to your hero.", CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 2, health: 2 }, CardEffect::RestoreHeroHealth { amount: 4 }])),
        spell("grass_16", "Leech Seed", Some(Grass), GrassType, Common, 1, &[], 0, "Deal 2 damage to an enemy minion and restore 3 Health to your hero.", CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 2, undamaged_only: false, draw_if_killed: false }, CardEffect::RestoreHeroHealth { amount: 3 }])),
        spell("grass_17", "Giga Drain", Some(Grass), GrassType, Rare, 3, &[Keyword::ChooseOne], 0, "Choose One: Deal 3 damage to an enemy minion and restore 3 Health to your hero; or Draw 2 cards.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 3, undamaged_only: false, draw_if_killed: false }, CardEffect::RestoreHeroHealth { amount: 3 }])), option_b: Box::new(CardEffect::DrawCards { count: 2, self_damage: 0 }) }),
        spell("grass_18", "Solar Beam", Some(Grass), GrassType, Epic, 8, &[Keyword::ChooseOne], 0, "Choose One: Deal 6 damage to an enemy minion and draw 3 cards; or Give all friendly minions +3/+3 and gain 8 Armor.", CardEffect::ChooseOne { option_a: Box::new(CardEffect::Compound(vec![CardEffect::DealDamageToMinion { amount: 6, undamaged_only: false, draw_if_killed: false }, CardEffect::DrawCards { count: 3, self_damage: 0 }])), option_b: Box::new(CardEffect::Compound(vec![CardEffect::BuffAllFriendly { attack: 3, health: 3 }, CardEffect::GainArmor { amount: 8 }])) }),
    ]
}
