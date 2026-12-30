//! The menu of weapons, a panel that comes in from the right, and the weapon in hand in the upper right corner.

use hogs_sim::pig::Item;
use hogs_sim::stage::State;
use hogs_sim::use_weapon::{Entry, Line};
use hogs_sim::world::World;

use super::art::{Face, Picture, FRAME};
use super::list::{Colour, Group, Layer, Mirror, Painter, Side, WHITE};
use super::moving::{way, Glide};
use super::text::{letters, write, Texts};

const ROWS: usize = 4;
const COLUMNS: usize = 4;
/// Where the fields lie on the panel, and the top of the panel.
const ACROSS: [f32; COLUMNS] = [16.0, 88.0, 157.0, 229.0];
const DOWN: [f32; ROWS] = [25.0, 71.0, 117.0, 164.0];
const TOP: f32 = 133.0;
/// The weapon in hand has its place here.
const HAND: [f32; 2] = [547.0, 55.0];
/// From the frame to the weapon in it.
const FRAME_RIM: [f32; 2] = [16.0, 11.0];

/// Number of the text with a weapon's name.
pub fn name_of(weapon: i32) -> i32 {
    match weapon {
        0x2d..=0x31 => [106, 110, 127, 125, 124][weapon as usize - 0x2d],
        0x32..=0x42 => weapon + 91,
        _ => weapon + 96,
    }
}

#[derive(Debug, Clone)]
pub struct Weapons {
    /// Steps the panel still has to go. It is quick: four in each step of the battle.
    left_to_go: i32,
    /// The panel is quite open, or on its way out again.
    is_open: bool,
    is_seen: bool,
    /// How much of the panel shows, out of 100, and how far on its way out it is.
    shown: Glide,
    gone: Glide,
    /// The weapon whose picture was last put into the corner, and whether it is to be seen there.
    in_hand: Option<i32>,
    is_held: bool,
    /// Another one was chosen, and as the menu closes that one goes from its field to the corner.
    flies: bool,
    chosen: Option<i32>,
}

impl Default for Weapons {
    fn default() -> Weapons {
        Weapons {
            left_to_go: Weapons::WAY,
            is_open: false,
            is_seen: false,
            shown: Glide::default(),
            gone: Glide::at_rest(1.0),
            in_hand: None,
            is_held: false,
            flies: false,
            chosen: None,
        }
    }
}

impl Weapons {
    const WAY: i32 = 19;

    pub fn step(&mut self, world: &World) {
        const PACE: i32 = 4;
        let stage = &world.stage;
        let by_computer = stage.players.get(stage.at_play).is_some_and(|seat| seat.by_computer);
        // The pause hides the menu.
        let is_wanted = stage.menu_is_open && stage.state != State::Paused && !by_computer;
        let weapon = Some(stage.weapon).filter(|&weapon| weapon != 0);
        if weapon.is_none() || !self.is_held {
            self.in_hand = None;
        }
        self.is_seen = true;
        if is_wanted && !self.is_open {
            self.flies = false;
            self.left_to_go -= PACE;
            if self.left_to_go < 0 {
                (self.left_to_go, self.is_open) = (0, true);
            }
        } else if !is_wanted && self.is_open {
            self.left_to_go += PACE;
            if self.in_hand != weapon || weapon.is_none() {
                (self.is_held, self.flies) = (false, true);
            }
            if self.left_to_go > Weapons::WAY {
                (self.left_to_go, self.is_open) = (Weapons::WAY, false);
            }
        } else if !is_wanted {
            self.is_seen = false;
            if weapon.is_some() {
                (self.in_hand, self.is_held) = (weapon, true);
            }
        }
        self.chosen = weapon.filter(|_| self.flies);
        let shown = if self.is_seen { way(self.left_to_go + 1) } else { 0 };
        self.shown.step(shown as f32);
        self.gone.step(self.left_to_go as f32 / Weapons::WAY as f32);
    }

    /// The panel and the name of the weapon the cursor is on.
    pub fn draw_panel(&self, painter: &mut Painter, world: &World, texts: &Texts, part: f32) {
        const PANEL: u8 = 5;
        const PIECES: usize = 5;
        const SIDE: f32 = 64.0;
        const LAST_HEIGHT: f32 = 51.0;
        if self.shown.is_zero() {
            return;
        }
        painter.side(Side::RIGHT);
        let left = self.left(312.0, part);
        if let Some(entry) = entry_at_cursor(world) {
            let mut words = texts.get(name_of(entry.weapon)).to_vec();
            if entry.count != Item::ENDLESS {
                words.extend(letters(&format!(" X{}", entry.count.min(MOST_SHOWN))));
            }
            let colour: Colour = if entry.count == 0 { [128, 128, 128, 255] } else { WHITE };
            write(painter, Face::Small, &vec![(colour, words)], [left + 25.0, 348.0], Layer::Front);
        }
        for row in 0..ROWS {
            for column in 0..PIECES {
                let height = if row == ROWS - 1 { LAST_HEIGHT } else { SIDE };
                let place = [left + column as f32 * SIDE, TOP + row as f32 * SIDE, SIDE, height];
                painter.picture(Group::Pictures, Picture::Panel(PANEL + (row * PIECES + column) as u8), place, WHITE, Layer::Front, Mirror::NONE);
            }
        }
    }

    fn left(&self, width: f32, part: f32) -> f32 {
        // In every step it stands at a whole pixel.
        let [before, now] = [self.shown.at(0.0), self.shown.now()].map(|shown| (shown * width / 100.0).floor());
        640.0 - (before + (now - before) * part)
    }

    /// The weapons themselves, which the original copies over the finished picture.
    pub fn draw_weapons(&self, painter: &mut Painter, world: &World, part: f32) {
        if !self.shown.is_zero() {
            painter.side(Side::RIGHT);
            self.draw_fields(painter, world, part);
        }
        painter.side(Side::TOP_RIGHT);
        if let Some(weapon) = self.in_hand.filter(|_| self.is_held) {
            painter.copy(Picture::Weapon(weapon as u8), HAND);
        }
    }

    fn draw_fields(&self, painter: &mut Painter, world: &World, part: f32) {
        let left = self.left(309.0, part);
        for column in 0..COLUMNS {
            for row in (0..ROWS).rev() {
                let entry = world.stage.menu[row * COLUMNS + column];
                if (1..i32::from(FRAME)).contains(&entry.weapon) {
                    draw_field(painter, entry, [left + ACROSS[column], TOP + DOWN[row]]);
                }
            }
        }
        let [row, column] = world.stage.menu_cursor.map(|at| at.clamp(0, 3) as usize);
        let frame = Picture::Weapon(FRAME);
        let Some(chosen) = self.chosen else {
            painter.copy(frame, [left + ACROSS[column] - 15.0, TOP + DOWN[row] - FRAME_RIM[1]]);
            return;
        };
        // From its field to its place in the corner, which may be another edge of the window.
        let corner = painter.layout.shift(Side::TOP_RIGHT)[1] - painter.layout.shift(Side::RIGHT)[1];
        let from = [333.0 + column as f32 * 67.0, TOP + (row + 1) as f32 * 45.0];
        let to = [HAND[0] - FRAME_RIM[0], HAND[1] - FRAME_RIM[1] + corner];
        let [before, now] = [self.gone.at(0.0), self.gone.now()].map(|gone| [0, 1].map(|i: usize| from[i] + ((to[i] - from[i]) * gone).trunc()));
        let at = [0, 1].map(|i| before[i] + (now[i] - before[i]) * part);
        painter.copy(Picture::Weapon(chosen as u8), [at[0] + FRAME_RIM[0], at[1] + FRAME_RIM[1]]);
        painter.copy(frame, at);
    }
}

/// No more than one digit is shown.
const MOST_SHOWN: i32 = 9;

fn entry_at_cursor(world: &World) -> Option<Entry> {
    let [row, column] = world.stage.menu_cursor.map(|at| at.clamp(0, 3) as usize);
    Some(world.stage.menu[row * COLUMNS + column]).filter(|entry| entry.weapon != 0)
}

fn draw_field(painter: &mut Painter, entry: Entry, [x, y]: [f32; 2]) {
    painter.copy(Picture::Weapon(entry.weapon as u8), [x, y]);
    if entry.sort != Line::There {
        painter.copy(Picture::Shade, [x, y]);
    }
    if entry.count >= 0 {
        painter.copy(Picture::Count(entry.count.min(MOST_SHOWN) as u8), [x - 2.0, y]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_weapon_has_a_name() {
        assert_eq!([1, 0x2c, 0x2d, 0x31, 0x32, 0x42].map(name_of), [97, 140, 106, 124, 141, 157]);
    }
}
