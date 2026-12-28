//! Rules that tie cards together: evolution lines, ongoing triggers and type synergies.

use serde::{Deserialize, Serialize};

use crate::cards::CardEffect;
use crate::types::PokemonType;

/// When an ongoing ability of a minion on the board fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerEvent {
    /// At the end of the owner's turn.
    EndOfYourTurn,
    /// After the owner casts a spell that was not countered.
    YouCastSpell,
    /// After the owner plays another minion of this type from hand.
    YouPlay(PokemonType),
    /// After another friendly minion evolves.
    YouEvolve,
    /// After this minion takes damage and survives.
    ThisTakesDamage,
    /// After another friendly minion dies.
    FriendlyDies,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerEffect {
    BuffSelf { attack: i32, health: i32 },
    DamageRandomEnemy { amount: i32 },
    Card(CardEffect),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTrigger {
    pub on: TriggerEvent,
    pub effect: TriggerEffect,
}

/// Extra Battlecry that needs another friendly minion of `pokemon_type` on the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synergy {
    pub pokemon_type: PokemonType,
    pub effect: CardEffect,
}

/// Passive board aura that remains active while a non-silenced minion stays on the battlefield.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardAura {
    /// Friendly minions cannot take Super Effective bonus damage (Solid Rock / Filter).
    NegateFriendlyWeakness,
}

/// National Dex evolution lines, earliest stage first. Branching families have one line per branch.
const EVOLUTION_LINES: &[&[u16]] = &[
    &[1, 2, 3],
    &[4, 5, 6],
    &[7, 8, 9],
    &[10, 11, 12],
    &[13, 14, 15],
    &[16, 17, 18],
    &[19, 20],
    &[21, 22],
    &[23, 24],
    &[25, 26],
    &[172, 25],
    &[27, 28],
    &[29, 30, 31],
    &[32, 33, 34],
    &[173, 35, 36],
    &[37, 38],
    &[174, 39, 40],
    &[41, 42, 169],
    &[43, 44, 45],
    &[44, 182],
    &[46, 47],
    &[48, 49],
    &[50, 51],
    &[52, 53],
    &[54, 55],
    &[56, 57],
    &[58, 59],
    &[60, 61, 62],
    &[61, 186],
    &[63, 64, 65],
    &[66, 67, 68],
    &[69, 70, 71],
    &[72, 73],
    &[74, 75, 76],
    &[77, 78],
    &[79, 80],
    &[79, 199],
    &[81, 82, 462],
    &[84, 85],
    &[86, 87],
    &[88, 89],
    &[90, 91],
    &[92, 93, 94],
    &[95, 208],
    &[96, 97],
    &[98, 99],
    &[100, 101],
    &[102, 103],
    &[104, 105],
    &[109, 110],
    &[111, 112, 464],
    &[113, 242],
    &[116, 117, 230],
    &[118, 119],
    &[120, 121],
    &[123, 212],
    &[129, 130],
    &[133, 134],
    &[133, 135],
    &[133, 136],
    &[133, 196],
    &[133, 197],
    &[133, 470],
    &[133, 471],
    &[133, 700],
    &[138, 139],
    &[140, 141],
    &[147, 148, 149],
    &[152, 153, 154],
    &[155, 156, 157],
    &[158, 159, 160],
    &[161, 162],
    &[163, 164],
    &[165, 166],
    &[167, 168],
    &[175, 176, 468],
    &[177, 178],
    &[179, 180, 181],
    &[183, 184],
    &[187, 188, 189],
    &[198, 430],
    &[200, 429],
    &[209, 210],
    &[215, 461],
    &[216, 217],
    &[218, 219],
    &[220, 221, 473],
    &[228, 229],
    &[231, 232],
    &[239, 125, 466],
    &[240, 126, 467],
    &[246, 247, 248],
    &[252, 253, 254],
    &[255, 256, 257],
    &[258, 259, 260],
    &[280, 281, 282],
    &[280, 281, 475],
    &[304, 305, 306],
    &[309, 310],
    &[328, 329, 330],
    &[349, 350],
    &[353, 354],
    &[355, 356, 477],
    &[371, 372, 373],
    &[374, 375, 376],
    &[403, 404, 405],
    &[425, 426],
    &[443, 444, 445],
    &[447, 448],
    &[524, 525, 526],
    &[577, 578, 579],
    &[607, 608, 609],
    &[610, 611, 612],
    &[669, 670, 671],
];

/// Dex number a species evolves from, if it is not a first stage.
pub fn evolves_from(dex_id: u16) -> Option<u16> {
    EVOLUTION_LINES.iter().find_map(|line| {
        let stage = line.iter().position(|&dex| dex == dex_id)?;
        stage.checked_sub(1).map(|previous| line[previous])
    })
}
