//! Everything there is in a battle.

use std::sync::Arc;

use hogs_formats::model::{Bone, BONES};
use hogs_formats::movement::Pose;

use crate::battle_step::Time;
use crate::camera;
pub use crate::camera::Camera;
use crate::computer::Computers;
use crate::clouds::{self, Clouds};
use crate::turn_events::Supplies;
use crate::ground::Ground;
use crate::random::Random;
use crate::stage::Stage;
use crate::thing::{Kind, Thing};
use crate::water::Water;

/// Names a thing for as long as it exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThingId(pub u32);

#[derive(Clone)]
pub struct World {
    things: Vec<Option<Thing>>,
    /// All things in the order they came. Steps go through them in this order.
    pub order: Vec<ThingId>,
    /// The pickups among them, in the same order.
    pub pickups: Vec<ThingId>,
    /// Bodies that move, the last to begin first.
    pub moving: Vec<ThingId>,
    /// What ran into what and has not been told yet, the last one first to be told.
    pub impacts: Vec<crate::physics::Impact>,
    /// The things in each square of the coarse net that the search for contacts uses.
    pub cells: Vec<Vec<ThingId>>,
    /// The pigs among them, in the order they came.
    pub pigs: Vec<ThingId>,
    pub starts: Vec<crate::setup::Start>,
    pub ground: Ground,
    /// Places in the water from which fish can jump.
    pub spots: Vec<crate::makers::Spot>,
    /// Where the wind goes, once something shows it.
    pub wind: Option<i32>,
    /// Grip and bounce of the tile that was touched last.
    pub underfoot: [f32; 2],
    /// A shot was tried since the last step of the physics. Until that is over every question what a body touches lifts it out of the ground:
    /// so a bunker comes up a little while a computer aims with it. As in the original.
    pub is_lifting: bool,
    /// How the pigs are built and move.
    pub figures: Figures,
    /// Where the picture of the ground shows water.
    pub water: Arc<Water>,
    pub random: Random,
    pub battle: Battle,
    pub stage: Stage,
    pub computers: Computers,
    pub clouds: Clouds,
    pub time: Time,
    pub faults: crate::faults::Faults,
    /// For comparisons with a camera that is answered: orders to it are written down as wishes and not carried out.
    pub only_notes: bool,
    /// For comparisons with an original without sound: only loud bursts that are heard shake the picture there.
    pub is_silent: bool,
    pub camera: Camera,
    /// Something is still going on, so the turn cannot end.
    pub busy: bool,
    /// Times in a row somebody asked and found nothing moving.
    pub calm: i32,
    /// What the step wants from parts outside or from functions not written yet, in order.
    pub wishes: Vec<Wish>,
}

/// Movements and skeleton of the pigs, from the files.
#[derive(Debug, Clone)]
pub struct Figures {
    pub movements: Arc<Vec<Vec<Pose>>>,
    pub skeleton: [Bone; BONES],
}

/// The course of the battle, as far as the things ask for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battle {
    /// Turns played.
    pub turn: i32,
    pub sides: i32,
    /// A plane crosses the sky.
    pub has_plane: bool,
    /// Crates that were taken come down again some turns later.
    pub crates_return: bool,
    /// One of this many crates holds a trap, -1 for none.
    pub trap_chance: i32,
    /// Something is under way to the ground.
    pub waits_for_fall: bool,
    /// The word of a map made by lot, to be shown.
    pub code: Option<crate::chance::Code>,
    /// What the speech is doing, by the original's numbers: [`Battle::TALKS`] while somebody talks.
    pub voice: i32,
    /// New mines are talked about.
    pub shows_mines: bool,
    /// Something is shown that is not the pig at play: a guided shot, pigs that come down.
    pub shows_event: bool,
    /// The game for beginners: only simple weapons are in the crates.
    pub simple_weapons: bool,
    /// The training camp, where a sergeant tells what to do.
    pub training: bool,
    pub lesson: Lesson,
    /// Whose turn it is.
    pub player: Player,
    /// The clock of the battle, in hundredths of a second.
    pub clock: i32,
    /// Breath can be seen.
    pub is_cold: bool,
    /// How much health there is: 2 for the usual, 1 for half, 4 for double.
    pub health_scale: i32,
    /// Every pig carries everything. A switch that nothing in the game turns on.
    pub has_everything: bool,
    /// Rounds played, and the one after which those who come back have next to no health.
    pub round: i32,
    pub last_round: Option<i32>,
    /// Number of the map.
    pub mission: i32,
    /// The kind of land the map lies in. Some are cold.
    pub landscape: i32,
    /// Shown one after the other after a shot. Deaths: all, those of others and of the side at play; wounded: all and others.
    pub deaths: [i32; 3],
    pub wounded: [i32; 2],
    /// Somebody can comment.
    pub has_speech: bool,
    /// Points that end the battle, and the round after which it ends.
    pub score_to_win: Option<i16>,
    pub ends_after: Option<i32>,
    pub supplies: Supplies,
    /// Pigs that were blown to pieces: all, those of others and those of the side at play.
    pub blown_up: [i32; 3],
    /// So many bombs that came of one still have smaller bursts than others.
    pub small_bursts: i32,
}

impl Battle {
    pub const TALKS: i32 = 3;

    pub fn talks(&self) -> bool {
        self.voice == Battle::TALKS
    }
}

/// The state of the training camp's teacher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lesson {
    pub part: i32,
    pub hint: bool,
    pub since: i32,
    pub done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Player {
    pub pig: Option<ThingId>,
    pub by_computer: bool,
}

/// The pitch and distance the camera has, kept while it is under water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dive {
    pub is_on: bool,
    pub lift: i16,
    pub lift_before: i16,
}

/// How the camera moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Goes to its target.
    Target,
    /// Stays with the pig whose turn it is.
    Pig,
    /// Behind a bullet, and beside something that was thrown.
    Bullet,
    Throw,
    /// From high above, to choose a place on the ground.
    Above,
    /// Follows a rocket that finds its own way.
    Homing,
    /// Goes round a pig to show it.
    Portrait,
    /// Waits behind the pig before its turn.
    Ready,
    /// Over the battlefield before it begins.
    Overview,
    /// Flies with a shot when the time is up.
    Shot,
    /// Beside a pig that strikes.
    Blow,
    /// One of those that have no name yet.
    Other(i32),
}

impl View {
    pub fn of_number(number: i32) -> View {
        match number {
            0 => View::Target,
            1 => View::Bullet,
            2 => View::Pig,
            3 => View::Portrait,
            4 => View::Ready,
            7 => View::Overview,
            9 => View::Above,
            10 => View::Homing,
            11 => View::Throw,
            16 => View::Shot,
            0x13 => View::Blow,
            other => View::Other(other),
        }
    }

    pub fn number(self) -> i32 {
        match self {
            View::Target => 0,
            View::Bullet => 1,
            View::Pig => 2,
            View::Portrait => 3,
            View::Ready => 4,
            View::Overview => 7,
            View::Above => 9,
            View::Homing => 10,
            View::Throw => 11,
            View::Shot => 16,
            View::Blow => 19,
            View::Other(number) => number,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    /// `place` or the whole battlefield. Volume and pitch out of 100. `sort` is 2 for most shots; what it does is not settled.
    Sound { number: i32, volume: i16, pan: i16, pitch: u8, place: Option<[i16; 3]>, sort: u8 },
    /// A sound a thing makes. It is heard where the thing was when it began.
    SoundFrom { number: i32, volume: i16, pitch: u8, thing: ThingId },
    /// One of the words a pig says about its health, in its own voice.
    Word { pig: ThingId, number: i32, volume: i16 },
    /// The last word of a pig that dies.
    Farewell { pig: ThingId, number: i32 },
    /// What the commentator says about how it goes, and which of his words for that.
    Comment { about: i32, number: i32 },
    /// A piece of music, and what is played after it.
    Music { first: i32, then: i32, at_once: bool },
    /// The next of the waiting messages is shown.
    NextMessage,
    /// All that is heard stops, or goes on.
    HoldSounds(bool),
    /// Whoever speaks falls silent.
    EndSpeech,
    SetVolume { which: Volume, to: i16 },
    /// Only while [`World::only_notes`] says so.
    Camera(Order),
    /// A mark on the ground where something burst.
    Crater { place: [i16; 2], size: i32 },
    /// A cry before it attacks.
    Shout { pig: ThingId, number: i32 },
    /// A sound that goes with a thing.
    SoundOf { number: i32, volume: i16, pitch: u8, thing: ThingId },
    EndSound(i32),
    TuneSound { sound: i32, volume: Option<i32>, pitch: Option<i32> },
    /// The picture through a telescope begins or ends.
    Telescope(bool),
    /// The player's pad shakes.
    Shake { player: usize, pattern: i32 },
    EndShake { player: usize },
    Footprint { place: [i16; 2], heading: i32 },
    /// What the wheels of a vehicle leave where it is now.
    Tracks { vehicle: ThingId },
    /// The smoke or flame on a thing ends.
    EndTrail(ThingId),
    /// Words in the training camp.
    Speech { number: i32 },
    Message { text: Text, time: i32, priority: i32 },
    /// A cloud, flash or fire at a place.
    Burst { number: i32, place: [i16; 3], reach: i32, force: i32, damage: i32 },
    /// The number that rises from what gets or loses health.
    HealthNumber { place: [i16; 3], side: i32, health: i32, is_gain: bool },
    /// Smoke and the like, on a thing or free. The angles say where it goes. What `mark` means is not settled.
    Puff { number: i32, on: Option<ThingId>, offset: [i16; 3], rise: i16, heading: i16, mark: bool },
    /// A tile looks different: by its place along `x` and `z`. `None` is the sign for a mine.
    ShowTile { tile: [u8; 2], picture: Option<u16> },
    /// The words on the screen go.
    EndMessage,
    /// Smoke that goes on by itself comes from a thing, and ends with it.
    Smoke { number: i32, from: ThingId, place: [i16; 3], rise: i16, heading: i16 },
    EndSmoke(ThingId),
    /// The table of points is shown.
    Scores { time: i32, priority: i32 },
    /// The computer's pig brags, by number.
    Brag(i32),
    /// The pig is told to hurry, by number.
    Hurry(i32),
}

/// What the battle asks of the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    LookAt(Option<ThingId>),
    /// At the last burst.
    LookAtBurst,
    /// The way to move by its number in [`crate::camera::way`], and whether it jumps there.
    View { way: i32, at_once: bool },
    /// The view narrows for a gun that is aimed, or goes back to the usual one.
    Narrow(bool),
    /// How far away it goes.
    Distance(i16),
    /// The telescope shows things as they are again.
    EndZoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volume {
    All,
    Effects,
}

/// A text of the game, by number, with what is put into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    Plain(i32),
    /// A name and how many of it.
    Times(i32, i32),
    /// A text with a number in it.
    With(i32, i32),
    /// The thief's hands are empty: nobody is there, or nothing is in the pockets.
    OutOfReach,
    NothingToSteal,
}

impl World {
    pub fn new(ground: Ground) -> World {
        World {
            things: Vec::new(),
            order: Vec::new(),
            pickups: Vec::new(),
            moving: Vec::new(),
            impacts: Vec::new(),
            pigs: Vec::new(),
            starts: Vec::new(),
            figures: Figures { movements: Arc::default(), skeleton: [Bone { parent: 0, place: [0; 3] }; BONES] },
            cells: vec![Vec::new(); crate::thing::CELLS + 1],
            ground,
            spots: Vec::new(),
            wind: None,
            underfoot: [0.1, 0.8],
            is_lifting: false,
            water: Arc::default(),
            random: Random::default(),
            battle: Battle { trap_chance: -1, health_scale: 2, ..Battle::default() },
            stage: Stage::default(),
            computers: Computers::default(),
            time: Time::default(),
            faults: Default::default(),
            clouds: Clouds::default(),
            only_notes: false,
            is_silent: false,
            camera: Camera::default(),
            busy: false,
            calm: 0,
            wishes: Vec::new(),
        }
    }

    pub fn add(&mut self, thing: Thing) -> ThingId {
        let id = ThingId(self.things.len() as u32);
        match thing.kind {
            Kind::Pickup(_) => self.pickups.push(id),
            Kind::Pig(_) => self.pigs.push(id),
            _ => {}
        }
        self.things.push(Some(thing));
        self.order.push(id);
        id
    }

    /// Puts a thing at a given number, for worlds that are read from somewhere. The lists are the caller's.
    pub fn put(&mut self, id: ThingId, thing: Option<Thing>) {
        let at = id.0 as usize;
        if self.things.len() <= at {
            self.things.resize_with(at + 1, || None);
        }
        self.things[at] = thing;
    }

    pub fn remove(&mut self, id: ThingId) {
        self.things[id.0 as usize] = None;
        for list in [&mut self.order, &mut self.pickups, &mut self.pigs, &mut self.moving].into_iter().chain(&mut self.cells) {
            list.retain(|&other| other != id);
        }
    }

    pub fn exists(&self, id: ThingId) -> bool {
        self.things.get(id.0 as usize).is_some_and(Option::is_some)
    }

    /// The thing of this name. Asking for one that is gone is a fault of ours.
    #[track_caller]
    pub fn thing(&self, id: ThingId) -> &Thing {
        self.things[id.0 as usize].as_ref().expect("a thing that is gone")
    }

    #[track_caller]
    pub fn thing_mut(&mut self, id: ThingId) -> &mut Thing {
        self.things[id.0 as usize].as_mut().expect("a thing that is gone")
    }

    pub fn wish(&mut self, wish: Wish) {
        if let Wish::Sound { number: 0xc | 0xd, place: Some(place), .. } = wish {
            self.shake_camera(place);
        }
        self.begin_line(&wish);
        if !self.only_notes {
            self.make_effect(&wish);
        }
        self.wishes.push(wish);
    }

    fn make_effect(&mut self, wish: &Wish) {
        match *wish {
            Wish::Puff { number, on, offset, rise, heading, mark } => {
                clouds::puff(self, number, on, offset, rise, heading, mark);
            }
            Wish::Smoke { number, place, rise, heading, .. } => {
                clouds::smoke(self, number, place, rise, heading);
            }
            Wish::HealthNumber { place, side, health, is_gain } => clouds::number(self, place, side, health, is_gain),
            Wish::EndTrail(on) => clouds::end_trail(self, on),
            _ => {}
        }
    }

    /// The loud bursts shake the picture, the nearer the more. The original does it only if there is sound and one of its voices
    /// is free, and it draws numbers of the battle for it. So that a battle can be repeated it is always done here.
    fn shake_camera(&mut self, place: [i16; 3]) {
        const FADES: i32 = 2;
        if self.only_notes || self.is_silent {
            return;
        }
        let away = crate::angles::distance(place, self.camera.place);
        let strength = (10_000 - (away.wrapping_mul(away) / 0x68dc).min(10_000)) / 100 / 2;
        camera::shake(self, strength.max(1), FADES);
    }

    pub fn sound_at(&mut self, number: i32, volume: i16, pitch: u8, place: [i16; 3]) {
        self.wish(Wish::Sound { number, volume, pan: 0, pitch, place: Some(place), sort: 0 });
    }

    fn order(&mut self, order: Order, carry_out: impl FnOnce(&mut World)) {
        if self.only_notes { self.wish(Wish::Camera(order)) } else { carry_out(self) }
    }

    pub fn look_at(&mut self, thing: Option<ThingId>) {
        self.order(Order::LookAt(thing), |world| camera::look_at(world, thing));
    }

    /// `at_once`: the camera jumps there.
    pub fn view(&mut self, view: View, at_once: bool) {
        let way = view.number();
        self.order(Order::View { way, at_once }, |world| camera::take_view(world, way, at_once));
    }

    pub fn narrow(&mut self, on: bool) {
        self.order(Order::Narrow(on), |world| world.camera.narrow(on));
    }

    pub fn set_distance(&mut self, distance: i16) {
        self.order(Order::Distance(distance), |world| world.camera.set_distance(distance));
    }

    pub fn end_zoom(&mut self) {
        self.order(Order::EndZoom, |world| world.camera.set_zoom(0));
    }

    pub fn look_at_burst(&mut self) {
        self.order(Order::LookAtBurst, |world| {
            let is_burst = |id: &ThingId| matches!(world.thing(*id).kind, crate::thing::Kind::Effect(_));
            let last = world.order.iter().copied().rev().find(is_burst);
            camera::look_at(world, last);
        });
    }

    /// A burst is seen, and if it is one of those that do harm, it does so in its first step.
    pub fn burst(&mut self, number: i32, place: [i16; 3], reach: i32, force: i32, damage: i32) {
        self.wish(Wish::Burst { number, place, reach, force, damage });
        if !self.only_notes {
            clouds::burst(self, number, place, reach, force, damage);
        }
    }

    /// Who speaks, by the numbers of [`Battle::voice`], and which pig.
    pub fn tell_speaker(&mut self, voice: i32, speaker: Option<ThingId>) {
        self.battle.voice = voice;
        for i in 0..self.pigs.len() {
            let id = self.pigs[i];
            crate::pig::pig_mut(self, id).speaks = Some(id) == speaker;
        }
    }

    /// Whoever begins a line speaks from that moment on, and whoever spoke before is interrupted. Pigs are silent while the sergeant or
    /// the commentator speaks. When a line is over the battle is told, see [`World::tell_speaker`].
    fn begin_line(&mut self, wish: &Wish) {
        const PIG: i32 = 1;
        const SERGEANT: i32 = 2;
        /// So many nations have words of their own.
        const NATIONS: u8 = 6;
        let (voice, speaker) = match *wish {
            Wish::EndSpeech => (0, None),
            _ if !self.battle.has_speech => return,
            Wish::Speech { .. } => (SERGEANT, None),
            Wish::Comment { .. } | Wish::Hurry(_) => (Battle::TALKS, None),
            Wish::Word { pig, .. } | Wish::Shout { pig, .. } | Wish::Farewell { pig, .. } => {
                if self.battle.voice > PIG {
                    return;
                }
                if crate::pig::pig_mut(self, pig).voice < NATIONS { (PIG, Some(pig)) } else { (0, None) }
            }
            _ => return,
        };
        self.tell_speaker(voice, speaker);
    }

    /// One of the commentator's eight lines about something, by lot.
    pub fn comment_by_lot(&mut self, about: i32) {
        const LINES: i32 = 8;
        // Without speech nothing is drawn either.
        let number = if self.battle.has_speech { self.random.below(LINES) + 1 } else { 1 };
        self.wish(Wish::Comment { about, number });
    }

    /// A thing has begun a sound, by its number, or its last one is over. The battle asks for it: a pig that groans does not groan
    /// again.
    pub fn tell_sound(&mut self, thing: ThingId, sound: Option<i32>) {
        if !self.exists(thing) {
            return;
        }
        match &mut self.thing_mut(thing).kind {
            Kind::Pig(pig) => pig.sound = sound,
            Kind::Vehicle(vehicle) if vehicle.flight.is_some() => vehicle.sound = sound,
            Kind::Ammunition(shot) => shot.sound = sound,
            // Which of the two motors has begun is not said: the one that runs and has no sound yet. A motor ends its own sound.
            Kind::Vehicle(crate::vehicle::Vehicle { motors, .. }) | Kind::Building(crate::vehicle::Building { motors, .. }) => {
                let Some(motor) = motors.iter_mut().find(|motor| motor.sound.is_none() && motor.runs_for <= 25 && sound.is_some()) else { return };
                motor.sound = sound;
            }
            _ => {}
        }
    }

    /// Puts the camera back on the pig whose turn it is, if it looks at this thing.
    pub fn look_away_from(&mut self, id: ThingId) {
        if self.camera.looks_at() == Some(id) {
            self.view(View::Pig, false);
            self.look_at(None);
        }
    }

    /// Whether nothing has moved for so many questions in a row.
    pub fn is_calm(&mut self, questions: i32) -> bool {
        self.calm = if questions == 0 || !self.moving.is_empty() { 0 } else { self.calm + 1 };
        let is_calm = self.calm > 0 && self.calm >= questions;
        if is_calm {
            self.calm = 0;
        }
        is_calm
    }

    /// The computer's plan may be worth nothing after this.
    pub fn disturb_computer(&mut self) {
        if let Some(computer) = self.stage.players.get_mut(self.stage.at_play).and_then(|seat| seat.computer.as_mut()) {
            (computer.goal_is_gone, computer.goal) = (true, None);
        }
    }

    /// Whether there is water at a place of the ground.
    pub fn is_water(&self, x: i16, z: i16) -> bool {
        let tile = self.ground.tile(x, z);
        tile.water && self.water.is_at(&tile, x, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{Body, Shape};
    use crate::pig::{pig_mut, Pig};

    #[test]
    fn who_speaks() {
        let mut world = World::new(Ground { heights: vec![0; 64 * 64], tiles: vec![Default::default(); 64 * 64] });
        let [first, second, silent] = [0, 1, 6].map(|voice| {
            let pig = world.add(Thing::new(0, Kind::Pig(Pig { voice, ..Pig::default() }), Body::stiff(60.0, Shape::Ball { radius: 100.0 })));
            if !world.pigs.contains(&pig) {
                world.pigs.push(pig);
            }
            pig
        });
        let word = |pig| Wish::Word { pig, number: 1, volume: 100 };
        let speak = |world: &mut World, wish: Wish| {
            world.wish(wish);
            (world.battle.voice, [first, second, silent].into_iter().find(|&pig| pig_mut(world, pig).speaks))
        };
        world.battle.has_speech = false;
        assert_eq!(speak(&mut world, word(first)), (0, None));
        let row = world.random;
        world.comment_by_lot(7);
        assert_eq!((world.random, world.battle.voice), (row, 0));
        world.battle.has_speech = true;
        assert_eq!(speak(&mut world, word(first)), (1, Some(first)));
        assert_eq!(speak(&mut world, Wish::Shout { pig: second, number: 1 }), (1, Some(second)));
        assert_eq!(speak(&mut world, word(silent)), (0, None), "interrupted by one without words");
        world.comment_by_lot(7);
        assert_ne!(world.random, row);
        assert_eq!(speak(&mut world, word(first)), (Battle::TALKS, None));
        assert_eq!(speak(&mut world, Wish::Speech { number: 1 }), (2, None));
        assert_eq!(speak(&mut world, Wish::EndSpeech), (0, None));
    }
}
