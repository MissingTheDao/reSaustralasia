//! A battle that is seen and heard, whoever plays it.

use std::io::Write;

use hogs_formats::program::Program;
use hogs_formats::Files;
use hogs_render::hud::buttons::Pad;
use hogs_render::hud::prompts::Prompts;
use hogs_render::hud::Hud;
use hogs_render::scene::{Scene, Snapshot};
use hogs_render::Screen;
use hogs_sim::campaign::map_name;
use hogs_sim::game::Shell;
use hogs_sim::stage::{Outcome, State};
use hogs_sim::world::{Wish, World};
use hogs_sound::{Output, Sound};

use crate::hands::{self, Plugged};
use crate::choices::Language;
use crate::journal;
use crate::mouse::PauseNow;
use crate::pad::{self, Bindings, Denial, Devices, Refusable};
use crate::play::{answer_in_pause, open, step};
use crate::recording::{Beginning, Heard, Recorder, Replay, Stop};
use crate::rumble::{Motors, Patterns, Rumble};

/// Who says what the pigs do.
pub enum Player<'f> {
    /// A person, whose play is written down.
    Person(Recorder<Box<dyn Write>>),
    Recording(Replay<'f>),
}

/// How a step of the battle went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Course {
    GoesOn,
    /// The battle was left or decided.
    Over(State),
    /// The recording has no more steps, for this reason.
    RanOut(Stop),
}

/// What the settings say about how a battle looks.
#[derive(Debug, Clone, Copy)]
pub struct Looks {
    pub has_haze: bool,
    pub is_near_ground_flat: bool,
    /// The light is that of the PlayStation.
    pub has_lamps: bool,
    /// Pictures show their points. The screen has to be made coarse, too.
    pub is_coarse: bool,
    /// Letters are sharp, and so are the pages between the battles.
    pub is_tidy: bool,
    /// Keys and buttons of the player.
    pub bindings: Bindings,
    /// The right one of the four buttons says no.
    pub has_no: bool,
    /// Tasks name the buttons of the pad.
    pub names_buttons: bool,
}

pub struct Show<'f> {
    pub world: World,
    player: Player<'f>,
    scene: Scene,
    hud: Hud,
    pub sound: Sound<'f>,
    rumble: Rumble,
    bindings: Bindings,
    /// With [`Looks::has_no`].
    denial: Option<Denial>,
    /// With [`Looks::names_buttons`]: the last pad that was told.
    pad: Option<Option<Pad>>,
    /// The keys the battle was told last.
    keys: u32,
    /// Who holds what, if everybody has a controller of their own.
    pub hands: Option<hands::Hands>,
    before: Snapshot,
    now: Snapshot,
}

/// The person at the keyboard, and what is heard.
struct Hands<'a, 'f> {
    devices: &'a Devices,
    bindings: &'a Bindings,
    denial: Option<(&'a mut Denial, Refusable)>,
    /// With these the rest counts for nothing.
    own: Option<&'a mut hands::Hands>,
    sound: &'a mut Sound<'f>,
}

impl Shell for Hands<'_, '_> {
    fn keys(&mut self, player: usize, moves: bool) -> (u32, u32) {
        if let Some(own) = &mut self.own {
            return own.keys(player, self.bindings, moves);
        }
        match &mut self.denial {
            Some((denial, now)) => denial.read(self.devices, self.bindings, moves, *now),
            None => pad::read(self.devices, self.bindings, moves),
        }
    }
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32 {
        self.sound.alarm(volume, pitch)
    }
}

/// A recording says what everybody did and what the battle was told. The sound of the last seconds is heard all the same.
struct Repeats<'a, 'f> {
    answers: &'a mut dyn Shell,
    sound: &'a mut Sound<'f>,
}

impl Shell for Repeats<'_, '_> {
    fn keys(&mut self, player: usize, moves: bool) -> (u32, u32) {
        self.answers.keys(player, moves)
    }
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32 {
        self.sound.alarm(volume, pitch);
        self.answers.alarm(volume, pitch)
    }
}

impl<'f> Show<'f> {
    pub fn begin(screen: &mut Screen, files: &'f dyn Files, beginning: &Beginning, mut player: Player<'f>, hands: Option<hands::Hands>, output: Output, looks: Looks) -> Result<Self, String> {
        let world = open(files, beginning)?;
        let map = map_name(beginning.choice.mission).ok_or("there is no such mission")?;
        let (gpu, renderer) = screen.parts();
        let mut scene = Scene::load(gpu, renderer, files, map, &world, looks.has_lamps)?;
        if looks.is_coarse {
            scene.show_points();
        }
        scene.has_haze = looks.has_haze;
        scene.is_near_ground_flat = looks.is_near_ground_flat;
        let mut hud = Hud::load(gpu, renderer, files)?;
        hud.set_soft_letters(!looks.is_tidy);
        hud.set_all_letters(looks.is_tidy);
        hud.set_names_inside(looks.is_tidy);
        hud.set_names(beginning.names.clone());
        hud.begin(&world);
        let sound = Sound::open(files, world.battle.landscape, output)?;
        let rumble = Rumble::new(rumble_patterns(files)?);
        let now = Snapshot::of(&world);
        if let (Player::Person(recorder), Some(hands)) = (&mut player, &hands) {
            journal::note(&format!("controllers: {:?}", hands.holders()));
            recorder.hold(hands.holders());
        }
        Ok(Show { world, player, scene, hud, sound, rumble, bindings: looks.bindings, denial: looks.has_no.then(Denial::default), pad: looks.names_buttons.then_some(None), keys: 0, hands, before: now.clone(), now })
    }

    /// What is written on the pad in the hands of the player.
    pub fn show_pad(&mut self, pad: Option<Pad>) {
        if self.pad.is_some_and(|before| before != pad) {
            self.pad = Some(pad);
            self.hud.set_prompts(pad.map_or(Prompts::default(), |pad| self.bindings.prompts(pad)));
        }
    }

    /// By a person, and not by a recording.
    pub fn is_played(&self) -> bool {
        matches!(self.player, Player::Person(_))
    }

    /// With controllers of their own: what each of them does now. Before every step, and before the menu of a pause may answer.
    pub fn look(&mut self, plugged: &Plugged) {
        let (Some(hands), Player::Person(recorder)) = (&mut self.hands, &mut self.player) else { return };
        let waited = hands.waits_for();
        let has_changed = hands.look(plugged, &self.bindings, &self.world);
        if let Some(player) = hands.waits_for().filter(|_| waited.is_none()) {
            journal::note(&format!("player {} has no controller, and it is their turn", player + 1));
        }
        if has_changed {
            journal::note(&format!("controllers: {:?}", hands.holders()));
            recorder.hold(hands.holders());
        }
    }

    /// What the one who may answer holds, as keys of a menu.
    fn answering(&mut self, devices: &Devices) -> u32 {
        match &mut self.hands {
            Some(hands) => hands.answer(&self.bindings),
            None => pad::read(devices, &self.bindings, false).0,
        }
    }

    /// Whether the menu of a pause would answer to what is held now.
    pub fn has_answer(&mut self, devices: &Devices) -> bool {
        self.world.stage.state == State::Paused && matches!(self.player, Player::Person(_)) && self.answering(devices) != self.keys
    }

    /// The menu of the pause, if a person can answer there.
    pub fn pause(&self) -> Option<PauseNow> {
        let world = &self.world;
        let is_there = world.stage.state == State::Paused && matches!(self.player, Player::Person(_));
        let [all, effects, ..] = world.stage.volumes;
        is_there.then_some(PauseNow { pause: world.stage.pause, volumes: [all, effects], has_speech: world.battle.has_speech })
    }

    /// Lets it answer, without a step of the battle.
    pub fn answer(&mut self, devices: &Devices) -> Result<Course, String> {
        let heard = Heard { voice: self.sound.voice(), speaker: self.sound.speaking_pig(), sounds: Vec::new() };
        let Player::Person(recorder) = &mut self.player else { return Ok(Course::GoesOn) };
        let now = Refusable::now(&self.world);
        let denial = self.denial.as_mut().map(|denial| (denial, now));
        let mut hands = Hands { devices, bindings: &self.bindings, denial, own: self.hands.as_mut(), sound: &mut self.sound };
        let outcome = recorder.answer(&mut self.world, &heard, &mut hands, answer_in_pause).map_err(|e| format!("the play can not be recorded: {e}"))?;
        self.keys = self.answering(devices);
        self.hands.iter_mut().for_each(hands::Hands::forget);
        self.tell();
        Ok(course(outcome))
    }

    /// Everybody hears what the battle wants.
    fn tell(&mut self) {
        for wish in &self.world.wishes {
            self.sound.hear(wish, &self.world);
            self.hud.hear(wish, &self.world);
            self.scene.hear(wish);
            match *wish {
                Wish::Shake { pattern, .. } => self.rumble.begin(pattern),
                Wish::EndShake { .. } => self.rumble.end(),
                _ => {}
            }
        }
    }

    /// The battle takes its next step, and everybody is told what it wants. The pad is to shake as the result says.
    pub fn step(&mut self, devices: &Devices) -> Result<(Course, Motors), String> {
        // In a recording the menu of a pause may have answered before this step.
        while let Player::Recording(replay) = &mut self.player {
            if !replay.is_answer_next() {
                break;
            }
            match replay.step(&mut self.world, |world, shell| answer_in_pause(world, &mut Repeats { answers: shell, sound: &mut self.sound })) {
                Ok(Outcome::Ends(state)) => return Ok((Course::Over(state), Motors::default())),
                Ok(_) => self.tell(),
                Err(stop) => return Ok((Course::RanOut(stop), Motors::default())),
            }
        }
        self.sound.step(&self.world);
        let sounds = self.sound.take_notes().into_iter().map(|note| (note.thing, note.sound)).collect();
        let heard = Heard { voice: self.sound.voice(), speaker: self.sound.speaking_pig(), sounds };
        let outcome = match &mut self.player {
            Player::Person(recorder) => {
                let now = Refusable::now(&self.world);
                let denial = self.denial.as_mut().map(|denial| (denial, now));
                let mut hands = Hands { devices, bindings: &self.bindings, denial, own: self.hands.as_mut(), sound: &mut self.sound };
                recorder.step(&mut self.world, &heard, &mut hands, step).map_err(|e| format!("the play can not be recorded: {e}"))?
            }
            Player::Recording(replay) => match replay.step(&mut self.world, |world, shell| step(world, &mut Repeats { answers: shell, sound: &mut self.sound })) {
                Ok(outcome) => outcome,
                Err(stop) => return Ok((Course::RanOut(stop), Motors::default())),
            },
        };
        self.keys = self.answering(devices);
        self.hands.iter_mut().for_each(hands::Hands::forget);
        self.tell();
        self.before = std::mem::replace(&mut self.now, Snapshot::of(&self.world));
        self.scene.step(&self.now);
        self.hud.step(&self.world);
        Ok((course(outcome), self.rumble.step()))
    }

    /// The moment that is `part` of the way from the step before to the last one.
    pub fn draw(&mut self, screen: &mut Screen, part: f32) -> Result<(), String> {
        let size = screen.size();
        let (gpu, renderer) = screen.parts();
        self.scene.draw(gpu, renderer, &self.before, &self.now, part, size);
        screen.begin_overlay();
        let (gpu, renderer) = screen.parts();
        self.hud.draw(gpu, renderer, &self.world, part, size)?;
        if let Some(notice) = self.hands.as_ref().and_then(hands::Hands::notice) {
            let words = notice.words(Language::of(self.hud.texts()));
            self.hud.draw_choice(gpu, renderer, &words, 0, size);
        }
        Ok(())
    }

    /// Ends the sounds and, if a person has played, the recording. What lies on the graphics card goes.
    pub fn end(mut self, screen: &mut Screen) -> Result<World, String> {
        self.sound.end_battle();
        self.scene.close(screen.parts().1);
        self.hud.close(screen.parts().1);
        if let Player::Person(recorder) = self.player {
            recorder.end().map_err(|e| format!("the end of the play can not be recorded: {e}"))?;
        }
        Ok(self.world)
    }
}

fn course(outcome: Outcome) -> Course {
    match outcome {
        Outcome::Ends(state) => Course::Over(state),
        _ => Course::GoesOn,
    }
}

/// The program of the game has the patterns by which a pad shakes behind one of its texts.
fn rumble_patterns(files: &dyn Files) -> Result<Patterns, String> {
    const PROGRAM: &str = "warhogs_.exe";
    const TEXT: &[u8] = b"The current player has a win or lose value of %d\n";
    const BETWEEN: usize = 7;
    let bytes = files.read(PROGRAM)?;
    let program = Program::read(&bytes).map_err(|e| format!("{PROGRAM}: {e}"))?;
    let bytes = program.bytes_after(TEXT, BETWEEN + Patterns::BYTES).map_err(|e| format!("{PROGRAM}: {e}"))?;
    Patterns::read(&bytes[BETWEEN..])
}
