//! Pigs: what they are and carry, how they feel, what they have in hand.

use crate::bones::Stance;
use crate::motion::{Act, Beats, Face, Leap};
use crate::room::Side;
use crate::thing::Kind;
use crate::world::{ThingId, World};
use crate::{motion, weapons};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pig {
    /// Number of its name, as a text.
    pub name: i32,
    /// The nation it fights for, not the place of its player in the row: that is `owner`.
    pub side: i32,
    pub load: Load,
    /// Points for promotion.
    pub points: i16,
    pub by_computer: bool,
    pub rank: i32,
    pub ailments: Ailments,
    /// Runs from something about to burst.
    pub afraid: bool,
    /// What it is doing, by the original's numbers: [`Pig::DEAD`] and so on. The others are not settled.
    pub state: i32,
    /// Which of the players it belongs to.
    pub owner: Option<usize>,
    /// Health of its rank, how fast it walks, and grip and bounce of its body in 4096ths.
    pub most_health: i32,
    pub speed: i32,
    pub firmness: [u16; 2],
    /// Whose way of speaking it has; `voice` is one of those in it.
    pub speaker: u8,
    /// The state it goes back to.
    pub state_after: i32,
    /// The place of its side it came back to life at.
    pub start: Option<usize>,
    /// What it could get into from where it stands.
    pub near_vehicle: Option<ThingId>,
    pub near_building: Option<ThingId>,
    /// What it has done in this battle, and as which of its side it left.
    pub record: Record,
    pub left_as: u8,
    /// Health it lost since somebody last looked.
    pub pain: i32,
    /// Steps until it is over, once it is dying.
    pub dies_in: i16,
    /// The vehicle or building it is in.
    pub inside: Option<ThingId>,
    /// Steps its own shot still flies through it.
    pub open_for: i16,
    /// Hangs on its parachute.
    pub floats: bool,
    /// Has just pulled it, comes down on it, and puts it away.
    pub opens_chute: bool,
    pub comes_down: bool,
    pub folds_chute: bool,
    pub leap: Leap,
    /// Is thrown through the air by a blow.
    pub is_carried: bool,
    /// Turns over in the air.
    pub tumbles: bool,
    /// Stands on the ground itself and not on some thing.
    pub on_ground: bool,
    /// How it stands, and the times its movements have run: a picture lasts `pace` of them.
    pub stance: Stance,
    pub legs: Run,
    pub trunk: Run,
    /// The movements it was told to make, and how often the one of the legs has been made.
    pub act: Act,
    pub acted: i32,
    pub trunk_act: Act,
    pub beats: Beats,
    /// Beats of the trunk's movement that were heard.
    pub trunk_heard: i32,
    /// Times of the movement in which it gets in or out between which the pig is moved.
    pub passage: [i16; 2],
    pub face: Face,
    /// Its eyes are closed, for so many steps; and steps until the mouth looks different, -1 while nobody speaks.
    pub blinks: bool,
    pub blinks_for: u8,
    pub mouth_for: i8,
    /// What its eyes do when nothing else moves them.
    pub usual_eyes: u8,
    /// Is saying something, so that the mouth belongs to the words.
    pub speaks: bool,
    pub next_word: u8,
    /// What it has in hand: a weapon by its number, how many shots there are, the model that shows it.
    pub weapon: i32,
    pub shots: i32,
    pub holds: i32,
    pub has_drawn: bool,
    pub can_aim: bool,
    pub is_firing: bool,
    /// Gathers strength for a shot, or goes on firing.
    pub charges: bool,
    pub keeps_firing: bool,
    /// Steps it has been waiting for its turn to do something.
    pub waits_for: i32,
    /// What the keys tell it: 1 and 2 forward and back, [`Pig::TURNS`], and more.
    pub told: u8,
    /// The same in the step before.
    pub told_before: u8,
    pub turned_by: i32,
    pub walked_by: i32,
    pub backed_by: i32,
    pub jumps: i32,
    pub crept_by: i32,
    pub waded_by: i32,
    /// The next step ahead leads into nothing.
    pub way_is_free: bool,
    /// Steps since its last jump, and since it last climbed on something.
    pub jumped_ago: i32,
    pub climbed_ago: u8,
    /// The side it slips past something, and steps in which only the other one had room.
    pub dodges: Option<Side>,
    pub dodged_in_vain: u8,
    /// Steps it has been in the water, or sliding down a wall.
    pub swims_for: i32,
    pub slides_for: i32,
    pub is_disguised: bool,
    pub disguise: Option<ThingId>,
    /// Where it looks, in the game's steps, and how it aims.
    pub looks: i32,
    pub rise: i32,
    /// Where its rocket is to go.
    pub target: [i16; 3],
    /// Strength of its shot, in 4096ths.
    pub strength: i32,
    /// The movement it was told to make is finished.
    pub has_finished: bool,
    /// What its parachute does, 0 for none.
    pub chute: i32,
    /// Which of the pigs' voices it has.
    pub voice: u8,
    /// The shot of this turn, while it flies.
    pub shot: Option<ThingId>,
    /// A number the map gives to a few.
    pub number: u16,
    /// Stays near a tile.
    pub guards: Option<Guard>,
    /// What the nine tiles around it look like without the signs its nose puts there, those with the smallest `x` first in each row.
    pub tiles_around: [u16; 9],
    /// Begins the battle inside the nearest building.
    pub sheltered: bool,
    /// Was hit in this blow already, by so many pellets of this shot, and by which gases in this use of a weapon.
    pub was_struck: bool,
    pub pellets: u8,
    pub gases: u8,
    /// Steps since its last bump was heard.
    pub quiet_for: u8,
    /// Grows with blows and running, sinks at rest.
    pub strain: i32,
    /// Turned by so much in every step of a tumble.
    pub spins: i32,
    /// Steps a burst has lasted, and until the weapon does what it does.
    pub fired_for: i32,
    pub fires_in: u8,
    /// The last thing it met was the ground.
    pub touches_ground: bool,
    /// In this turn.
    pub mines_laid: i8,
    /// The sound it makes itself.
    pub sound: Option<i32>,
    /// Where the plane comes from that it calls.
    pub target_heading: i16,
    /// Turns to the one at play and nods, once.
    pub greets: bool,
    pub has_greeted: bool,
    /// How far the greeting has got, 0 to 3.
    pub greeting: i32,
    pub next_shout: u8,
    pub next_farewell: u8,
    /// On its way to dry land it turns first.
    pub has_turned: bool,
    /// The camera has seen that it dies.
    pub death_is_shown: bool,
    /// Its way in each step while it gets into something or out of it.
    pub climbs_by: [i16; 3],
    /// Turns it has passed in a row, and what it was given for that.
    pub passes: i16,
    pub gifts: i16,
    pub weapons_used: i16,
    /// Turns it has had, and the turn from which it goes back to its post when it is weak.
    pub turns: i32,
    pub goes_home_from: i16,
    /// What the computer could do nothing about, and how often in a row.
    pub tried: Option<ThingId>,
    pub tries: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub time: i32,
    pub pace: i32,
}

impl Default for Run {
    fn default() -> Self {
        Run { time: 0, pace: 1 }
    }
}

impl Run {
    pub fn picture(self) -> usize {
        (self.time / self.pace) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guard {
    pub tile: [u8; 2],
}

impl Pig {
    pub const TURNS: u8 = 4;

    pub const DEAD: i32 = 1;
    /// Runs out of the water.
    pub const FLEES: i32 = 2;
    pub const ABOARD: [i32; 2] = [3, 4];
    pub const FALLS: i32 = 5;
    pub const DIES: i32 = 6;
    pub const LEAVES: i32 = 7;
    /// Out of the battle for good.
    pub const GONE: i32 = 8;

    /// The rank of spies, who have faces of their own, and the side that wears masks.
    pub const SPY: i32 = 4;
    pub const MASKED: i32 = 6;

    /// Stands for the parachute among what a pig wears.
    pub const OPEN_CHUTE: i32 = 0x18;
    /// And the pack that lets it fly.
    pub const ROCKET_PACK: i32 = 0x19;

    /// Fit for a turn.
    pub fn can_act(&self, dead_return: bool) -> bool {
        (self.state != Pig::DEAD || dead_return) && self.ailments.sorts & Ailments::STUNNED == 0
    }

    /// Ranks that find mines.
    pub fn finds_mines(&self) -> bool {
        matches!(self.rank, 4..=7 | 14)
    }
}

/// What a pig has done, in 128ths of health and in pigs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Record {
    pub hurt: i32,
    pub hurt_own: i32,
    pub killed: u8,
    pub killed_own: u8,
    /// Since it last came to life.
    pub killed_in_life: u8,
    /// The most in one life.
    pub most_killed: u8,
    /// Damage to things.
    pub broken: i32,
}

/// What gas and the like do to a pig for some turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ailments {
    /// [`Ailments::STUNNED`] and so on. The other bits are not settled.
    pub sorts: u8,
    /// Steps it still shows.
    pub shows_for: i16,
    pub ends: bool,
    /// The turn it was stunned in, and turns it has missed since.
    pub stunned_since: i32,
    pub stunned_turns: i8,
}

impl Ailments {
    /// Loses its next turn.
    pub const STUNNED: u8 = 2;
    /// Has breathed the gas of swine fever; the name is ours.
    pub const MAD: u8 = 4;
    /// Loses health in every turn.
    pub const POISONED: u8 = 8;
}

#[track_caller]
pub fn pig_mut(world: &mut World, id: ThingId) -> &mut Pig {
    match &mut world.thing_mut(id).kind {
        Kind::Pig(pig) => pig,
        other => panic!("not a pig: {other:?}"),
    }
}

/// What a pig is in, as long as that is there: one that is on its way out goes on when the building breaks behind it.
pub fn shell(world: &World, id: ThingId) -> Option<ThingId> {
    let Kind::Pig(pig) = &world.thing(id).kind else { return None };
    pig.inside.filter(|&shell| world.exists(shell))
}

/// The same for one that sits in it.
pub fn seat(world: &World, id: ThingId) -> Option<ThingId> {
    let Kind::Pig(pig) = &world.thing(id).kind else { return None };
    shell(world, id).filter(|_| Pig::ABOARD.contains(&pig.state))
}

/// The pig's own shot has left it: from now on it can be hit again, or the thing it sits in.
pub fn become_solid(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if matches!(pig.state, Pig::DEAD | 7 | 8) {
        return;
    }
    pig.open_for = 0;
    let shell = if Pig::ABOARD.contains(&pig.state) { shell(world, id) } else { Some(id) };
    if let Some(shell) = shell {
        world.thing_mut(shell).body.hollow = false;
    }
}

/// The gas is gone. Whether it still shows on somebody; the camera looks at the last one.
pub fn end_effects(world: &mut World) -> bool {
    let mut shows = false;
    for id in world.pigs.clone() {
        let ailments = &mut pig_mut(world, id).ailments;
        ailments.ends = true;
        if ailments.shows_for > 0 {
            shows = true;
            world.look_at(Some(id));
        }
    }
    shows
}

/// What a pig carries: weapons and skills, each with how many are left.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Load(pub Vec<Item>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub weapon: i32,
    /// [`Item::ENDLESS`] when it never runs out.
    pub count: i32,
    pub usable: bool,
}

impl Item {
    pub const ENDLESS: i32 = -1;
    /// More of one kind are not carried.
    const MOST: i32 = 99;
}

impl Load {
    /// Kinds of things a pig can carry.
    pub const ROOM: usize = 15;

    /// In the order of the weapons' numbers, no more than 99 of each.
    pub fn sort(&mut self) {
        self.0.retain(|item| item.weapon != 0);
        // Of two equal numbers the later one comes first.
        self.0.reverse();
        self.0.sort_by_key(|item| item.weapon);
        for item in &mut self.0 {
            item.count = item.count.min(Item::MOST);
        }
    }
}

/// The sound of something taken up.
pub fn sound_of_taking(world: &mut World, pig: ThingId) {
    let place = world.thing(pig).place();
    world.sound_at(0x5e, 50, 100, place);
}

/// Gives a pig health, in 128ths, and cures it.
pub fn heal(world: &mut World, id: ThingId, health: i32) {
    let thing = world.thing_mut(id);
    let place = thing.place();
    let Kind::Pig(pig) = &mut thing.kind else { panic!("only pigs are healed") };
    let was_ill = std::mem::take(&mut pig.ailments).sorts != 0;
    let side = pig.side;
    if health > 0 {
        thing.health += health;
        world.wish(crate::world::Wish::HealthNumber { place, side, health: health >> 7, is_gain: true });
    } else if !was_ill {
        return;
    }
    world.sound_at(0x53, 100, 100, place);
}

/// Whether it can move its weapon now.
pub(crate) fn can_move_aim(world: &mut World, id: ThingId) -> bool {
    /// The movements that take weapons out and put them away.
    const DRAWS: std::ops::RangeInclusive<usize> = 0xc..=0x12;
    let is_paused = world.stage.state == crate::stage::State::Paused;
    let pig = pig_mut(world, id);
    let has_it = match pig.weapon {
        0 | 0x40 => false,
        ROCKET => pig.chute == Pig::ROCKET_PACK,
        weapon => weapons::hold(weapon).model == 0 || pig.holds != 0,
    };
    !is_paused && pig.state != Pig::FALLS && !pig.leap.lands && !pig.is_carried && has_it && pig.slides_for < 1 && pig.swims_for < 1
        && !pig.trunk_act.movement.is_some_and(|movement| DRAWS.contains(&movement)) && !pig.charges && !pig.is_firing
}

const ROCKET: i32 = 0x32;

/// Aims higher or lower.
pub fn aim(world: &mut World, id: ThingId, by: i32) {
    if can_move_aim(world, id) {
        aim_anyway(world, id, by, false);
    }
}

/// Brings the arms back to where the aim is, whatever the pig does.
pub fn renew_aim(world: &mut World, id: ThingId) {
    aim_anyway(world, id, 0, true);
}

/// Weapons that are thrown or lie on the shoulder: the arms do not follow the aim.
pub(crate) fn is_aimed_without_arms(weapon: i32) -> bool {
    matches!(weapon, 0x13..=0x1b | 0x21 | ROCKET)
}

fn aim_anyway(world: &mut World, id: ThingId, by: i32, anyway: bool) {
    /// Straight up, nearly.
    const STEEP: i32 = 0x3ff;
    const LOB: i32 = 0x200;
    let pig = pig_mut(world, id);
    let weapon = pig.weapon;
    pig.rise = i32::from((pig.rise + by) as i16).clamp(-STEEP, STEEP);
    pig.rise = match weapon {
        ROCKET | 0x1c | 0x10 => pig.rise.max(LOB),
        3 | 5 => 0,
        _ => pig.rise,
    };
    let rise = pig.rise;
    if let Some(shell) = seat(world, id) {
        return crate::vehicle::aim(world, shell, by);
    }
    let pig = pig_mut(world, id);
    if pig.has_drawn && pig.can_aim {
        if !is_aimed_without_arms(weapon) {
            let raises = Some(weapons::hold(weapon).raises);
            motion::start_trunk(world, id, Act { movement: raises, at: (0x400 - rise) * 2, times: 1, step: 1 });
        } else if anyway {
            motion::start_trunk(world, id, Act::NONE);
        }
    } else {
        pig.rise = 0;
        if anyway {
            motion::start_trunk(world, id, Act::NONE);
        }
    }
}

/// Puts a weapon into its hands by number, without taking it out yet, and looks how many shots there are.
pub fn take_weapon(world: &mut World, id: ThingId, weapon: i32) {
    let shots_in = |load: &Load| load.0.iter().rev().find(|item| item.weapon == weapon).map(|item| item.count);
    let pig = pig_mut(world, id);
    pig.weapon = weapon;
    pig.shots = shots_in(&pig.load).unwrap_or(0);
    if weapon == 0 {
        pig.shots = 0;
        return;
    }
    if let Some(shell) = seat(world, id) {
        let shots = match &world.thing(shell).kind {
            Kind::Vehicle(vehicle) => shots_in(&vehicle.load),
            Kind::Building(building) => shots_in(&building.load),
            _ => None,
        };
        if let Some(shots) = shots {
            pig_mut(world, id).shots = shots;
        }
    }
}

/// Takes the weapon out, or puts it away.
pub fn draw(world: &mut World, id: ThingId, out: bool) {
    let pig = pig_mut(world, id);
    if pig.has_drawn == out {
        return;
    }
    let hold = weapons::hold(pig.weapon);
    let weapon = pig.weapon;
    (pig.has_drawn, pig.is_firing) = (out, false);
    if pig.state == 0 && pig.swims_for <= 0 {
        let draws = Act { movement: hold.draws, ..Act::once(0) };
        if out {
            (pig.holds, pig.chute) = (0, 0);
            pig.rise = if matches!(weapon, 6..=0x12 | 0x2d | 0x2e) { 0 } else { 0x200 };
            motion::start_trunk(world, id, draws);
        } else {
            pig.rise = 0;
            motion::start_trunk(world, id, Act { at: 0xfff, step: -1, ..draws });
        }
        return;
    }
    // Without a movement: it sits, swims or lies.
    let shell = seat(world, id);
    let pig = pig_mut(world, id);
    if out {
        (pig.holds, pig.can_aim) = (hold.model, hold.lets_aim);
        if weapon == ROCKET {
            pig.chute = Pig::ROCKET_PACK;
        }
        if !hold.lets_aim {
            return;
        }
        if !is_aimed_without_arms(weapon) {
            aim(world, id, 0);
        }
    } else {
        (pig.holds, pig.can_aim, pig.chute) = (0, false, 0);
        motion::start_trunk(world, id, Act::NONE);
        if world.battle.player.pig == Some(id) {
            world.drop_weapon();
        }
    }
    if let Some(shell) = shell {
        crate::vehicle::set_aim(world, shell, out, weapon);
    }
}
