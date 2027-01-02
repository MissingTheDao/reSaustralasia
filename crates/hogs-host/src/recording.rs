//! Every play is written down, so that it can be played again exactly: what was chosen before the battle, and whatever the battle was
//! told from outside in each step. Everything else follows from that. Now and then the state of the battle is noted, by which a
//! replay sees at once where it goes another way.

use std::io::Write;

use hogs_render::pages::menu::players::Holder;
use hogs_sim::campaign::{self, Choice, Party};
use hogs_sim::chance::{Code, Recipe};
use hogs_sim::faults::Repairs;
use hogs_sim::game::Shell;
use hogs_sim::makers::Person;
use hogs_sim::random::Random;
use hogs_sim::setup::{Member, Squad};
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, World};

const MARK: &[u8; 8] = b"HOGSPLAY";
/// Goes up when the format changes, or the battle in such a way that old plays would run differently.
const VERSION: u32 = 11;
/// In plays of this one the computer's pigs never walked, and it says nothing about that.
const BEFORE_WALKING: u32 = 5;
/// Up to this one everything was repaired that stops the shipped game, and the plays do not say so.
const BEFORE_REPAIRS: u32 = 7;
/// Up to this one, that of 0.1.0, a stick held in the computer's turn pushed its pig around.
const STICK_SLIPS: u32 = 8;
/// Steps from one note of the battle's state to the next: one second. Then the file is written out, too.
const NOTE_EVERY: u32 = 25;

/// Bits of the byte each step begins with.
const NEW_ANSWERS: u8 = 1;
const NOTE: u8 = 2;
/// Not a whole step: only the menu of a pause got the keys.
const ANSWER: u8 = 4;
/// Before the step somebody got another controller. Only where everybody has one of their own.
const HOLDERS: u8 = 8;
/// Before the step the computer took over somebody who had left. Only with three or more at PCs of their own.
const TAKEN: u8 = 16;
const END: u8 = 0x80;

/// What was settled before the battle began.
#[derive(Debug, Clone)]
pub struct Beginning {
    pub choice: Choice,
    /// See [`hogs_sim::computer::Computers::walk`].
    pub computers_walk: bool,
    pub repairs: Repairs,
    pub has_speech: bool,
    pub volumes: [i16; 2],
    /// Names of pigs that are no texts of the game, by the numbers they have in the battle, in the letters of the fonts.
    pub names: Vec<(i32, Vec<u8>)>,
}

impl Beginning {
    /// As a recording begins with it. [`Replay::read`] reads it.
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = MARK.to_vec();
        put(&mut bytes, VERSION);
        let Beginning { choice, computers_walk, repairs, has_speech, volumes, names } = self;
        put(&mut bytes, (*computers_walk).into());
        put(&mut bytes, u32::from(repairs.camp_ends) | u32::from(repairs.nothing_stops) << 1);
        put(&mut bytes, choice.mission as u32);
        put(&mut bytes, choice.simple_weapons.into());
        put(&mut bytes, choice.enemy_is_perfect.into());
        put(&mut bytes, choice.seed);
        put(&mut bytes, (*has_speech).into());
        volumes.iter().for_each(|&volume| put(&mut bytes, volume as u16 as u32));
        put(&mut bytes, choice.squads.len() as u32);
        put_party(&mut bytes, choice.party.as_ref());
        put_recipe(&mut bytes, choice.recipe.as_ref());
        for squad in &choice.squads {
            put(&mut bytes, squad.nation as u32);
            put(&mut bytes, squad.members.len() as u32);
            for Member { rank, nation, person } in &squad.members {
                let Person { name, voice, speaker, next_word, next_shout, next_farewell } = *person;
                [*rank as u32, *nation as u32, name as u32].into_iter().for_each(|number| put(&mut bytes, number));
                [voice, speaker, next_word, next_shout, next_farewell].into_iter().for_each(|number| put(&mut bytes, number.into()));
            }
        }
        put(&mut bytes, names.len() as u32);
        for (number, letters) in names {
            put(&mut bytes, *number as u32);
            put(&mut bytes, letters.len() as u32);
            letters.iter().for_each(|&letter| put(&mut bytes, letter.into()));
        }
        bytes
    }
}

/// What the battle is told before a step: it asks who speaks, and whether a pig still groans.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heard {
    /// As [`hogs_sim::world::Battle::voice`] counts it.
    pub voice: i32,
    /// The pig that speaks.
    pub speaker: Option<ThingId>,
    /// Things that have begun a sound, or whose last sound is over.
    pub sounds: Vec<(ThingId, Option<i32>)>,
}

impl Heard {
    fn tell(&self, world: &mut World) {
        world.tell_speaker(self.voice, self.speaker);
        for &(thing, sound) in &self.sounds {
            world.tell_sound(thing, sound);
        }
    }
}

/// A few numbers of the battle that hardly anything can change without changing them: the row of random numbers, and where everything
/// is and how it is.
pub fn note(world: &World) -> u32 {
    let mut sum = 0x811c_9dc5u32;
    let mut add = |number: u32| {
        for byte in number.to_le_bytes() {
            sum = (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    };
    add(world.random.0);
    add(world.battle.clock as u32);
    add(world.battle.turn as u32);
    add(world.stage.state as u32);
    for &id in &world.order {
        let thing = world.thing(id);
        if matches!(thing.kind, Kind::Passive) {
            continue;
        }
        let place = thing.body.place;
        [place.x, place.y, place.z].into_iter().for_each(|part| add(part.to_bits()));
        add(thing.health as u32);
    }
    sum
}

/// Numbers in as few bytes as they need, seven bits in each.
pub(crate) fn put(out: &mut Vec<u8>, mut number: u32) {
    while number >= 0x80 {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}

/// The next of them. Nothing: there is none, or it is too long.
pub(crate) fn take(left: &mut &[u8]) -> Option<u32> {
    let mut number = 0;
    for shift in (0..35).step_by(7) {
        let (&byte, rest) = left.split_first()?;
        *left = rest;
        number |= u32::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(number);
        }
    }
    None
}

/// The rules of several players; a number that may be missing is moved on by one, so that 0 is none.
fn put_party(out: &mut Vec<u8>, party: Option<&Party>) {
    let Some(Party { by_computer, pigs, turn, last_round, score_to_win, chooses_pig, health_scale }) = party else { return put(out, 0) };
    put(out, by_computer.len() as u32);
    by_computer.iter().for_each(|&is_one| put(out, is_one.into()));
    put(out, *pigs as u32);
    put(out, *turn as u32);
    put(out, last_round.map_or(0, |round| round as u32 + 1));
    put(out, score_to_win.map_or(0, |score| score as u32 + 1));
    put(out, (*chooses_pig).into());
    put(out, *health_scale as u32);
}

fn read_party(next: &mut impl FnMut() -> Result<u32, Stop>) -> Result<Option<Party>, Stop> {
    let count = next()?;
    if count == 0 {
        return Ok(None);
    }
    let by_computer = (0..count).map(|_| next().map(|is_one| is_one != 0)).collect::<Result<_, _>>()?;
    let (pigs, turn) = (next()? as usize, next()? as i32);
    let last_round = next()?.checked_sub(1).map(|round| round as i32);
    let score_to_win = next()?.checked_sub(1).map(|score| score as i16);
    Ok(Some(Party { by_computer, pigs, turn, last_round, score_to_win, chooses_pig: next()? != 0, health_scale: next()? as i32 }))
}

/// How a map was made by lot.
fn put_recipe(out: &mut Vec<u8>, recipe: Option<&Recipe>) {
    let Some(Recipe { theme, landscape, water, height, calmness, mines, vehicles, is_mirrored, crates, code, random }) = recipe else { return put(out, 0) };
    let letters = code.as_ref().map_or(&[][..], Code::letters);
    // One more than the letters of its word: 0 is no recipe.
    put(out, letters.len() as u32 + 1);
    letters.iter().for_each(|&letter| put(out, letter.into()));
    [*landscape, *water, *height, *calmness, *mines, *vehicles].into_iter().for_each(|number| put(out, number as u32));
    [*theme as u32, (*is_mirrored).into(), *crates as u32, random.0].into_iter().for_each(|number| put(out, number));
}

fn read_recipe(next: &mut impl FnMut() -> Result<u32, Stop>) -> Result<Option<Recipe>, Stop> {
    let Some(count) = next()?.checked_sub(1) else { return Ok(None) };
    let letters = (0..count).map(|_| next().map(|letter| letter as u8)).collect::<Result<Vec<_>, _>>()?;
    let mut number = || next().map(|number| number as i32);
    let [landscape, water, height, calmness, mines, vehicles] = [number()?, number()?, number()?, number()?, number()?, number()?];
    let (theme, is_mirrored, crates, random) = (next()? as usize, next()? != 0, next()? as usize, Random(next()?));
    Ok(Some(Recipe { theme, landscape, water, height, calmness, mines, vehicles, is_mirrored, crates, code: Code::of(&letters), random }))
}

/// Hands on the answers of another shell and keeps them.
struct Listening<'a> {
    shell: &'a mut dyn Shell,
    heard: Vec<u32>,
}

impl Shell for Listening<'_> {
    fn keys(&mut self, player: usize, moves: bool) -> (u32, u32) {
        let (keys, stick) = self.shell.keys(player, moves);
        self.heard.extend([keys, stick]);
        (keys, stick)
    }
    fn alarm(&mut self, volume: i32, pitch: i32) -> i32 {
        let answer = self.shell.alarm(volume, pitch);
        self.heard.push(answer as u32);
        answer
    }
}

fn take_over(world: &mut World, players: u32) {
    (0..world.stage.players.len()).filter(|player| players >> player & 1 != 0).for_each(|player| campaign::take_over(world, player));
}

/// Nothing, the keyboard, and the pads after it.
pub(crate) fn number_of(holder: Option<Holder>) -> u32 {
    match holder {
        None => 0,
        Some(Holder::Keyboard) => 1,
        Some(Holder::Pad(number)) => 1 + u32::from(number),
    }
}

pub(crate) fn holder_of(number: u32) -> Option<Holder> {
    match number {
        0 => None,
        1 => Some(Holder::Keyboard),
        number => Some(Holder::Pad((number - 1) as u8)),
    }
}

/// Writes a play down while it is played. A play that breaks off is whole up to its last second.
pub struct Recorder<W: Write> {
    out: W,
    waiting: Vec<u8>,
    last: Vec<u32>,
    steps: u32,
    /// Who holds what from the next step on, if that has changed.
    holders: Option<Vec<Option<Holder>>>,
    /// Players the computer has taken over before the next step, a bit for each.
    taken: u32,
}

impl<W: Write> Recorder<W> {
    pub fn begin(mut out: W, beginning: &Beginning) -> std::io::Result<Self> {
        out.write_all(&beginning.bytes())?;
        out.flush()?;
        Ok(Recorder { out, waiting: Vec::new(), last: Vec::new(), steps: 0, holders: None, taken: 0 })
    }

    /// From the next step on everybody has this in the hands.
    pub fn hold(&mut self, holders: Vec<Option<Holder>>) {
        self.holders = Some(holders);
    }

    /// From the next step on the computer plays these, a bit for each.
    pub fn take_over(&mut self, world: &mut World, players: u32) {
        self.taken |= players;
        take_over(world, players);
    }

    /// One step: `step` does it with the shell it is given, after the battle was told what it hears.
    pub fn step<T>(&mut self, world: &mut World, before: &Heard, shell: &mut dyn Shell, step: impl FnOnce(&mut World, &mut dyn Shell) -> T) -> std::io::Result<T> {
        self.write_down(world, before, shell, step, 0)
    }

    /// The same for what the menu of a pause does between two steps.
    pub fn answer<T>(&mut self, world: &mut World, before: &Heard, shell: &mut dyn Shell, answer: impl FnOnce(&mut World, &mut dyn Shell) -> T) -> std::io::Result<T> {
        self.write_down(world, before, shell, answer, ANSWER)
    }

    /// The numbers of the last step, as [`Recorder::follow`] takes them.
    pub fn last(&self) -> &[u32] {
        &self.last
    }

    /// A step that was decided elsewhere, with the numbers it had there. Nothing: it does not fit to this battle, which then is no longer the same.
    pub fn follow<T>(&mut self, world: &mut World, answers: &[u32], is_answer: bool, step: impl FnOnce(&mut World, &mut dyn Shell) -> T) -> std::io::Result<Option<T>> {
        let (heard, mut answering) = Answering::after_heard(answers);
        let outcome = self.write_down(world, &heard, &mut answering, step, if is_answer { ANSWER } else { 0 })?;
        Ok(answering.is_used_up().then_some(outcome))
    }

    fn write_down<T>(
        &mut self, world: &mut World, before: &Heard, shell: &mut dyn Shell, step: impl FnOnce(&mut World, &mut dyn Shell) -> T, kind: u8,
    ) -> std::io::Result<T> {
        before.tell(world);
        // Numbers that can be missing are moved on by one: 0 is none.
        let mut told = vec![before.voice as u32, before.speaker.map_or(0, |pig| pig.0 + 1), before.sounds.len() as u32];
        told.extend(before.sounds.iter().flat_map(|(thing, sound)| [thing.0, sound.map_or(0, |sound| sound as u32 + 1)]));
        let mut listening = Listening { shell, heard: told };
        let outcome = step(world, &mut listening);
        let heard = listening.heard;
        self.steps += 1;
        let (is_new, notes) = (heard != self.last, self.steps.is_multiple_of(NOTE_EVERY));
        let (holders, taken) = (self.holders.take(), std::mem::take(&mut self.taken));
        self.waiting.push(kind | if taken != 0 { TAKEN } else { 0 } | if holders.is_some() { HOLDERS } else { 0 } | if is_new { NEW_ANSWERS } else { 0 } | if notes { NOTE } else { 0 });
        if taken != 0 {
            put(&mut self.waiting, taken);
        }
        if let Some(holders) = holders {
            put(&mut self.waiting, holders.len() as u32);
            holders.into_iter().for_each(|holder| put(&mut self.waiting, number_of(holder)));
        }
        if is_new {
            put(&mut self.waiting, heard.len() as u32);
            heard.iter().for_each(|&answer| put(&mut self.waiting, answer));
            self.last = heard;
        }
        if notes {
            put(&mut self.waiting, note(world));
            self.write_out()?;
        }
        Ok(outcome)
    }

    fn write_out(&mut self) -> std::io::Result<()> {
        self.out.write_all(&self.waiting)?;
        self.waiting.clear();
        self.out.flush()
    }

    pub fn end(mut self) -> std::io::Result<()> {
        self.waiting.push(END);
        self.write_out()
    }
}

/// Reads a recording and gives the battle its answers again.
pub struct Replay<'a> {
    version: u32,
    left: &'a [u8],
    answers: Vec<u32>,
    pub steps: u32,
    /// What everybody holds, if all have a controller of their own.
    pub holders: Vec<Option<Holder>>,
}

/// Why a replay does not go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The play was ended.
    End,
    /// The recording ends in the middle: the program did not come to an end.
    BrokenOff,
    /// It asked something else than in the play, or its state is another.
    OtherWay(u32),
    /// Not a recording of this kind.
    Unreadable(String),
}

struct Answering<'a> {
    left: std::slice::Iter<'a, u32>,
    is_short: bool,
}

impl<'a> Answering<'a> {
    /// A step's numbers as a recording keeps them: what the battle was told before, and then what it was answered.
    fn after_heard(answers: &'a [u32]) -> (Heard, Self) {
        let mut answering = Answering { left: answers.iter(), is_short: false };
        let voice = answering.next() as i32;
        let speaker = answering.next().checked_sub(1).map(ThingId);
        let count = answering.next().min(answering.left.len() as u32 / 2);
        let sounds = (0..count).map(|_| (ThingId(answering.next()), answering.next().checked_sub(1).map(|sound| sound as i32))).collect();
        (Heard { voice, speaker, sounds }, answering)
    }

    /// As many as were asked for, no more and no less.
    fn is_used_up(&self) -> bool {
        !self.is_short && self.left.len() == 0
    }

    fn next(&mut self) -> u32 {
        self.left.next().copied().unwrap_or_else(|| {
            self.is_short = true;
            0
        })
    }
}

impl Shell for Answering<'_> {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        (self.next(), self.next())
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        self.next() as i32
    }
}

impl<'a> Replay<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<(Beginning, Self), Stop> {
        let unreadable = |what: &str| Stop::Unreadable(what.into());
        let left = bytes.strip_prefix(MARK).ok_or_else(|| unreadable("this is not a recorded play"))?;
        let mut replay = Replay { left, answers: Vec::new(), steps: 0, holders: Vec::new(), version: 0 };
        let mut next = || replay.number().ok_or_else(|| unreadable("it has no beginning"));
        let version = next()?;
        if !(BEFORE_WALKING..=VERSION).contains(&version) {
            return Err(Stop::Unreadable(format!("a play of version {version}, this program plays {VERSION}")));
        }
        let computers_walk = version > BEFORE_WALKING && next()? != 0;
        let repairs = if version > BEFORE_REPAIRS {
            let marks = next()?;
            Repairs { camp_ends: marks & 1 != 0, nothing_stops: marks & 2 != 0 }
        } else {
            Repairs::default()
        };
        let (mission, simple_weapons) = (next()? as i32, next()? != 0);
        let enemy_is_perfect = next()? != 0;
        let (seed, has_speech) = (next()?, next()? != 0);
        let volumes = [next()? as i16, next()? as i16];
        let mut squads = Vec::new();
        let (count, party) = (next()?, read_party(&mut next)?);
        let recipe = read_recipe(&mut next)?;
        for _ in 0..count {
            let nation = next()? as i32;
            let mut members = Vec::new();
            for _ in 0..next()? {
                let (rank, nation, name) = (next()? as i32, next()? as i32, next()? as i32);
                let person = Person { name, voice: next()? as u8, speaker: next()? as u8, next_word: next()? as u8, next_shout: next()? as u8, next_farewell: next()? as u8 };
                members.push(Member { rank, nation, person });
            }
            squads.push(Squad { nation, members });
        }
        let mut names = Vec::new();
        for _ in 0..next()? {
            let (number, count) = (next()? as i32, next()?);
            names.push((number, (0..count).map(|_| next().map(|letter| letter as u8)).collect::<Result<_, _>>()?));
        }
        Ok((Beginning { choice: Choice { mission, simple_weapons, enemy_is_perfect, squads, party, recipe, seed }, computers_walk, repairs, has_speech, volumes, names }, Replay { version, ..replay }))
    }

    fn number(&mut self) -> Option<u32> {
        take(&mut self.left)
    }

    /// What comes next is no whole step, but the menu of a pause.
    pub fn is_answer_next(&self) -> bool {
        self.left.first().is_some_and(|&kind| kind & (END | ANSWER) == ANSWER)
    }

    /// The next step of the play. An error says that there is none, or that this battle has left the play's way.
    pub fn step<T>(&mut self, world: &mut World, step: impl FnOnce(&mut World, &mut dyn Shell) -> T) -> Result<T, Stop> {
        let (&kind, rest) = self.left.split_first().ok_or(Stop::BrokenOff)?;
        self.left = rest;
        if kind == END {
            return Err(Stop::End);
        }
        if kind & !(NEW_ANSWERS | NOTE | ANSWER | HOLDERS | TAKEN) != 0 {
            return Err(Stop::Unreadable(format!("a step of an unknown kind after {}", self.steps)));
        }
        if kind & TAKEN != 0 {
            let players = self.number().ok_or(Stop::BrokenOff)?;
            take_over(world, players);
        }
        if kind & HOLDERS != 0 {
            let count = self.number().ok_or(Stop::BrokenOff)?;
            self.holders = (0..count).map(|_| self.number().map(holder_of)).collect::<Option<_>>().ok_or(Stop::BrokenOff)?;
        }
        if kind & NEW_ANSWERS != 0 {
            let count = self.number().ok_or(Stop::BrokenOff)?;
            self.answers = (0..count).map(|_| self.number()).collect::<Option<_>>().ok_or(Stop::BrokenOff)?;
        }
        let (heard, mut answering) = Answering::after_heard(&self.answers);
        heard.tell(world);
        world.faults.stick_slips = self.version <= STICK_SLIPS;
        let outcome = step(world, &mut answering);
        self.steps += 1;
        let is_other = !answering.is_used_up() || kind & NOTE != 0 && self.number().ok_or(Stop::BrokenOff)? != note(world);
        if is_other { Err(Stop::OtherWay(self.steps)) } else { Ok(outcome) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::ground::Ground;

    /// Answers with something else in every step.
    struct Dice(u32);

    impl Shell for Dice {
        fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
            self.0 += 1;
            (self.0 / 7, self.0 / 50 * 0x0100_0000)
        }
        fn alarm(&mut self, _: i32, _: i32) -> i32 {
            -1
        }
    }

    /// Stands for a battle: what it is told goes into its random numbers.
    fn step(world: &mut World, shell: &mut dyn Shell) -> u32 {
        let (keys, stick) = shell.keys(0, true);
        world.random.0 = world.random.0.wrapping_mul(31).wrapping_add(keys ^ stick);
        if world.random.0.is_multiple_of(5) {
            world.random.0 ^= shell.alarm(100, 100) as u32;
        }
        world.random.0
    }

    fn beginning() -> Beginning {
        let squads = [1, 2, 4].map(|nation| Squad::recruit(nation, &mut Random(5))).to_vec();
        let party = Party { last_round: Some(20), score_to_win: Some(0), ..Party::new(vec![false, true, false]) };
        Beginning { computers_walk: true, repairs: Repairs { camp_ends: true, nothing_stops: false }, choice: Choice { mission: 25, recipe: Some(Recipe::by_code(Code::of(b"HAMSTER").unwrap(), 2)), simple_weapons: false, enemy_is_perfect: true, squads, party: Some(party), seed: 0xcafe_babe }, has_speech: true, volumes: [100, -1], names: vec![(1003, vec![65, 0x89])] }
    }

    fn world() -> World {
        World::new(Ground { heights: vec![0; 64 * 64], tiles: vec![Default::default(); 64 * 64] })
    }

    fn play(steps: usize) -> (Vec<u8>, Vec<u32>) {
        let (mut file, mut world, mut dice) = (Vec::new(), world(), Dice(0));
        let mut recorder = Recorder::begin(&mut file, &beginning()).unwrap();
        let outcomes = (0..steps).map(|_| recorder.step(&mut world, &Heard { voice: 1, speaker: None, sounds: vec![(ThingId(3), Some(8)), (ThingId(4), None)] }, &mut dice, step).unwrap()).collect();
        recorder.end().unwrap();
        (file, outcomes)
    }

    #[test]
    fn a_play_comes_back_as_it_was() {
        let (file, outcomes) = play(200);
        let (read, mut replay) = Replay::read(&file).unwrap();
        assert_eq!(format!("{read:?}"), format!("{:?}", beginning()));
        let mut world = world();
        for outcome in outcomes {
            assert_eq!(replay.step(&mut world, step), Ok(outcome));
        }
        assert_eq!(replay.step(&mut world, step), Err(Stop::End));
    }

    /// Plays from before the switches say nothing about them, and were made with everything repaired.
    #[test]
    fn an_older_play_has_the_repairs() {
        let (mut file, _) = play(200);
        let (version, repairs) = (MARK.len(), MARK.len() + 2);
        assert_eq!((u32::from(file[version]), file[repairs]), (VERSION, 1), "only the camp is repaired in it");
        file[version] = 7;
        file.remove(repairs);
        let (read, mut replay) = Replay::read(&file).unwrap();
        assert_eq!((read.repairs, read.choice.mission), (Repairs { camp_ends: true, nothing_stops: true }, 25));
        let mut world = world();
        assert_eq!((0..200).filter(|_| replay.step(&mut world, step).is_ok()).count(), 200);
    }

    #[test]
    fn who_holds_what_comes_back() {
        let first = vec![Some(Holder::Pad(2)), None, Some(Holder::Keyboard)];
        let later = vec![None, None, Some(Holder::Pad(1))];
        let (mut file, mut world, mut dice) = (Vec::new(), world(), Dice(0));
        let mut recorder = Recorder::begin(&mut file, &beginning()).unwrap();
        for number in 0..60 {
            match number {
                0 => recorder.hold(first.clone()),
                30 => recorder.hold(later.clone()),
                _ => {}
            }
            recorder.step(&mut world, &Heard::default(), &mut dice, step).unwrap();
        }
        recorder.end().unwrap();
        let (_, mut replay) = Replay::read(&file).unwrap();
        let mut world = self::world();
        for number in 0..60 {
            assert!(replay.step(&mut world, step).is_ok());
            assert_eq!(&replay.holders, if number < 30 { &first } else { &later });
        }
        assert_eq!(replay.step(&mut world, step), Err(Stop::End));
    }

    #[test]
    fn another_way_and_a_broken_file_are_noticed() {
        let (file, _) = play(200);
        let run = |file: &[u8], first: u32| {
            let (_, mut replay) = Replay::read(file).unwrap();
            let mut world = world();
            world.random.0 = first;
            loop {
                if let Err(stop) = replay.step(&mut world, step) {
                    return stop;
                }
            }
        };
        assert_eq!(run(&file, world().random.0), Stop::End);
        assert!(matches!(run(&file, 77), Stop::OtherWay(step) if step <= NOTE_EVERY));
        assert_eq!(run(&file[..file.len() - 40], world().random.0), Stop::BrokenOff);
        assert!(matches!(Replay::read(b"HOGSPLAY\x63"), Err(Stop::Unreadable(_))));
        assert!(Replay::read(b"something").is_err());
    }
}
