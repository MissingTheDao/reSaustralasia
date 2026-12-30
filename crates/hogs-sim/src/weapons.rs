//! What a pig can have in its hands, as far as holding it goes. What each one does when it is used is in [`crate::firing`].

/// How a weapon is held. Movements by their numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    /// Can be taken into the hands and put away again.
    pub is_drawn: bool,
    /// The model in the hands, 0 for none.
    pub model: i32,
    /// Seen through a telescope.
    pub has_scope: bool,
    /// Can be aimed up and down.
    pub can_aim: bool,
    /// The arms of a pig follow the aim with it.
    pub lets_aim: bool,
    /// The movement that takes it out, none for what is no weapon, and the one that raises it.
    pub draws: Option<usize>,
    pub raises: usize,
}

/// The game knows this many, 0 being the empty hands.
pub const COUNT: i32 = 0x43;

/// What a computer's pig in a vehicle has in mind when it wants to run somebody over. The original looks it up like a weapon, behind the end of
/// its table, and finds 255 where the others have 1 or 0: a yes for whoever asks for anything but 0, a no for whoever asks for 1.
pub const RUN_OVER: i32 = COUNT;

/// Actions that are chosen like weapons: out of the vehicle, out of the building.
pub const LEAVE_VEHICLE: i32 = 0x3c;
pub const LEAVE_BUILDING: i32 = 0x3d;

pub fn hold(weapon: i32) -> Hold {
    let model = match weapon {
        2 => 1,
        4 => 2,
        5 => 3,
        6 => 4,
        3 | 7 | 8 | 0x11 | 0x12 => 6,
        11 => 7,
        9 => 8,
        10 => 9,
        12 | 13 => 0xa,
        14 => 0xb,
        0x13..=0x15 | 0x1b => 0xc,
        0x16 => 0xe,
        0x25 | 0x33 => 0xf,
        0x17..=0x1a => 0x10,
        0x1d => 0x11,
        0x1c => 0x12,
        0x1f | 0x20 => 0x13,
        0x23 | 0x24 => 0x14,
        0x40 => 0x17,
        0x26 => 0x1a,
        0x21 => 0x1b,
        0x1e => 0x1c,
        0xf | 0x10 | 0x22 => 0x1d,
        RUN_OVER => -1,
        _ => 0,
    };
    // Taking it out, and raising it.
    let (draws, raises) = match weapon {
        0 | 0x3c | 0x3d | 0x3f | 0x42 => (0, 0),
        2 | 4 => (18, 0),
        6 => (12, 23),
        7 | 8 | 11..=13 | 0x11 | 0x12 | 0x3e | 0x40 => (13, 24),
        3 | 5 | 9 | 10 | 14 | 0x2d | 0x2e => (14, 25),
        0xf | 0x10 | 0x1c..=0x20 | 0x22 | 0x27..=0x2c | 0x2f..=0x31 => (15, 26),
        _ => (17, 0),
    };
    Hold {
        is_drawn: !matches!(weapon, 0 | 0x35 | 0x37 | 0x38 | 0x3c | 0x3d | 0x3f | 0x42),
        model,
        has_scope: matches!(weapon, 0x13..=0x1b | 0x1d..=0x22 | 0x27..=0x2c | 0x2f | 0x30 | RUN_OVER),
        can_aim: matches!(weapon, 3 | 5..=0x22 | 0x27..=0x32 | 0x40 | RUN_OVER),
        lets_aim: matches!(weapon, 3 | 5..=0x22 | 0x27..=0x32 | 0x40),
        draws: (weapon != RUN_OVER).then_some(draws),
        raises,
    }
}
