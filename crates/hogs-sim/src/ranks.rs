//! What the ranks are worth: health, speed on foot and what a pig carries when it comes into the battle.

use crate::pig::{Item, Load};
use crate::world::World;

/// One rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    /// In 128ths of what the player sees.
    pub health: i32,
    /// How fast it walks. The unit is not settled.
    pub speed: i32,
    /// Weapons and skills with how many of them. The order does not matter, a load is sorted by the weapons' numbers.
    pub carries: &'static [(i32, i32)],
}

/// Weapons that never run out.
const ALWAYS: i32 = Item::ENDLESS;

/// Rows of the table that are no ranks: what the callings get when several sides play, where nobody is promoted, and the
/// row with everything, which the game chooses by a switch that nothing turns on.
mod row {
    pub const NO_CALLING: usize = 0x11;
    pub const FIRST_CALLING: usize = 0x12;
    pub const EVERYTHING: usize = 0x17;
}

/// The ranks 0 to 16, then the callings, then the row with everything.
const RANKS: [Rank; 24] = [
    Rank { health: 50 << 7, speed: 13, carries: &[(0x3, ALWAYS), (0x7, ALWAYS), (0x13, 3)] },
    Rank { health: 75 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0x6, ALWAYS), (0x1d, ALWAYS)] },
    Rank { health: 90 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0x6, ALWAYS), (0x1d, ALWAYS), (0x1c, 3)] },
    Rank { health: 120 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0x6, ALWAYS), (0x1d, ALWAYS), (0x1c, 5), (0xe, 3), (0x1f, 1)] },
    Rank {
        health: 130 << 7, speed: 15,
        carries: &[
            (0x2, ALWAYS), (0x1d, ALWAYS), (0x9, 1), (0xb, ALWAYS), (0x37, ALWAYS), (0x1f, 1), (0x32, 1), (0x14, 1),
            (0x11, 3), (0x1a, 1), (0x25, 1),
        ],
    },
    Rank { health: 80 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0xc, ALWAYS), (0x23, 3), (0x25, 1)] },
    Rank { health: 100 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0xc, ALWAYS), (0x23, 3), (0x33, 1), (0x25, 2), (0x1b, 3)] },
    Rank { health: 120 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0xd, ALWAYS), (0x23, 3), (0x25, 3), (0x1b, 3), (0x33, 1)] },
    Rank { health: 75 << 7, speed: 13, carries: &[(0x2, ALWAYS), (0x7, ALWAYS), (0x37, ALWAYS), (0x1a, 1), (0x36, 1)] },
    Rank { health: 90 << 7, speed: 14, carries: &[(0x2, ALWAYS), (0xb, ALWAYS), (0x37, ALWAYS), (0x1a, 1), (0x36, 2), (0x33, 1)] },
    Rank {
        health: 120 << 7, speed: 14,
        carries: &[
            (0x2, ALWAYS), (0xb, ALWAYS), (0x37, ALWAYS), (0x1a, 1), (0x36, 3), (0x25, 1), (0x5, 3),
        ],
    },
    Rank { health: 60 << 7, speed: 13, carries: &[(0x2, ALWAYS), (0x7, ALWAYS), (0x34, 3), (0x13, 3)] },
    Rank { health: 80 << 7, speed: 13, carries: &[(0x2, ALWAYS), (0x7, ALWAYS), (0x34, 3), (0x11, 3), (0x21, 3), (0x13, 3)] },
    Rank {
        health: 120 << 7, speed: 13,
        carries: &[
            (0x2, ALWAYS), (0x7, ALWAYS), (0x34, 3), (0x8, 3), (0x11, 3), (0x21, 3), (0x12, 1), (0x13, 3),
        ],
    },
    Rank {
        health: 150 << 7, speed: 15,
        carries: &[
            (0x4, ALWAYS), (0x1d, ALWAYS), (0x25, 1), (0x1f, 1), (0x32, 1), (0x14, 1), (0xa, 1), (0xb, ALWAYS),
            (0x37, ALWAYS), (0x39, 1), (0x3a, 1), (0x11, 3), (0x1a, 1), (0x35, 1),
        ],
    },
    Rank {
        health: 150 << 7, speed: 15,
        carries: &[
            (0x4, ALWAYS), (0x1d, ALWAYS), (0x25, 1), (0x1f, 1), (0x32, 3), (0x14, 1), (0xa, 1), (0x39, 1),
            (0x3a, 1), (0x3b, 1), (0x12, 1), (0x1a, 1), (0x35, 1),
        ],
    },
    Rank {
        health: 200 << 7, speed: 15,
        carries: &[
            (0x4, ALWAYS), (0x1d, ALWAYS), (0x25, 1), (0x1f, 1), (0x32, 3), (0x14, 1), (0xa, 1), (0x39, 1),
            (0x3a, 1), (0x3b, 1), (0x12, 1), (0x1a, 1), (0x35, 1), (0x38, ALWAYS),
        ],
    },
    Rank { health: 60 << 7, speed: 13, carries: &[(0x3, ALWAYS), (0x1e, ALWAYS), (0x15, 5), (0x7, ALWAYS), (0x14, 3)] },
    Rank { health: 70 << 7, speed: 13, carries: &[(0x1, ALWAYS), (0x1d, ALWAYS), (0x1c, 3), (0x6, ALWAYS), (0xe, 1)] },
    Rank { health: 75 << 7, speed: 14, carries: &[(0x1, ALWAYS), (0x1e, ALWAYS), (0x25, 3), (0xc, ALWAYS), (0x1b, 3)] },
    Rank { health: 70 << 7, speed: 14, carries: &[(0x2, ALWAYS), (0x1e, ALWAYS), (0x37, ALWAYS), (0xb, ALWAYS), (0x1a, 3)] },
    Rank { health: 70 << 7, speed: 15, carries: &[(0x2, ALWAYS), (0x1e, ALWAYS), (0x34, ALWAYS), (0x8, ALWAYS), (0x12, 3)] },
    Rank { health: 65 << 7, speed: 15, carries: &[(0x5, ALWAYS), (0x1d, ALWAYS), (0x32, 3), (0x9, ALWAYS)] },
    Rank {
        health: 50 << 7, speed: 13,
        carries: &[
            (0x3, ALWAYS), (0x14, ALWAYS), (0xd, ALWAYS), (0x26, ALWAYS), (0x10, ALWAYS), (0x1b, ALWAYS), (0x8, ALWAYS), (0x3b, ALWAYS),
            (0x39, ALWAYS), (0x3a, ALWAYS), (0xa, ALWAYS), (0xe, ALWAYS), (0x1f, ALWAYS), (0x1a, ALWAYS), (0x25, ALWAYS),
        ],
    },
];

/// The row for a rank in a battle of several sides: its calling decides, not how far it has come.
fn of_calling(rank: i32) -> usize {
    match rank {
        0 => row::NO_CALLING,
        1..=3 => row::FIRST_CALLING,
        5..=7 => row::FIRST_CALLING + 1,
        8..=10 => row::FIRST_CALLING + 2,
        11..=13 => row::FIRST_CALLING + 3,
        4 | 14.. => row::FIRST_CALLING + 4,
        ..0 => panic!("no rank: {rank}"),
    }
}

/// What a pig of this rank is worth in this battle. A single side keeps the ranks it has earned.
pub fn of(world: &World, rank: i32) -> &'static Rank {
    let is_alone = world.battle.sides == 1;
    &RANKS[if is_alone { rank as usize } else { of_calling(rank) }]
}

/// The health of a rank under the rules of this battle.
pub fn health(world: &World, rank: i32) -> i32 {
    of(world, rank).health * world.battle.health_scale / 2
}

/// Other health than that of the rank, in what the player sees.
pub fn given_health(world: &World, energy: i16) -> i32 {
    (i32::from(energy) * world.battle.health_scale) * 0x80 / 2
}

/// What it carries. Nothing in the training camp, where everything has to be found.
pub fn load(world: &World, rank: i32) -> Load {
    if world.battle.training {
        return Load::default();
    }
    let rank = if world.battle.sides == 1 && world.battle.has_everything { &RANKS[row::EVERYTHING] } else { of(world, rank) };
    let mut load = Load(rank.carries.iter().map(|&(weapon, count)| Item { weapon, count, usable: false }).collect());
    load.sort();
    load
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rank_can_carry_what_it_gets() {
        for rank in RANKS {
            assert!(rank.health > 0 && !rank.carries.is_empty() && rank.carries.len() <= Load::ROOM, "{rank:?}");
        }
    }

    #[test]
    fn callings_have_their_rows() {
        let rows = [0, 1, 3, 4, 5, 7, 8, 10, 11, 13, 14, 16].map(of_calling);
        assert_eq!(rows, [0x11, 0x12, 0x12, 0x16, 0x13, 0x13, 0x14, 0x14, 0x15, 0x15, 0x16, 0x16]);
    }
}
