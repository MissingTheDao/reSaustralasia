//! The course of a battle with the parts that are not written yet played by a script.

use hogs_formats::model::BONES;
use hogs_formats::movement::Pose;
use hogs_sim::body::{Body, Shape};
use hogs_sim::ground::{Ground, Tile, SIDE};
use hogs_sim::math::Vector;
use hogs_sim::pig::{Ailments, Pig};
use hogs_sim::stage::{keys, Choice, Keys, Outcome, Parts, Seat, Stage, State};
use hogs_sim::thing::{Kind, Thing};
use hogs_sim::world::{Order, ThingId, View, Wish, World};

/// Gives the keys of a script and writes down what is called.
#[derive(Default)]
struct Script {
    keys: u32,
    calls: Vec<&'static str>,
}

impl Parts for Script {
    fn keys(&mut self, _: &mut World, player: usize, _: bool) -> u32 {
        if player == 0 { self.keys } else { 0 }
    }
    fn pause(&mut self, world: &mut World, _: bool) -> State {
        self.calls.push("pause");
        if world.stage.state == State::Paused {
            world.stage.state = State::Resumes;
        } else {
            (world.stage.interrupted, world.stage.turn_time_used) = (world.stage.state, world.stage.turn_time);
            world.stage.state = State::Paused;
        }
        world.stage.state
    }
    fn begin_battle(&mut self, _: &mut World) {
        self.calls.push("begin battle");
    }
    fn next_turn(&mut self, world: &mut World) {
        self.calls.push("next turn");
        (world.stage.state, world.stage.begins_turn) = (State::NextPlayer, true);
    }
    fn clear_menu(&mut self, _: &mut World) {}
    fn weapon_chosen(&mut self, _: &mut World) {}
    fn begin_turn_of(&mut self, _: &mut World, _: ThingId) {
        self.calls.push("begin turn");
    }
    fn next_pig(&mut self, world: &mut World, _: usize) -> ThingId {
        *world.pigs.last().unwrap()
    }
    fn select_pig(&mut self, world: &mut World) -> State {
        world.stage.state
    }
    fn use_weapon(&mut self, world: &mut World) -> State {
        world.stage.state
    }
    fn walk(&mut self, world: &mut World) -> State {
        self.calls.push("walk");
        world.stage.state
    }
    fn fly_camera(&mut self, world: &mut World) -> State {
        world.stage.state
    }
    fn skill_menu(&mut self, world: &mut World) -> State {
        world.stage.state
    }
    fn update_menu(&mut self, _: &mut World, _: ThingId) {}
    fn send_plane(&mut self, _: &mut World) {}
    fn steer_what_flies(&mut self, _: &mut World) {}
    fn after_waiting(&mut self, world: &mut World) {
        self.calls.push("after waiting");
        world.battle.waits_for_fall = false;
        self.next_turn(world);
    }
    fn after_death(&mut self, _: &mut World) {}
    fn somebody_acts(&mut self, _: &mut World) -> bool {
        false
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        self.calls.push("alarm");
        77
    }
}

fn battle() -> World {
    let mut world = World::new(Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Tile::default(); SIDE * SIDE] });
    let body = Body::stiff(60.0, Shape::of_sides(Vector::new(170.0, 170.0, 170.0)));
    let [first, second] = [(); 2].map(|_| {
        let mut thing = Thing::new(0, Kind::Pig(Pig::default()), body.clone());
        thing.health = 0x1000;
        world.add(thing)
    });
    // All movements are the same picture.
    let pose = Pose { place: [0; 3], turns: [[0.0; 3]; BONES] };
    world.figures.movements = vec![vec![pose; 10]; 0x53].into();
    world.battle.player.pig = Some(first);
    world.battle.sides = 2;
    let seat = |pig| Seat { by_computer: false, pig: Some(pig), last_pig: None, brag: 0, lost: 0, score: 0, nation: None, pad: 0, health: 0, next_cheer: 1, next_complaint: 5, computer: None };
    world.stage = Stage {
        players: vec![seat(first), seat(second)],
        turn_length: 3000,
        next_turn_length: 3000,
        usual_turn_length: 3000,
        start_wait: 1000,
        over_wait: 1000,
        nobody_wait: 1000,
        ready_wait: 1000,
        select_length: 1000,
        death_length: 100,
        hurt_length: 100,
        ..Stage::default()
    };
    world
}

/// One step of 40 ms with these keys.
fn step(world: &mut World, script: &mut Script, keys: u32) -> Outcome {
    script.keys = keys;
    world.battle.clock += 4;
    world.step_battle(script)
}

/// From the opening to the first turn.
fn into_turn(world: &mut World, script: &mut Script) {
    for keys in [keys::ACTION, 0, keys::ACTION] {
        step(world, script, keys);
    }
    assert_eq!(world.stage.state, State::NextPlayer);
    let mut steps = 0;
    while world.stage.state == State::NextPlayer {
        assert_eq!(step(world, script, keys::ACTION) == Outcome::Frozen, world.stage.state == State::NextPlayer);
        steps += 1;
        assert!(steps < 100);
    }
    step(world, script, 0);
    assert_eq!(world.stage.state, State::Normal);
}

#[test]
fn leaving_from_the_opening() {
    let mut world = battle();
    let mut script = Script::default();
    assert_eq!(step(&mut world, &mut script, keys::DOWN), Outcome::GoesOn);
    assert_eq!(world.stage.choice, Choice::Leave);
    assert_eq!(step(&mut world, &mut script, keys::ACTION), Outcome::Ends(State::Quit));
    assert_eq!(script.calls, ["begin battle"]);
}

#[test]
fn a_turn_runs_out_of_time() {
    let mut world = battle();
    let mut script = Script::default();
    into_turn(&mut world, &mut script);
    let mut steps = 0;
    while world.stage.state == State::Normal {
        step(&mut world, &mut script, 0);
        steps += 1;
        assert!(steps < 2000);
    }
    // 30 seconds of 25 steps, less the few in which the turn began; one more than full.
    assert!((745..=751).contains(&steps), "{steps}");
    assert_eq!(world.stage.state, State::Settles);
    assert!(world.stage.time_is_up && script.calls.contains(&"alarm") && world.stage.alarm.is_none());
    assert!(world.wishes.contains(&Wish::EndSound(77)));
    // After the last shot was shown everything has to be still for 15 questions.
    // The step in which the time ran out asked the first.
    for _ in 0..13 {
        step(&mut world, &mut script, 0);
        assert_eq!(world.stage.state, State::Settles);
    }
    step(&mut world, &mut script, 0);
    assert!(script.calls.ends_with(&["after waiting", "next turn"]));
}

#[test]
fn a_pause_costs_no_time() {
    let mut world = battle();
    let mut script = Script::default();
    into_turn(&mut world, &mut script);
    step(&mut world, &mut script, 0);
    let time = world.stage.turn_time;
    // The turn's own keys ask for the pause, which is not written yet: the test does it.
    script.pause(&mut world, false);
    script.keys = 0;
    for _ in 0..3 {
        world.battle.clock += 500;
        world.stage.state = State::Paused;
        world.stage.keys = Keys::default();
        let mut still = Still(&mut script);
        assert_eq!(world.step_battle(&mut still), Outcome::Frozen);
    }
    world.stage.state = State::Resumes;
    step(&mut world, &mut script, 0);
    assert_eq!((world.stage.state, world.stage.turn_time), (State::Normal, time), "the step after it is free, too");
}

/// The same script, but a pause that lasts.
struct Still<'a>(&'a mut Script);

macro_rules! passed_on {
    ($($name:ident($($argument:ident: $kind:ty),*) $(-> $result:ty)?;)*) => {
        $(fn $name(&mut self, $($argument: $kind),*) $(-> $result)? { self.0.$name($($argument),*) })*
    };
}

impl Parts for Still<'_> {
    fn pause(&mut self, world: &mut World, _: bool) -> State {
        world.stage.state
    }
    passed_on! {
        keys(w: &mut World, p: usize, m: bool) -> u32;
        begin_battle(w: &mut World);
        next_turn(w: &mut World);
        clear_menu(w: &mut World);
        weapon_chosen(w: &mut World);
        begin_turn_of(w: &mut World, p: ThingId);
        next_pig(w: &mut World, p: usize) -> ThingId;
        select_pig(w: &mut World) -> State;
        use_weapon(w: &mut World) -> State;
        walk(w: &mut World) -> State;
        fly_camera(w: &mut World) -> State;
        skill_menu(w: &mut World) -> State;
        update_menu(w: &mut World, p: ThingId);
        send_plane(w: &mut World);
        steer_what_flies(w: &mut World);
        after_waiting(w: &mut World);
        after_death(w: &mut World);
        somebody_acts(w: &mut World) -> bool;
        alarm(v: i32, p: i32) -> i32;
    }
}

#[test]
fn a_stunned_pig_is_passed_over() {
    let mut world = battle();
    let mut script = Script::default();
    let [first, second] = [world.pigs[0], world.pigs[1]];
    let Kind::Pig(pig) = &mut world.thing_mut(first).kind else { panic!() };
    pig.ailments.sorts = Ailments::STUNNED;
    (world.stage.state, world.stage.started, world.stage.chooses_pig) = (State::SelectPig, true, true);
    for _ in 0..50 {
        step(&mut world, &mut script, 0);
        assert_eq!(world.stage.players[0].pig, Some(first));
    }
    step(&mut world, &mut script, 0);
    assert_eq!((world.stage.players[0].pig, world.stage.players[0].last_pig), (Some(second), Some(first)));
}

#[test]
fn the_end_shows_the_living() {
    let mut world = battle();
    let mut script = Script::default();
    let Kind::Pig(pig) = &mut { let id = world.pigs[0]; world.thing_mut(id) }.kind else { panic!() };
    pig.state = Pig::DEAD;
    (world.stage.state, world.stage.started) = (State::Over, true);
    world.only_notes = true;
    let mut last = Outcome::GoesOn;
    for _ in 0..76 {
        assert_eq!(last, Outcome::GoesOn);
        last = step(&mut world, &mut script, keys::UP);
    }
    // After three seconds any key ends it.
    assert_eq!(last, Outcome::Ends(State::Decided));
    let shown = Wish::Camera(Order::LookAt(Some(world.pigs[1])));
    assert_eq!(world.wishes.iter().filter(|&wish| *wish == shown).count(), 1);
    assert!(world.wishes.contains(&Wish::Camera(Order::View { way: View::Portrait.number(), at_once: true })));
}
