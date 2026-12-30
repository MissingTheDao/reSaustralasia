//! The course of a battle: whose turn it is, what the keys do in it, when it is over. One call for every step.
//!
//! Playing over a network is not in here.

use crate::aftermath::Comments;
use crate::computer::Computer;
use crate::motion::gesture;
use crate::pause::Pause;
use crate::pickup;
use crate::pig::{pig_mut, Pig};
use crate::{bursts, use_weapon, weapons};
use crate::world::{Battle, Player, Text, ThingId, View, Wish, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// The camera goes round, and one can begin or leave.
    Opening,
    GetReady,
    Over,
    /// None of the side's pigs can do anything.
    NobodyFit,
    NextPlayer,
    SelectPig,
    Normal,
    /// Goes back to the state before in the next step.
    Resumes,
    Paused,
    FreeCamera,
    SkillMenu,
    /// Until a movement of the pig is finished.
    Waits,
    RunAway,
    /// Until nothing moves any more.
    Settles,
    SettlesAfterDeath,
    PigDies,
    PigHurt,
    Left,
    Decided,
    DemoEnds,
    Quit,
}

/// What a step of the battle means for the program around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    GoesOn,
    /// The things stand still in this step.
    Frozen,
    Ends(State),
}

impl State {
    fn outcome(self) -> Outcome {
        match self {
            State::NextPlayer | State::Resumes | State::Paused | State::FreeCamera => Outcome::Frozen,
            State::Left | State::Decided | State::DemoEnds | State::Quit => Outcome::Ends(self),
            _ => Outcome::GoesOn,
        }
    }
}

/// Keys as the players give them, one bit each.
pub mod keys {
    pub const FORWARD: u32 = 1;
    pub const BACK: u32 = 2;
    pub const LEFT: u32 = 4;
    pub const RIGHT: u32 = 8;
    /// The same two in a list.
    pub const UP: u32 = LEFT;
    pub const DOWN: u32 = RIGHT;
    pub const PUT_AWAY: u32 = 0x10;
    pub const ACTION: u32 = 0x20;
    pub const JUMP: u32 = 0x40;
    pub const MENU: u32 = 0x80;
    pub const AIM_DOWN: u32 = 0x400;
    pub const AIM_UP: u32 = 0x800;
    pub const CAMERA: u32 = 0x1100;
    pub const START: u32 = 0x4000;
    pub const SELECT: u32 = 0x8000;
    pub const AIM: u32 = 0x1_0000;
    /// A weapon was chosen; its number is in the upper eight bits.
    pub const WEAPON: u32 = 0x2_0000;
    /// All that count as keys of a person.
    pub const HUMAN: u32 = 0xffff;
    /// What other people at the same machine can press in a turn that is not theirs.
    pub const OTHERS: u32 = 0x3fff;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Keys {
    pub now: u32,
    pub before: u32,
}

impl Keys {
    pub(crate) fn holds(self, key: u32) -> bool {
        self.now & key != 0
    }

    pub(crate) fn pressed(self, key: u32) -> bool {
        self.now & key != 0 && self.before & key == 0
    }

    /// Any key but start.
    fn any(self) -> bool {
        self.now != 0 && self.now & keys::START == 0
    }
}

/// A key for "begin" or "leave" in the opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Begin,
    Leave,
}

/// How the clock of a turn runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Usual,
    Half,
    Double,
}

/// Times in hundredths of a second. Those that end in `since` are readings of the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub state: State,
    pub before: State,
    /// Where [`State::Resumes`] goes back to.
    pub interrupted: State,
    pub started: bool,
    pub choice: Choice,
    pub keys: Keys,
    /// Of the people who are not at play.
    pub others: Keys,
    /// Where the stick is held: to the side, back, nothing, down, a byte each with a sign.
    pub stick: u32,
    pub stick_before: u32,
    pub pause: Pause,
    /// How loud everything is and the effects among it, out of 100. See [`crate::world::Volume`].
    pub volumes: [i16; 2],
    /// How fast a key works that has been held for some time.
    pub turn_speed: i32,
    pub aim_speed: i32,
    pub pan_speed: i32,
    /// Steps the player has looked through a sight. The hand gets calmer.
    pub sight_for: i32,
    pub menu_cursor: [i32; 2],
    /// Steps since each kind of far noise was heard.
    pub quiet_for: [i16; 3],
    pub players: Vec<Seat>,
    pub at_play: usize,
    /// The person at this machine, when only one plays.
    pub person: Option<usize>,
    pub paused_by: Option<usize>,

    pub clock_before: i32,
    /// Read by nothing found so far, but it stands still with the others.
    pub waited_since: i32,
    pub turn_since: i32,
    pub turn_time: i32,
    pub turn_time_used: i32,
    pub turn_length: i32,
    pub next_turn_length: i32,
    pub usual_turn_length: i32,
    pub pace: Pace,
    pub state_since: i32,
    pub choice_since: i32,
    pub menu_since: i32,
    pub portrait_since: i32,
    pub death_since: i32,
    pub hurt_since: i32,
    pub flight_since: i32,
    pub battle_since: i32,

    pub start_wait: i32,
    pub over_wait: i32,
    pub nobody_wait: i32,
    pub ready_wait: i32,
    pub select_length: i32,
    pub death_length: i32,
    pub hurt_length: i32,
    pub flight_length: i32,
    /// Seconds a demo lasts, and the steps of it so far.
    pub demo: Option<i32>,
    pub demo_steps: i32,

    pub begins_turn: bool,
    pub time_is_up: bool,
    /// The player chooses which pig is at play.
    pub chooses_pig: bool,
    /// Pigs still come down before the first turn.
    pub pigs_float: bool,
    /// Weapon in hand, 0 for none, and whether the pig has it out.
    pub weapon: i32,
    pub is_drawn: bool,
    /// Strength of the shot while the key is held, 0 when nothing builds up. The pig cannot do anything else meanwhile.
    pub charge: u32,
    pub mines_laid: i8,
    /// Planes were called in this turn.
    pub planes_called: bool,
    pub comments: Comments,
    /// The table of points was shown in this round.
    pub scores_shown: bool,
    pub winners: [bool; 8],
    /// Rounds a demo lasts.
    pub demo_rounds: Option<i32>,
    /// The weapons to choose from.
    pub menu: [use_weapon::Entry; use_weapon::LINES],
    /// Has something to finish with the weapon before the turn can end.
    pub is_firing: bool,
    /// The list of weapons is open.
    pub menu_is_open: bool,
    pub aims: bool,
    /// The computer or a menu holds the turn.
    pub is_held: bool,
    /// The camera flies by itself: for a weapon that looks from above, or for a view of the whole map.
    pub flies_for_weapon: bool,
    pub flies_over_map: bool,
    pub waits_for_movement: bool,
    pub waits_to_run: bool,
    pub waits_to_settle: bool,
    pub shows_shot: bool,
    pub waits_for_next: bool,
    /// The sound of the last seconds: its number once it runs, and how loud it is.
    pub alarm: Option<i32>,
    pub alarm_volume: i32,
    pub was_hurried: bool,
    pub hurry: i8,
    /// How often the training camp has complained about the time.
    pub late_lesson: i32,
    pub victim: Option<ThingId>,
    /// How the camera moved before it went up to choose a target, and how far it has gone.
    pub view_before: i32,
    pub climb: i16,
}

/// One of those who play.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seat {
    pub by_computer: bool,
    pub pig: Option<ThingId>,
    pub last_pig: Option<ThingId>,
    /// The next thing the computer brags with.
    pub brag: i8,
    /// Pigs that have left the battle, and points where the dead come back.
    pub lost: u8,
    pub score: i32,
    /// The nation it leads, once a pig has said which.
    pub nation: Option<i32>,
    /// The pad it is played with.
    pub pad: i16,
    /// The health of its living pigs together.
    pub health: i32,
    /// Which of its nation's words come next.
    pub next_cheer: i8,
    pub next_complaint: i8,
    /// What it thinks, if it is a computer.
    pub computer: Option<Box<Computer>>,
}

/// Parts of the battle's course that are not written yet. Each may change the stage, and most give back the state that
/// follows, as the originals do.
pub trait Parts {
    /// The keys of a player. `is_moving`: those that move the pig count.
    fn keys(&mut self, world: &mut World, player: usize, is_moving: bool) -> u32;
    /// The start key was pressed.
    fn pause(&mut self, world: &mut World, by_other: bool) -> State;
    fn begin_battle(&mut self, world: &mut World);
    fn next_turn(&mut self, world: &mut World);
    /// Its clock begins anew.
    fn clear_menu(&mut self, world: &mut World);
    fn weapon_chosen(&mut self, world: &mut World);
    fn begin_turn_of(&mut self, world: &mut World, pig: ThingId);
    fn next_pig(&mut self, world: &mut World, player: usize) -> ThingId;
    fn select_pig(&mut self, world: &mut World) -> State;
    fn use_weapon(&mut self, world: &mut World) -> State;
    fn walk(&mut self, world: &mut World) -> State;
    fn fly_camera(&mut self, world: &mut World) -> State;
    fn skill_menu(&mut self, world: &mut World) -> State;
    fn update_menu(&mut self, world: &mut World, pig: ThingId);
    fn send_plane(&mut self, world: &mut World);
    fn steer_what_flies(&mut self, world: &mut World);
    fn after_waiting(&mut self, world: &mut World);
    fn after_death(&mut self, world: &mut World);
    fn somebody_acts(&mut self, world: &mut World) -> bool;
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32;
}

const MOVE_SOUND: Wish = Wish::Sound { number: 0x61, volume: 80, pan: 0, pitch: 100, place: None, sort: 2 };

impl Default for Stage {
    /// Before the first step.
    fn default() -> Self {
        Stage {
            state: State::Opening,
            before: State::Opening,
            interrupted: State::Opening,
            started: false,
            choice: Choice::Begin,
            keys: Keys::default(),
            others: Keys::default(),
            stick: 0,
            stick_before: 0,
            pause: Pause::default(),
            volumes: [100; 2],
            turn_speed: 0,
            aim_speed: 0,
            pan_speed: 0,
            sight_for: 0,
            menu_cursor: [0; 2],
            quiet_for: [0; 3],
            players: Vec::new(),
            at_play: 0,
            person: None,
            paused_by: None,
            clock_before: 0,
            waited_since: 0,
            turn_since: 0,
            turn_time: 0,
            turn_time_used: 0,
            turn_length: 0,
            next_turn_length: 0,
            usual_turn_length: 0,
            pace: Pace::Usual,
            state_since: 0,
            choice_since: 0,
            menu_since: 0,
            portrait_since: 0,
            death_since: 0,
            hurt_since: 0,
            flight_since: 0,
            battle_since: 0,
            start_wait: 0,
            over_wait: 0,
            nobody_wait: 0,
            ready_wait: 0,
            select_length: 0,
            death_length: 0,
            hurt_length: 0,
            flight_length: 0,
            demo: None,
            demo_steps: 0,
            begins_turn: false,
            time_is_up: false,
            chooses_pig: false,
            pigs_float: false,
            weapon: 0,
            is_drawn: false,
            charge: 0,
            mines_laid: 0,
            planes_called: false,
            comments: Comments::default(),
            scores_shown: true,
            winners: [false; 8],
            demo_rounds: None,
            menu: [use_weapon::Entry::default(); use_weapon::LINES],
            is_firing: false,
            menu_is_open: false,
            aims: false,
            is_held: false,
            flies_for_weapon: false,
            flies_over_map: false,
            waits_for_movement: false,
            waits_to_run: false,
            waits_to_settle: false,
            shows_shot: false,
            waits_for_next: false,
            alarm: None,
            alarm_volume: 0,
            was_hurried: false,
            hurry: 0,
            late_lesson: 0,
            victim: None,
            view_before: 0,
            climb: 0,
        }
    }
}

impl Stage {
    pub(crate) fn seat(&self) -> &Seat {
        &self.players[self.at_play]
    }

    pub(crate) fn pig(&self) -> ThingId {
        self.seat().pig.expect("a turn without a pig")
    }

    pub(crate) fn go(&mut self, state: State) {
        self.before = self.state;
        self.state = state;
    }

    fn since(world: &World, since: i32) -> u32 {
        world.battle.clock.wrapping_sub(since) as u32
    }
}

impl World {
    pub fn step_battle(&mut self, parts: &mut dyn Parts) -> Outcome {
        self.stage.keys.now = 0;
        // The computer says nothing about the stick while it makes a new plan. What it held before must not go on then.
        if !self.faults.stick_slips {
            self.stage.stick = 0;
        }
        self.stage.pause.is_done = false;
        if self.faults.stands_still {
            return self.stand_still(parts);
        }
        let mut state = self.stage.state;
        if state < State::Left {
            state = match self.run(parts) {
                Ok(state) => state,
                // The keys before stay those of the last step in which the player was asked.
                Err(state) => return state.outcome(),
            };
        }
        (self.stage.keys.before, self.stage.stick_before) = (self.stage.keys.now, self.stage.stick);
        state.outcome()
    }

    /// The shipped game does not even listen any more. The menu of the pause is there all the same, so that the player gets out.
    fn stand_still(&mut self, parts: &mut dyn Parts) -> Outcome {
        self.ask_player(parts);
        if self.stage.state == State::Paused || self.stage.keys.pressed(keys::START) {
            // Its views are not taken: the picture stands still, too.
            let camera = self.camera;
            parts.pause(self, false);
            self.camera = camera;
        }
        (self.stage.keys.before, self.stage.stick_before) = (self.stage.keys.now, self.stage.stick);
        match self.stage.state.outcome() {
            Outcome::GoesOn => Outcome::Frozen,
            other => other,
        }
    }

    /// The state that follows; as an error when the step ended before the player at play was asked.
    fn run(&mut self, parts: &mut dyn Parts) -> Result<State, State> {
        if !std::mem::replace(&mut self.stage.started, true) {
            parts.begin_battle(self);
        }
        let clock = self.battle.clock;
        if self.stage.state == State::Resumes {
            self.stage.state = self.stage.interrupted;
            self.stage.turn_since = clock - self.stage.turn_time_used;
            self.stage.turn_time = self.stage.turn_time_used;
        }
        if self.stage.begins_turn && !matches!(self.stage.state, State::NextPlayer | State::Paused) {
            self.begin_turn(parts);
        }
        self.run_clocks();
        self.stage.clock_before = clock;
        self.stage.others.before = std::mem::take(&mut self.stage.others.now);
        if let Some(state) = self.ask_others(parts) {
            return Err(state);
        }
        self.ask_player(parts);
        if self.demo_is_over() {
            self.stage.go(State::DemoEnds);
            return Ok(self.stage.state);
        }
        if self.stage.keys.holds(keys::WEAPON) && self.stage.state == State::Normal && !self.stage.is_held {
            self.change_weapon(parts);
        }
        self.stage.aims = self.stage.keys.holds(keys::AIM);
        if !matches!(self.stage.state, State::Paused | State::Resumes | State::FreeCamera) {
            crate::walk_part::far_noise(self);
        }
        self.run_alarm(parts);
        Ok(self.act(parts))
    }

    fn begin_turn(&mut self, parts: &mut dyn Parts) {
        let clock = self.battle.clock;
        self.stage.pigs_float = false;
        self.narrow(false);
        self.view(View::Ready, true);
        // What the last turn did to anybody is told by now.
        (self.battle.deaths, self.battle.wounded, self.battle.blown_up) = Default::default();
        self.stage.turn_length = self.stage.next_turn_length;
        self.stage.next_turn_length = self.stage.usual_turn_length;
        self.stage.turn_since = clock;
        (self.stage.turn_time, self.stage.turn_time_used, self.stage.pace) = (0, 0, Pace::Usual);
        (self.stage.begins_turn, self.stage.time_is_up) = (false, false);
        parts.clear_menu(self);
        self.stage.weapon = 0;
        if let Some(pig) = self.stage.seat().pig {
            crate::pig::take_weapon(self, pig, 0);
        }
        self.stage.is_drawn = false;
        let pig = self.stage.pig();
        if self.stage.chooses_pig {
            self.stage.go(State::SelectPig);
        } else {
            self.stage.go(State::Normal);
            parts.begin_turn_of(self, pig);
        }
        if self.thing(pig).health < 0x80 {
            self.end_turn();
        }
    }

    /// The turn is over as soon as nothing moves any more.
    pub fn end_turn(&mut self) {
        if self.camera.looks_at() == Some(self.stage.pig()) {
            self.view(View::Pig, false);
        }
        self.draw_weapon(false);
        self.wish(Wish::Telescope(false));
        if std::mem::take(&mut self.stage.menu_is_open) {
            self.wish(Wish::Sound { number: 0x60, volume: 100, pan: 50, pitch: 100, place: None, sort: 0 });
        }
        self.stage.waits_for_movement = false;
        self.stage.waits_to_run = false;
        self.stage.waits_to_settle = true;
        self.stage.shows_shot = true;
        self.stage.flight_length = 0;
        self.battle.waits_for_fall = true;
        self.stage.go(State::Settles);
    }

    /// The turn is held up until something has come down.
    pub fn hold_turn(&mut self) {
        if self.stage.state >= State::Settles {
            return;
        }
        self.stage.waits_to_settle = true;
        if !matches!(self.stage.state, State::Waits | State::RunAway) {
            self.stage.waits_to_run = false;
            self.stage.shows_shot = false;
            self.stage.go(State::Settles);
        }
    }

    /// The weapon that was chosen is taken out or put away, and the camera shows what it needs.
    pub(crate) fn draw_weapon(&mut self, out: bool) {
        /// Weapons that need a place on the ground: the camera goes up.
        const FROM_ABOVE: [i32; 4] = [0x22, 0x39, 0x3a, 0x3b];
        const SKELETON_KEY: i32 = 0x3e;
        let weapon = self.stage.weapon;
        let hold = weapons::hold(weapon);
        if !hold.is_drawn || self.stage.is_drawn == out {
            return;
        }
        let pig = self.stage.pig();
        if out {
            self.stage.is_drawn = true;
            crate::pig::draw(self, pig, true);
            let narrows = match weapon {
                _ if FROM_ABOVE.contains(&weapon) => {
                    // From some views one does not come back; then it is the one behind the pig.
                    let mode = self.camera.mode;
                    self.stage.view_before = if matches!(mode, 1 | 7 | 9 | 0xe | 0x11 | 0x12) { 4 } else { mode };
                    self.view(View::Above, false);
                    (self.stage.flies_for_weapon, self.stage.climb) = (true, 0);
                    None
                }
                6..=0xd | 0xf..=0x12 | SKELETON_KEY | 0x40 => None,
                1..=5 | 0x33..=0x37 => Some(false),
                _ => Some(true),
            };
            if let Some(narrow) = narrows {
                self.narrow(narrow);
                self.view(View::Ready, false);
            }
            if hold.has_scope {
                self.wish(Wish::Telescope(true));
            }
            return;
        }
        if FROM_ABOVE.contains(&weapon) {
            self.stage.flies_for_weapon = false;
        }
        if weapon != SKELETON_KEY && !self.stage.is_firing {
            self.narrow(false);
            self.view(View::Ready, !FROM_ABOVE.contains(&weapon));
        }
        self.end_zoom();
        if hold.has_scope {
            self.wish(Wish::Telescope(false));
        }
        self.stage.charge = 0;
        crate::pig::draw(self, pig, false);
        self.stage.is_drawn = false;
    }

    /// Nothing is in the hands any more.
    pub fn drop_weapon(&mut self) {
        self.stage.charge = 0;
        let pig = self.stage.pig();
        if weapons::hold(self.stage.weapon).is_drawn {
            crate::pig::draw(self, pig, false);
        }
        if self.battle.shows_mines && self.stage.weapon == crate::blows::weapon::BAYONET {
            self.battle.lesson.part = 0;
            self.wish(Wish::EndMessage);
        }
        (self.stage.is_drawn, self.stage.weapon, self.stage.is_firing) = (false, 0, false);
        crate::pig::take_weapon(self, pig, 0);
    }

    /// Some of the clocks stand still in some states. A clock that stands is one whose beginning moves along.
    fn run_clocks(&mut self) {
        use State::*;
        let clock = self.battle.clock;
        let passed = clock - self.stage.clock_before;
        if matches!(self.stage.state, NextPlayer | Paused | FreeCamera) || self.battle.waits_for_fall {
            for since in [&mut self.stage.waited_since, &mut self.stage.turn_since, &mut self.stage.flight_since, &mut self.stage.choice_since, &mut self.stage.menu_since] {
                *since += passed;
            }
            if self.stage.state != NextPlayer {
                self.stage.state_since += passed;
                self.stage.portrait_since += passed;
            }
            if matches!(self.stage.state, NextPlayer | Paused | FreeCamera) {
                self.stage.death_since += passed;
                self.stage.hurt_since += passed;
            }
        } else if self.stage.state <= NobodyFit {
            self.stage.turn_since += passed;
        } else {
            self.stage.turn_since += match self.stage.pace {
                Pace::Usual => 0,
                Pace::Half => passed / 2,
                Pace::Double => -passed,
            };
        }
        self.stage.turn_time = clock - self.stage.turn_since;
        if self.stage.turn_time > self.stage.turn_length {
            self.time_ends(passed);
        }
    }

    fn time_ends(&mut self, passed: i32) {
        if !self.stage.time_is_up {
            self.stop_alarm();
            self.wish(Wish::Sound { number: 0x2e, volume: 100, pan: 50, pitch: 130, place: None, sort: 0 });
            self.stage.shows_shot = true;
            self.look_at_shot();
            if self.battle.training && self.stage.late_lesson == 0 && self.battle.voice != 2 {
                self.wish(Wish::Message { text: Text::Plain(235), time: 1000, priority: 5 });
                self.wish(Wish::Speech { number: 26 });
                self.stage.late_lesson = 2;
            }
        }
        let is_ending = (State::Waits..=State::PigHurt).contains(&self.stage.state);
        if is_ending || self.stage.charge != 0 || self.stage.is_firing {
            if self.stage.state != State::Settles {
                self.stage.waits_to_settle = true;
            }
        } else {
            self.end_turn();
            self.is_calm(0);
        }
        self.stage.time_is_up = true;
        self.stage.turn_time = self.battle.clock - self.stage.turn_since;
        self.stage.turn_since += passed;
    }

    fn look_at_shot(&mut self) {
        const GUIDED: usize = 0x2f;
        let pig = self.stage.pig();
        if self.camera.looks_at() != Some(pig) {
            return;
        }
        if let Some(shot) = pig_mut(self, pig).shot {
            if !matches!(&self.thing(shot).kind, crate::thing::Kind::Ammunition(shot) if shot.sort == GUIDED) {
                self.look_at(Some(shot));
                self.view(View::Shot, false);
            }
        }
    }

    fn stop_alarm(&mut self) {
        if let Some(alarm) = self.stage.alarm.take() {
            self.wish(Wish::EndSound(alarm));
            self.stage.alarm_volume = 0;
        }
    }

    /// People who are not at play can pause, and look around while the computer plays.
    fn ask_others(&mut self, parts: &mut dyn Parts) -> Option<State> {
        if let (true, false, Some(person)) = (self.stage.seat().by_computer, self.stage.charge != 0, self.stage.person) {
            let mut keys = parts.keys(self, person, false) & !keys::SELECT;
            if self.stage.demo.is_some() && keys & keys::START != 0 {
                keys = 0x10;
            }
            self.stage.others.now = keys;
            let is_own_pause = self.stage.state == State::Paused && self.stage.paused_by == Some(person);
            if is_own_pause && keys & keys::AIM != 0 {
                self.stage.others = Keys { now: keys::START, before: 0 };
                parts.pause(self, true);
                return Some(self.stage.state);
            }
            if self.stage.others.pressed(keys::START) || is_own_pause {
                parts.pause(self, true);
                if self.stage.state == State::Paused {
                    self.stage.paused_by = Some(person);
                }
                if matches!(self.stage.state, State::Paused | State::Opening) {
                    self.stage.others.before = self.stage.others.now;
                    return Some(self.stage.state);
                }
            }
        }
        for player in 0..self.stage.players.len() {
            if player != self.stage.at_play && !self.stage.players[player].by_computer && self.stage.charge == 0 {
                let keys = parts.keys(self, player, false);
                if self.stage.state != State::Paused {
                    self.stage.others.now |= keys & keys::OTHERS;
                }
            }
        }
        None
    }

    fn ask_player(&mut self, parts: &mut dyn Parts) {
        use State::*;
        let is_moving = !matches!(self.stage.state, Paused | Opening | GetReady | Over | NextPlayer | SkillMenu);
        if !self.stage.seat().by_computer || self.stage.paused_by.is_none() {
            let player = self.stage.at_play;
            self.stage.keys.now = parts.keys(self, player, is_moving);
        }
    }

    fn demo_is_over(&mut self) -> bool {
        let Some(seconds) = self.stage.demo else { return false };
        if self.stage.others.holds(keys::HUMAN) {
            return true;
        }
        self.stage.demo_steps += 1;
        Stage::since(self, self.stage.battle_since) > (seconds * 100) as u32
    }

    fn change_weapon(&mut self, parts: &mut dyn Parts) {
        let pig = self.stage.pig();
        if self.stage.is_drawn && self.stage.weapon != 0 {
            crate::pig::draw(self, pig, false);
            self.stage.is_drawn = false;
        }
        self.stage.weapon = (self.stage.keys.now >> 24) as i32;
        crate::pig::take_weapon(self, pig, self.stage.weapon);
        self.draw_weapon(true);
        parts.weapon_chosen(self);
    }

    /// The sound of the last fifteen seconds. It gets louder, and higher in the last five.
    fn run_alarm(&mut self, parts: &mut dyn Parts) {
        const LONG: i32 = 1500;
        let left = self.stage.turn_length - self.stage.turn_time;
        let runs = self.stage.state >= State::SelectPig && !matches!(self.stage.state, State::Paused | State::Resumes);
        if !runs || self.battle.waits_for_fall || left < 1 {
            return self.stop_alarm();
        }
        self.stage.alarm_volume = ((LONG - left).max(0) / 5).min(100);
        let pitch = (500 - left).max(0) / 10 + 100;
        match self.stage.alarm {
            Some(sound) => self.wish(Wish::TuneSound {
                sound,
                volume: (self.stage.alarm_volume > 0).then_some(self.stage.alarm_volume),
                pitch: (pitch > 100).then_some(pitch),
            }),
            None if left <= LONG => self.stage.alarm = Some(parts.alarm(self.stage.alarm_volume, pitch)).filter(|&sound| sound != Self::NOT_HEARD),
            None => {}
        }
    }

    /// The number of a sound that could not be played. It is tried again in the next step.
    const NOT_HEARD: i32 = -1;

    fn act(&mut self, parts: &mut dyn Parts) -> State {
        let asks_pause = self.stage.keys.pressed(keys::START);
        let pauses = !matches!(self.stage.state, State::SelectPig | State::Normal | State::FreeCamera | State::SkillMenu
            | State::Waits | State::RunAway | State::Settles | State::SettlesAfterDeath | State::Resumes);
        if self.stage.state == State::Paused || asks_pause && pauses {
            return parts.pause(self, false);
        }
        match self.stage.state {
            State::Opening => self.opening(parts),
            State::GetReady => self.get_ready(),
            State::Over => self.over(),
            State::NobodyFit => {
                let waited = Stage::since(self, self.stage.state_since);
                if waited > 200 && (self.stage.keys.any() || waited > self.stage.nobody_wait as u32) {
                    parts.next_turn(self);
                }
            }
            State::NextPlayer => self.next_player(),
            State::SelectPig => return self.select(parts),
            State::Normal => return self.normal(parts),
            State::FreeCamera => return parts.fly_camera(self),
            State::SkillMenu => return self.skill_menu(parts),
            State::Waits => return self.wait_for_movement(parts),
            State::Settles | State::SettlesAfterDeath => return self.settle(parts),
            State::PigDies => self.pig_dies(),
            State::PigHurt => self.pig_hurt(parts),
            State::RunAway | State::Resumes | State::Paused => {}
            State::Left | State::Decided | State::DemoEnds | State::Quit => {}
        }
        self.stage.state
    }

    fn opening(&mut self, parts: &mut dyn Parts) {
        let either = keys::UP | keys::DOWN;
        let leading = if self.stage.keys.holds(either) { self.stage.keys } else { self.stage.others };
        if leading.now & either != either {
            for (key, choice) in [(keys::UP, Choice::Begin), (keys::DOWN, Choice::Leave)] {
                if leading.pressed(key) && self.stage.choice != choice {
                    self.wish(MOVE_SOUND);
                    self.stage.choice = choice;
                }
            }
        }
        if !self.stage.keys.pressed(keys::ACTION) && !self.stage.others.pressed(keys::ACTION) {
            return;
        }
        self.wish(MOVE_SOUND);
        match self.stage.choice {
            Choice::Begin => {
                self.stage.state = State::GetReady;
                parts.begin_battle(self);
            }
            Choice::Leave => {
                self.stage.state = State::Quit;
                self.stage.started = false;
            }
        }
    }

    /// Lets the pigs of the beginning come down. Whether they all have.
    fn pigs_are_down(&mut self) -> bool {
        if self.stage.keys.pressed(keys::ACTION) || self.stage.others.pressed(keys::ACTION) {
            for id in self.pigs.clone() {
                crate::arrivals::drop_chute(self, id);
            }
        }
        if !self.is_calm(5) || self.battle.talks() {
            return false;
        }
        self.stage.pigs_float = false;
        self.show_player();
        self.battle.shows_event = false;
        true
    }

    fn show_player(&mut self) {
        self.look_at(Some(self.stage.pig()));
        self.narrow(false);
        self.view(View::Ready, true);
    }

    fn get_ready(&mut self) {
        if self.stage.pigs_float {
            if !self.pigs_are_down() {
                self.next_beat();
            }
            return;
        }
        if !self.stage.keys.any() || self.battle.talks() {
            return;
        }
        self.stage.go(State::NextPlayer);
        self.stage.begins_turn = true;
        self.stage.state_since = self.battle.clock;
        self.stage.turn_since = self.battle.clock;
        self.show_player();
        let pig = self.stage.pig();
        let can_act = self.can_act(pig);
        if self.battle.training {
            if can_act {
                gesture(self, pig, 9);
            }
            self.wish(Wish::Message { text: Text::Plain(211), time: 1000, priority: 5 });
            self.wish(Wish::Speech { number: 2 });
            self.battle.lesson.done = false;
            self.battle.lesson.since = self.battle.clock;
        } else if can_act {
            self.greet();
        }
        self.battle.shows_event = false;
    }

    pub(crate) fn can_act(&mut self, pig: ThingId) -> bool {
        let dead_return = self.battle.crates_return;
        pig_mut(self, pig).can_act(dead_return)
    }

    /// Every one and a quarter seconds something happens while the pigs come down. Whether it is time.
    fn next_beat(&mut self) -> bool {
        const BEAT: i32 = 125;
        let is_time = Stage::since(self, self.stage.state_since) > BEAT as u32;
        if is_time {
            self.stage.state_since += BEAT;
        }
        is_time
    }

    /// The pig salutes, and one of the computer's has something to say.
    pub(crate) fn greet(&mut self) {
        let pig = self.stage.pig();
        gesture(self, pig, 7);
        if self.stage.seat().by_computer {
            // Drawn and not used.
            self.random.draw();
            let voice = i32::from(pig_mut(self, pig).voice);
            let seat = &mut self.stage.players[self.stage.at_play];
            let brag = i32::from(seat.brag);
            seat.brag = if seat.brag >= 3 { 0 } else { seat.brag + 1 };
            self.wish(Wish::Brag(brag + voice * 4));
        }
    }

    fn over(&mut self) {
        const PORTRAIT: i32 = 200;
        if Stage::since(self, self.stage.portrait_since) > PORTRAIT as u32 {
            self.stage.portrait_since += PORTRAIT;
            next_portrait(self);
        }
        let waited = Stage::since(self, self.stage.state_since);
        if waited > 300 && (self.stage.keys.any() || self.stage.others.any() || waited > self.stage.over_wait as u32) {
            self.stage.go(State::Decided);
        }
    }

    fn next_player(&mut self) {
        if self.stage.pigs_float {
            if self.pigs_are_down() {
                let pig = self.stage.pig();
                if self.can_act(pig) {
                    self.greet();
                }
            } else if self.next_beat() && looks_at_pig(self).is_some() {
                next_floating(self);
            }
            return;
        }
        let waited = Stage::since(self, self.stage.state_since);
        if waited > 50 && (self.stage.keys.any() || waited > self.stage.ready_wait as u32) && !self.battle.talks() {
            self.stage.go(State::Normal);
            self.battle.shows_event = false;
            self.stage.choice_since = self.battle.clock;
        }
    }

    fn put_next_pig(&mut self, parts: &mut dyn Parts) {
        let player = self.stage.at_play;
        let next = parts.next_pig(self, player);
        let seat = &mut self.stage.players[self.stage.at_play];
        seat.last_pig = seat.pig.replace(next);
        self.battle.player = Player { pig: Some(next), ..self.battle.player };
        self.look_at(Some(next));
    }

    fn select(&mut self, parts: &mut dyn Parts) -> State {
        let pig = self.stage.pig();
        if self.stage.turn_time > self.stage.select_length {
            if !self.can_act(pig) {
                self.put_next_pig(parts);
            }
            self.stage.go(State::Normal);
            self.narrow(false);
            self.view(View::Ready, true);
            let pig = self.stage.pig();
            gesture(self, pig, 7);
            parts.begin_turn_of(self, pig);
            return self.stage.state;
        }
        if pig_mut(self, pig).state == Pig::GONE {
            self.put_next_pig(parts);
        }
        let pig = self.stage.pig();
        if !self.can_act(pig) && Stage::since(self, self.stage.choice_since) > 200 {
            self.stage.choice_since = self.battle.clock;
            self.put_next_pig(parts);
        }
        parts.select_pig(self)
    }

    fn normal(&mut self, parts: &mut dyn Parts) -> State {
        /// Weapons that call for something from the air: nothing more can be done with the pig in that step.
        const CALLS: std::ops::RangeInclusive<i32> = 0x39..=0x3b;
        let weapon = self.stage.weapon;
        if weapon != 0 {
            let state = parts.use_weapon(self);
            let is_aboard = {
                let pig = self.stage.pig();
                Pig::ABOARD.contains(&pig_mut(self, pig).state)
            };
            let was_used_up = self.stage.weapon == 0;
            if self.stage.state != State::Normal || was_used_up && (is_aboard || CALLS.contains(&weapon)) {
                return state;
            }
        }
        if self.is_late() {
            self.hurry_up();
        }
        if self.stage.charge == 0 && self.random.draw() & 0xf == 0 && !self.battle.has_plane {
            parts.send_plane(self);
        }
        if self.stage.flies_for_weapon || self.stage.flies_over_map {
            parts.fly_camera(self)
        } else {
            parts.walk(self)
        }
    }

    /// Between ten and six seconds before the end of a turn against other people.
    fn is_late(&self) -> bool {
        let battle = &self.battle;
        let left = self.stage.turn_length - self.stage.turn_time;
        !battle.training && battle.sides > 1 && self.stage.turn_length > 1500 && self.stage.charge == 0 && (601..1000).contains(&left)
            && !self.stage.was_hurried && !battle.waits_for_fall && !self.stage.is_held && !battle.talks()
    }

    fn hurry_up(&mut self) {
        self.wish(Wish::Hurry(i32::from(self.stage.hurry)));
        self.stage.hurry = if self.stage.hurry >= 16 { 1 } else { self.stage.hurry + 1 };
        self.stage.was_hurried = true;
    }

    fn skill_menu(&mut self, parts: &mut dyn Parts) -> State {
        const BEAT: i32 = 50;
        if Stage::since(self, self.stage.menu_since) > BEAT as u32 {
            self.stage.menu_since += BEAT;
            let pig = self.stage.pig();
            parts.update_menu(self, pig);
        }
        let state = parts.skill_menu(self);
        if !self.battle.training && self.random.draw() & 7 == 0 && self.is_late() {
            self.hurry_up();
        }
        state
    }

    fn wait_for_movement(&mut self, parts: &mut dyn Parts) -> State {
        if self.stage.keys.pressed(keys::START) {
            return parts.pause(self, false);
        }
        parts.steer_what_flies(self);
        let pig = self.stage.pig();
        if pig_mut(self, pig).has_finished {
            self.stage.waits_for_movement = false;
            parts.after_waiting(self);
        }
        self.stage.state
    }

    /// Waits until nothing moves, no shot is under way and nothing is left to come down.
    fn settle(&mut self, parts: &mut dyn Parts) -> State {
        if self.stage.keys.pressed(keys::START) {
            return parts.pause(self, false);
        }
        let after_death = self.stage.state == State::SettlesAfterDeath;
        if self.stage.keys.holds(keys::CAMERA) {
            let state = parts.fly_camera(self);
            if after_death {
                return state;
            }
        }
        if !after_death {
            parts.steer_what_flies(self);
        }
        if self.busy || !bursts::are_over(self) {
            self.is_calm(0);
            return self.stage.state;
        }
        if !after_death && self.stage.shows_shot {
            bursts::bury_or_burst(self);
        }
        let questions = if after_death || self.stage.shows_shot { 15 } else { 1 };
        if !self.is_calm(questions) {
            return self.stage.state;
        }
        let still_talks = |world: &World| world.stage.shows_shot && world.battle.voice == Battle::TALKS;
        if pickup::drop_waiting(self) || still_talks(self) || parts.somebody_acts(self) {
            self.is_calm(0);
            return self.stage.state;
        }
        self.stage.waits_to_settle = false;
        if after_death {
            parts.after_death(self);
        } else {
            parts.after_waiting(self);
        }
        self.stage.state
    }

    /// Whether what is shown has been seen long enough: half its time if somebody presses a key.
    fn was_seen(&self, since: i32, length: i32) -> bool {
        let shown = Stage::since(self, since);
        shown > (length / 2) as u32 && (self.stage.keys.any() || shown > length as u32)
    }

    fn pig_dies(&mut self) {
        if !self.was_seen(self.stage.death_since, self.stage.death_length) {
            return;
        }
        let Some(victim) = self.stage.victim else { return };
        let comes_back = self.battle.crates_return;
        let state = pig_mut(self, victim).state;
        if state == Pig::GONE || comes_back && matches!(state, Pig::FALLS | Pig::DEAD) {
            self.stage.state = State::SettlesAfterDeath;
        }
    }

    fn pig_hurt(&mut self, parts: &mut dyn Parts) {
        if !self.was_seen(self.stage.hurt_since, self.stage.hurt_length) {
            return;
        }
        if self.stage.victim.is_some_and(|victim| !pig_mut(self, victim).speaks) {
            parts.after_death(self);
        }
    }
}

fn looks_at_pig(world: &World) -> Option<ThingId> {
    world.camera.looks_at().filter(|&id| matches!(world.thing(id).kind, crate::thing::Kind::Pig(_)))
}

/// The pigs in their order, beginning behind the one the camera looks at and going round once.
fn from_shown(world: &World) -> Vec<ThingId> {
    let start = looks_at_pig(world).and_then(|shown| world.pigs.iter().position(|&id| id == shown)).map_or(0, |i| i + 1);
    let (before, behind) = world.pigs.split_at(start);
    [behind, before].concat()
}

fn show(world: &mut World, find: impl Fn(&Pig) -> bool) {
    let shown = world.camera.looks_at();
    for id in from_shown(world) {
        if Some(id) != shown && find(pig_mut(world, id)) {
            world.look_at(Some(id));
            world.view(View::Portrait, true);
            return;
        }
    }
}

/// Shows the next pig that is still alive.
fn next_portrait(world: &mut World) {
    show(world, |pig| !matches!(pig.state, Pig::GONE | Pig::DEAD));
}

fn next_floating(world: &mut World) {
    show(world, |pig| pig.floats);
}
