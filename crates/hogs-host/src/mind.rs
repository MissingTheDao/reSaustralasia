//! For tests: somebody who plays by themselves. The game's own computer player thinks on a copy of the battle, and only the keys it would press go into the battle, as
//! if a person held them.

use hogs_sim::computer::Computer;
use hogs_sim::stage::{keys, State};
use hogs_sim::thing::Kind;
use hogs_sim::world::World;

use crate::play::{step, Nobody};

#[derive(Debug, Default)]
pub struct Mind {
    thoughts: Computer,
    turn: Option<i32>,
    in_turn: u32,
    steps: u32,
}

impl Mind {
    /// Keys and stick of whoever is at play.
    pub fn keys(&mut self, world: &World) -> (u32, u32) {
        /// After so many steps of a turn it looks no longer for a way: it may have found none.
        const WALKS_FOR: u32 = 1300;
        let side = world.stage.at_play;
        self.steps += 1;
        if world.stage.players[side].by_computer {
            return (0, 0);
        }
        if self.turn != Some(world.battle.turn) {
            (self.turn, self.in_turn, self.thoughts) = (Some(world.battle.turn), 0, Computer { is_perfect: true, ..Computer::default() });
        }
        self.in_turn += 1;
        let mut ghost = world.clone();
        ghost.computers.walk = self.in_turn < WALKS_FOR;
        let seat = &mut ghost.stage.players[side];
        (seat.by_computer, seat.computer) = (true, Some(Box::new(std::mem::take(&mut self.thoughts))));
        ghost.battle.player.by_computer = true;
        for id in ghost.order.clone() {
            if let Kind::Pig(pig) = &mut ghost.thing_mut(id).kind {
                pig.by_computer |= pig.owner == Some(side);
            }
        }
        step(&mut ghost, &mut Nobody);
        self.thoughts = ghost.stage.players[side].computer.take().map_or_else(Computer::default, |thoughts| *thoughts);
        // Pages between the turns ask for a key that goes down, again and again.
        let asks = matches!(world.stage.state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
        let asked = if asks && self.steps % 12 < 6 { keys::ACTION } else { 0 };
        (ghost.stage.keys.now | asked, ghost.stage.stick)
    }
}
