//! Moments in which the shipped game stands still or stops with a fault. Repaired, a battle goes on there. As shipped it stands still, or ends with
//! a word about the place: what the old memory held then nobody can repeat, and a number of our own would pass for one of the game.
//!
//! Where the shipped game reads foreign memory and goes on all the same, as behind the lowest row of the map, there is nothing to switch.

use crate::world::World;

/// What is repaired. Both are, unless somebody wants it otherwise; recordings keep it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repairs {
    /// The training camp counts as failed when its only pig has died. The shipped game looks for the next one for ever.
    pub camp_ends: bool,
    /// Where the shipped game takes hold of something that is not there nothing happens.
    pub nothing_stops: bool,
}

impl Default for Repairs {
    fn default() -> Repairs {
        Repairs { camp_ends: true, nothing_stops: true }
    }
}

/// Places at which the shipped game stops for certain: it reads near address 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// A pig is to climb into a vehicle or building, and there is none.
    NothingToEnter,
    /// Shots are to come out of something without a gun.
    NoGunToFire,
    /// The view is to jump behind the gun of something that has none.
    NoGunToSee,
    /// An effect has lost its place, or its neighbour's, to a newer one.
    EffectLost,
    /// A burst or a body has so many things around it that the list of them runs over.
    TooMuchAround,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Faults {
    /// Only for recordings of version 0.1.0: the stick of whoever waits while the computer is at play pushed the computer's pig around, and one step did not
    /// begin with the stick let go.
    pub stick_slips: bool,
    pub repairs: Repairs,
    /// Nothing goes on any more; only the menu of the pause still answers, which is ours.
    pub stands_still: bool,
    /// The first fault that would have stopped the shipped game. The battle ends with that step.
    pub stopped_by: Option<Fault>,
}

impl World {
    /// Here the shipped game stops. Whoever says so goes on as if it was repaired, to the end of the step.
    pub(crate) fn stops_here(&mut self, fault: Fault) {
        if !self.faults.repairs.nothing_stops {
            self.faults.stopped_by.get_or_insert(fault);
        }
    }
}
