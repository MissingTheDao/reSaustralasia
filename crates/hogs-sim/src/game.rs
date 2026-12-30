//! One battle that runs: every part of its course joined to the others, and the few things only the program around it knows.

use crate::battle_step::step_in_thought;
use crate::computer::{self, Outside, Trial};
use crate::stage::{Parts, State};
use crate::trial::try_shot;
use crate::world::{ThingId, World};
use crate::{aftermath, ailments, choose_pig, free_camera, guns, pause, planes, turns, use_weapon, walk_part, weapon_menu};

/// What the program around the battle knows.
pub trait Shell {
    /// The keys a person holds, as the bits of [`crate::stage::keys`], and where the stick is. `moves`: the stick moves something.
    /// Else, in menus and while others are at play, it counts as the keys for the four directions.
    fn keys(&mut self, player: usize, moves: bool) -> (u32, u32);
    /// Begins the sound of the last seconds and gives its number.
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32;
    /// The clock the computer holds a trigger by. The original looks at that of the machine; here it is the battle's own, so that
    /// a battle can be repeated.
    fn milliseconds(&mut self, world: &World) -> i32 {
        world.time.so_far as i32
    }
}

/// The parts of a battle, as they ask each other.
pub struct Game<'a> {
    pub shell: &'a mut dyn Shell,
}

impl Parts for Game<'_> {
    fn keys(&mut self, world: &mut World, player: usize, moves: bool) -> u32 {
        if !world.stage.players[player].by_computer {
            let (keys, stick) = self.shell.keys(player, moves);
            // Others at the same machine are asked, too. Where they hold their stick is nothing to the pig at play.
            if player == world.stage.at_play || world.faults.stick_slips {
                world.stage.stick = stick;
            }
            return keys;
        }
        let press = computer::press(world, player, self);
        if let Some(stick) = press.stick {
            world.stage.stick = stick;
        }
        press.keys
    }
    fn pause(&mut self, world: &mut World, by_other: bool) -> State {
        pause::pause(world, by_other)
    }
    fn begin_battle(&mut self, world: &mut World) {
        turns::begin_battle(world);
    }
    fn next_turn(&mut self, world: &mut World) {
        turns::next_turn(world);
    }
    fn clear_menu(&mut self, world: &mut World) {
        weapon_menu::clear_menu(world);
    }
    fn weapon_chosen(&mut self, world: &mut World) {
        weapon_menu::weapon_chosen(world, self);
    }
    fn begin_turn_of(&mut self, world: &mut World, pig: ThingId) {
        use_weapon::begin_turn_of(world, pig);
    }
    fn next_pig(&mut self, world: &mut World, player: usize) -> ThingId {
        turns::next_fit_pig(world, player).expect("a side without a pig that can do something")
    }
    fn select_pig(&mut self, world: &mut World) -> State {
        choose_pig::choose_pig(world, self)
    }
    fn use_weapon(&mut self, world: &mut World) -> State {
        use_weapon::use_weapon(world, self)
    }
    fn walk(&mut self, world: &mut World) -> State {
        walk_part::walk_part(world, self)
    }
    fn fly_camera(&mut self, world: &mut World) -> State {
        free_camera::fly_camera(world, self)
    }
    fn skill_menu(&mut self, world: &mut World) -> State {
        weapon_menu::weapon_menu(world, self)
    }
    fn update_menu(&mut self, world: &mut World, pig: ThingId) {
        use_weapon::update_menu(world, pig);
    }
    fn send_plane(&mut self, world: &mut World) {
        const PLANE: i32 = 5;
        planes::cross_sky(world, PLANE, 0);
    }
    fn after_waiting(&mut self, world: &mut World) {
        aftermath::after_waiting(world);
    }
    fn after_death(&mut self, world: &mut World) {
        aftermath::after_death(world);
    }
    fn steer_what_flies(&mut self, world: &mut World) {
        crate::by_hand::steer_what_flies(world);
    }
    fn somebody_acts(&mut self, world: &mut World) -> bool {
        crate::vehicle::push_apart(world, None)
    }
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32 {
        self.shell.alarm(volume, pitch)
    }
}

/// The computer thinks as on a machine that is fast enough: only the step it lets happen first comes in the middle of a thought.
/// So a battle does not depend on the machine, and can be repeated.
impl Outside for Game<'_> {
    fn is_due(&mut self, _: &mut World) -> bool {
        false
    }
    fn step(&mut self, world: &mut World) {
        step_in_thought(world, self);
    }
    fn time_passes(&mut self, _: &mut World) {}
    fn milliseconds(&mut self, world: &World) -> i32 {
        self.shell.milliseconds(world)
    }
    fn try_shot(&mut self, world: &mut World, trial: Trial) -> crate::computer::Solution {
        try_shot(world, trial)
    }
    fn leave_water(&mut self, world: &mut World, pig: ThingId) {
        ailments::run_to_safety(world, pig);
    }
    fn gun_place(&mut self, world: &World, shell: ThingId) -> Option<[i16; 3]> {
        guns::gun_place(world, shell)
    }
    fn gun_direction(&mut self, world: &World, shell: ThingId) -> [i32; 2] {
        // Nobody asks where there is none; if somebody did, the battle should not end with it.
        guns::gun_direction(world, shell).unwrap_or([0, world.thing(shell).angles()[1]])
    }
    fn viewed_place(&mut self, world: &World) -> [i16; 3] {
        use_weapon::place_below_camera(world)
    }
    fn move_view(&mut self, world: &mut World, [x, z]: [i16; 2]) {
        world.camera.move_centre(0, x);
        world.camera.move_centre(2, z);
    }
}
