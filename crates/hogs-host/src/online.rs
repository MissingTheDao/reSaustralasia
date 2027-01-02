//! One battle on two to four PCs. Each of them computes all of it, and only what a recording would hold travels: what the battle is told and answered in each step.
//! Every step is decided by one of them, that of whoever is at play, and both know from the battle itself which one it is. The other one takes the same
//! step with the same answers a moment later, compares where that leads, and says where it stands itself. So neither has to take anything back, and a
//! difference shows in the step in which it begins.
//!
//! With three or four all lines go to the host, who passes every step on and hears from each where it has led. If one of them leaves, the host says so, and
//! whoever decides next lets the computer take over before that step: so it is the same step for all. If the host leaves, it is over for everybody.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use hogs_sim::game::Shell;
use hogs_sim::stage;
use hogs_sim::world::World;

use crate::line::{Arrival, Line};
use crate::meeting::Meeting;
use crate::nearby::is_writable;
use crate::recording::{note, put, take, Heard, Recorder};
use crate::room::{Mine, Standing};

/// Goes up when a message changes, or the battle in such a way that two programs would no longer play the same.
const VERSION: u32 = 2;
/// Steps that the other PC may be behind before whoever plays has to wait for it: two seconds.
const MOST_BEHIND: usize = 50;
/// After so long without a step one is told that the other player is waited for.
const TELL_AFTER: Duration = Duration::from_secs(1);
/// After so long one need not wait any more, even if the other PC still answers: only steps count.
const LONG_ENOUGH: Duration = Duration::from_secs(30);
/// More numbers than this no step has.
const MOST_ANSWERS: usize = 4096;
/// More players than these no battle has.
const MOST_PLAYERS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The first thing each of them says.
    Hello { version: u32, program: String },
    /// What was settled before the battle, as a recording begins with it, and for each player the PC that plays him.
    /// `me`: the one that hears this. `pass`: by it they know each other again when the line has broken.
    Begins { pass: u32, me: u8, places: Vec<u8>, beginning: Vec<u8> },
    /// The battle is open here, and stands so.
    Ready { state: u32 },
    /// Without answers they are those of the step before. `taken`: players whom the computer takes over before it, a bit for each.
    Step { number: u32, is_answer: bool, taken: u32, state: u32, answers: Option<Vec<u32>> },
    /// This step was taken after the other PC, and the battle stands so here.
    Followed { number: u32, state: u32 },
    /// The battles are no longer the same after this step.
    Parted { number: u32 },
    /// Nothing has happened, but there is somebody.
    StillHere,
    Leaves,
    /// After the line had broken: so many steps were taken here.
    Again { pass: u32, steps: u32 },
    /// Nobody waits here any more: whoever hears that has lost.
    TooLate,
    /// From the host: this PC has left, and others are still there.
    Gone { pc: u8 },
    /// In a room, before the battle: how it stands, and which PC in it the one is that hears this.
    Room { me: u8, standing: Box<Standing> },
    /// What belongs to the one that says it.
    Mine(Mine),
    /// No place is free.
    Full,
    /// The battle begins as the room stands. The names are those of the host's language.
    Start { pass: u32, seed: u32, names: Vec<(i32, Vec<u8>)> },
}

impl Message {
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut numbers = |numbers: &[u32]| numbers.iter().for_each(|&number| put(&mut out, number));
        match self {
            Message::Hello { version, .. } => numbers(&[0, *version]),
            Message::Begins { pass, me, places, .. } => {
                numbers(&[1, *pass, (*me).into(), places.len() as u32]);
                places.iter().for_each(|&place| numbers(&[place.into()]));
            }
            Message::Ready { state } => numbers(&[2, *state]),
            Message::Step { number, is_answer, taken, state, answers } => {
                numbers(&[3, *number, (*is_answer).into(), *taken, *state, answers.as_ref().map_or(0, |all| all.len() as u32 + 1)]);
                numbers(answers.as_deref().unwrap_or_default());
            }
            Message::Followed { number, state } => numbers(&[4, *number, *state]),
            Message::Parted { number } => numbers(&[5, *number]),
            Message::StillHere => numbers(&[6]),
            Message::Leaves => numbers(&[7]),
            Message::Again { pass, steps } => numbers(&[8, *pass, *steps]),
            Message::TooLate => numbers(&[9]),
            Message::Gone { pc } => numbers(&[10, (*pc).into()]),
            Message::Room { me, .. } => numbers(&[11, (*me).into()]),
            Message::Mine(_) => numbers(&[12]),
            Message::Full => numbers(&[13]),
            Message::Start { pass, seed, names } => {
                numbers(&[14, *pass, *seed, names.len() as u32]);
                for (number, letters) in names {
                    numbers(&[*number as u32, letters.len() as u32]);
                    letters.iter().for_each(|&letter| numbers(&[letter.into()]));
                }
            }
        }
        match self {
            Message::Hello { program, .. } => out.extend(program.bytes()),
            Message::Begins { beginning, .. } => out.extend(beginning),
            Message::Room { standing, .. } => standing.put(&mut out),
            Message::Mine(mine) => mine.put(&mut out),
            _ => {}
        }
        out
    }

    /// Nothing: this is no message. It may come from anywhere, so nothing in it is believed.
    pub fn read(mut left: &[u8]) -> Option<Message> {
        let left = &mut left;
        let message = match take(left)? {
            0 => Message::Hello { version: take(left)?, program: String::from_utf8_lossy(std::mem::take(left)).into_owned() },
            1 => {
                let (pass, me) = (take(left)?, take(left)?.try_into().ok()?);
                let count = take(left).filter(|&count| count as usize <= MOST_PLAYERS)?;
                let places = (0..count).map(|_| take(left).and_then(|place| place.try_into().ok())).collect::<Option<_>>()?;
                Message::Begins { pass, me, places, beginning: std::mem::take(left).to_vec() }
            }
            2 => Message::Ready { state: take(left)? },
            3 => {
                let (number, is_answer, taken, state) = (take(left)?, take(left)? != 0, take(left)?, take(left)?);
                let count = take(left)?.checked_sub(1);
                if count.is_some_and(|count| count as usize > MOST_ANSWERS) {
                    return None;
                }
                let answers = count.map(|count| (0..count).map(|_| take(left)).collect::<Option<_>>()).map_or(Some(None), |all| all.map(Some))?;
                Message::Step { number, is_answer, taken, state, answers }
            }
            4 => Message::Followed { number: take(left)?, state: take(left)? },
            5 => Message::Parted { number: take(left)? },
            6 => Message::StillHere,
            7 => Message::Leaves,
            8 => Message::Again { pass: take(left)?, steps: take(left)? },
            9 => Message::TooLate,
            10 => Message::Gone { pc: take(left)?.try_into().ok()? },
            11 => Message::Room { me: take(left)?.try_into().ok()?, standing: Box::new(Standing::take(left)?) },
            12 => Message::Mine(Mine::take(left)?),
            13 => Message::Full,
            14 => {
                /// Four squads of eight pigs, and how they are called.
                const MOST_NAMES: u32 = 36;
                /// No name of the game is longer.
                const LONGEST: u32 = 40;
                let (pass, seed) = (take(left)?, take(left)?);
                let count = take(left).filter(|&count| count <= MOST_NAMES)?;
                let mut name = || {
                    let (number, length) = (take(left)? as i32, take(left).filter(|&length| length <= LONGEST)?);
                    let letters = (0..length).map(|_| take(left).and_then(|letter| letter.try_into().ok()).filter(|&letter| is_writable(letter))).collect::<Option<_>>()?;
                    Some((number, letters))
                };
                let names = (0..count).map(|_| name()).collect::<Option<_>>()?;
                Message::Start { pass, seed, names }
            }
            _ => return None,
        };
        left.is_empty().then_some(message)
    }
}

/// Why the battle can not go on on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The other one has said goodbye, or the line has broken and nobody came back.
    Left,
    /// The other one has waited long enough for this one.
    TooLate,
    /// They are no longer the same after this step.
    Parted(u32),
    /// What comes makes no sense.
    Garbled,
    /// The host of three or four has left, and with them all lines: it is over, and nobody has won.
    HostLeft,
    /// This one leaves three or four, and the others play on.
    ILeave,
}

/// The player whose PC decides the next step: the one at play, and while the computer plays the first person, who may pause then.
pub fn decides(world: &World) -> usize {
    let (players, at_play) = (&world.stage.players, world.stage.at_play);
    if players.get(at_play).is_some_and(|seat| !seat.by_computer) { at_play } else { players.iter().position(|seat| !seat.by_computer).unwrap_or(0) }
}

struct Decided {
    /// The PC it came from, which need not have decided it.
    from: u8,
    number: u32,
    is_answer: bool,
    taken: u32,
    state: u32,
    answers: Option<Vec<u32>>,
}

/// The way to another PC.
enum State {
    There(Line),
    /// It is dead. What had come before is still played.
    Broken,
    /// Both look for each other again. With the new line comes how many steps the other one has taken.
    Returns(Receiver<(Line, u32)>),
    Gone,
}

/// Another PC, and how one gets there.
pub struct Peer {
    pub pc: u8,
    state: State,
    /// How they find each other again. None: a broken line is the end.
    meeting: Option<Meeting>,
    pass: u32,
    /// Steps said to it that it has not taken yet, and how the battle stood after each. They are said again when the line comes back.
    unconfirmed: VecDeque<(u32, u32, Message)>,
    is_ready: bool,
}

impl Peer {
    pub fn new(pc: u8, line: Line, meeting: Option<Meeting>, pass: u32) -> Peer {
        Peer { pc, state: State::There(line), meeting, pass, unconfirmed: VecDeque::new(), is_ready: false }
    }

    fn say(&mut self, message: &Message) {
        if let State::There(line) = &mut self.state {
            line.send(message);
        }
    }

    fn say_step(&mut self, number: u32, state: u32, message: &Message) {
        self.say(message);
        self.unconfirmed.push_back((number, state, message.clone()));
    }

    fn is_there(&self) -> bool {
        matches!(self.state, State::There(_))
    }

    /// It has taken so many steps, and did not get what was said after them. `here`: as many as were taken here. `false`: that can not be.
    fn go_on_with(&mut self, line: Line, steps: u32, here: u32, opened_as: u32) -> bool {
        self.state = State::There(line);
        self.say(&Message::Ready { state: opened_as });
        self.unconfirmed.retain(|&(number, ..)| number > steps);
        // Every step that is missing there has to be here.
        if steps < here && self.unconfirmed.front().is_none_or(|&(number, ..)| number != steps + 1) {
            return false;
        }
        let missing = std::mem::take(&mut self.unconfirmed);
        missing.iter().for_each(|(.., message)| self.say(message));
        self.unconfirmed = missing;
        true
    }
}

/// The PC that has opened the room. All others only know this one.
pub const HOST: u8 = 0;

/// One end of a battle on several PCs.
pub struct Link {
    /// Of the host all others, and of the others the host alone.
    peers: Vec<Peer>,
    /// For each player the PC that plays them.
    places: Vec<u8>,
    me: u8,
    steps: u32,
    /// Steps of others that were not taken here yet.
    waiting: VecDeque<Decided>,
    /// PCs that have left while others play on, and whether the computer has taken over for them.
    gone: Vec<(u8, bool)>,
    /// Whether the last step was decided here.
    was_mine: bool,
    /// The battle has come to its end: who has won stands fast, whoever leaves now.
    is_over: bool,
    /// Since when no step could be taken that was due.
    stuck: Option<Instant>,
    opened_as: u32,
    trouble: Option<Trouble>,
}

impl Link {
    pub fn new(peers: Vec<Peer>, places: Vec<u8>, me: u8) -> Link {
        Link { peers, was_mine: false, is_over: false, stuck: None, places, me, steps: 0, waiting: VecDeque::new(), gone: Vec::new(), opened_as: 0, trouble: None }
    }

    /// Before the first step. All say how their battle stands, and none begins before the others are there.
    pub fn open(&mut self, world: &World) {
        self.opened_as = note(world);
        self.say(&Message::Ready { state: self.opened_as });
    }

    fn say(&mut self, message: &Message) {
        self.peers.iter_mut().for_each(|peer| peer.say(message));
    }

    /// PCs with a person that have not left, this one among them.
    fn pcs(&self) -> usize {
        let mut pcs = self.places.clone();
        pcs.sort_unstable();
        pcs.dedup();
        pcs.iter().filter(|pc| self.gone.iter().all(|(gone, _)| gone != *pc)).count()
    }

    /// Three or four have begun, and more than two are left.
    fn others_play_on(&self) -> bool {
        self.pcs() > 2
    }

    /// The PC that decides the next step. For one that has left the host does.
    fn decider(&self, world: &World) -> Option<u8> {
        let &pc = self.places.get(decides(world))?;
        Some(if self.gone.iter().any(|&(gone, _)| gone == pc) { HOST } else { pc })
    }

    pub fn is_mine(&self, world: &World) -> bool {
        self.decider(world) == Some(self.me)
    }

    pub fn is_host(&self) -> bool {
        self.me == HOST
    }

    pub fn steps(&self) -> u32 {
        self.steps
    }

    /// Steps of others that are still to be taken here.
    pub fn behind(&self) -> usize {
        self.waiting.len()
    }

    /// The battle was left, by this PC or by the last other one: whoever stays has won, unless it had come to its end before.
    pub fn leave(&self, world: &mut World, by_me: bool) {
        if self.is_over {
            return;
        }
        let stage = &mut world.stage;
        let stays = |place: u8| (place == self.me) != by_me && self.gone.iter().all(|&(gone, _)| gone != place);
        let winner = self.places.iter().zip(&stage.players).position(|(&place, seat)| stays(place) && !seat.by_computer);
        stage.winners.iter_mut().enumerate().for_each(|(player, wins)| *wins = Some(player) == winner);
    }

    /// Whoever leaves now gives the battle to the other one.
    pub fn is_between_two(&self) -> bool {
        !self.others_play_on()
    }

    pub fn is_over(&self) -> bool {
        self.is_over
    }

    pub fn was_mine(&self) -> bool {
        self.was_mine
    }

    /// For so long that one should be told.
    pub fn waits(&self) -> bool {
        self.stuck.is_some_and(|since| since.elapsed() > TELL_AFTER)
    }

    pub fn may_give_up(&self) -> bool {
        self.trouble.is_none() && self.stuck.is_some_and(|since| since.elapsed() > LONG_ENOUGH)
    }

    /// Does not wait any more. Whoever was waited for counts as gone: for the host one of the others, and for the others the host.
    pub fn give_up(&mut self, world: &World) {
        let awaited = self.decider(world).filter(|&pc| pc != self.me);
        let is_awaited = |peer: &Peer| !peer.is_ready || !peer.is_there() || peer.unconfirmed.len() >= MOST_BEHIND || self.peers.len() == 1 || awaited == Some(peer.pc);
        for pc in self.peers.iter().filter(|peer| is_awaited(peer)).map(|peer| peer.pc).collect::<Vec<_>>() {
            self.waiting.retain(|step| step.from != pc);
            if let Some(peer) = self.peers.iter_mut().find(|peer| peer.pc == pc) {
                peer.say(&Message::TooLate);
            }
            self.lose(pc);
        }
        self.stuck = None;
    }

    /// Whoever has left may still have sent steps before.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble.filter(|trouble| self.waiting.is_empty() || !matches!(trouble, Trouble::Left | Trouble::HostLeft))
    }

    fn part(&mut self, number: u32) {
        self.trouble = Some(Trouble::Parted(number));
        self.say(&Message::Parted { number });
    }

    /// This PC has left. Everything it had decided before was taken here already, or belongs to the end.
    fn lose(&mut self, pc: u8) {
        let Some(at) = self.peers.iter().position(|peer| peer.pc == pc) else { return };
        if !self.others_play_on() {
            self.peers[at].state = State::Gone;
            self.trouble.get_or_insert(Trouble::Left);
            return;
        }
        if pc == HOST {
            self.peers[at].state = State::Gone;
            self.trouble.get_or_insert(Trouble::HostLeft);
            return;
        }
        if let State::There(line) = self.peers.remove(at).state {
            // It may wait for its last words, and the game does not.
            std::thread::spawn(|| line.end());
        }
        self.gone.push((pc, false));
        self.say(&Message::Gone { pc });
    }

    /// What has come since then.
    pub fn listen(&mut self) {
        for pc in self.peers.iter().map(|peer| peer.pc).collect::<Vec<_>>() {
            while self.trouble.is_none() {
                // Steps of one who leaves come first.
                let Some(peer) = self.peers.iter_mut().find(|peer| peer.pc == pc) else { break };
                let State::There(line) = &mut peer.state else { break };
                let Some(arrival) = line.heard() else { break };
                self.hear(pc, arrival);
            }
        }
        self.look_for_each_other();
    }

    fn hear(&mut self, pc: u8, arrival: Arrival) {
        let Some(peer) = self.peers.iter_mut().find(|peer| peer.pc == pc) else { return };
        match arrival {
            Arrival::Message(Message::Ready { state }) if state == self.opened_as => peer.is_ready = true,
            Arrival::Message(Message::Ready { .. }) => self.part(0),
            Arrival::Message(Message::Step { number, is_answer, taken, state, answers }) => self.waiting.push_back(Decided { from: pc, number, is_answer, taken, state, answers }),
            Arrival::Message(Message::Followed { number, state }) => match peer.unconfirmed.pop_front() {
                Some((mine, stood, _)) if (mine, stood) == (number, state) => {}
                Some((mine, ..)) => self.part(mine),
                None => self.trouble = Some(Trouble::Garbled),
            },
            Arrival::Message(Message::Parted { number }) => self.part(number),
            Arrival::Message(Message::StillHere) => {}
            // What it has said before is played first.
            Arrival::Message(Message::Leaves) => (peer.state, peer.meeting) = (State::Broken, None),
            Arrival::Message(Message::TooLate) => self.trouble = Some(Trouble::TooLate),
            Arrival::Message(Message::Gone { pc: gone }) if pc == HOST && ![HOST, self.me].contains(&gone) && self.gone.iter().all(|&(known, _)| known != gone) => {
                self.gone.push((gone, false));
            }
            Arrival::Gone | Arrival::Silent => {
                if let State::There(line) = std::mem::replace(&mut peer.state, State::Broken) {
                    line.cut();
                }
            }
            Arrival::Message(Message::Hello { .. } | Message::Begins { .. } | Message::Again { .. } | Message::Gone { .. } | Message::Room { .. } | Message::Mine(_) | Message::Full | Message::Start { .. }) | Arrival::Garbled => self.trouble = Some(Trouble::Garbled),
        }
    }

    /// When a line has broken. From then until it is back that one takes no step, so both know how far each of them has come.
    fn look_for_each_other(&mut self) {
        let Link { peers, waiting, steps, opened_as, trouble, .. } = self;
        let mut lost = Vec::new();
        for peer in peers.iter_mut() {
            match &peer.state {
                State::Broken if waiting.iter().all(|step| step.from != peer.pc) => match &peer.meeting {
                    Some(meeting) => peer.state = State::Returns(meeting.again(peer.pass, *steps)),
                    None => lost.push(peer.pc),
                },
                State::Returns(coming) => match coming.try_recv() {
                    Ok((line, taken)) => {
                        if !peer.go_on_with(line, taken, *steps, *opened_as) {
                            *trouble = Some(Trouble::Garbled);
                        }
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => lost.push(peer.pc),
                },
                _ => {}
            }
        }
        lost.into_iter().for_each(|pc| self.lose(pc));
    }

    /// Whether the next step can be taken now: decided here, or after another PC.
    pub fn can_step(&mut self, world: &World) -> bool {
        let is_ready = self.peers.iter().all(|peer| peer.is_ready);
        let keeps_up = |peer: &Peer| peer.unconfirmed.len() < MOST_BEHIND;
        let can = self.trouble().is_none() && is_ready && if self.is_mine(world) {
            self.peers.iter().all(|peer| peer.is_there() && keeps_up(peer))
        } else {
            self.waiting.front().is_some_and(|step| self.peers.iter().all(|peer| peer.pc == step.from || keeps_up(peer)))
        };
        if can {
            self.stuck = None;
        } else {
            self.stuck.get_or_insert_with(Instant::now);
        }
        can
    }

    /// What comes next is no whole step, but the menu of a pause.
    pub fn is_answer_next(&self) -> bool {
        self.waiting.front().is_some_and(|next| next.is_answer)
    }

    /// The players of all that have left and are still taken for persons.
    fn to_take(&self) -> u32 {
        let is_left = |place: u8| self.gone.iter().any(|&(pc, is_taken)| pc == place && !is_taken);
        self.places.iter().enumerate().filter(|&(_, &place)| is_left(place)).map(|(player, _)| 1 << player).sum()
    }

    /// One who has left just now may still be missing among them, if somebody else has decided: then another step brings it.
    fn take_over<W: Write>(&mut self, recorder: &mut Recorder<W>, world: &mut World, players: u32) {
        if players == 0 {
            return;
        }
        recorder.take_over(world, players);
        let Link { places, gone, .. } = self;
        for (pc, is_taken) in gone {
            *is_taken |= places.iter().enumerate().any(|(player, place)| place == pc && players >> player & 1 != 0);
        }
    }

    /// A step that is decided here. `is_answer`: only the menu of a pause.
    pub fn decide<W: Write, T>(
        &mut self, recorder: &mut Recorder<W>, world: &mut World, is_answer: bool, before: &Heard, shell: &mut dyn Shell, step: impl FnOnce(&mut World, &mut dyn Shell) -> T,
    ) -> std::io::Result<T> {
        let last = recorder.last().to_vec();
        let taken = self.to_take();
        self.take_over(recorder, world, taken);
        let outcome = if is_answer { recorder.answer(world, before, shell, step)? } else { recorder.step(world, before, shell, step)? };
        self.was_mine = true;
        if world.stage.state == stage::State::Left && self.others_play_on() {
            // That is no step for the others: they hear that this one leaves, and go on from the one before.
            self.trouble = Some(Trouble::ILeave);
            return Ok(outcome);
        }
        self.steps += 1;
        self.is_over |= world.stage.state == stage::State::Over;
        let (number, state) = (self.steps, note(world));
        let message = Message::Step { number, is_answer, taken, state, answers: (recorder.last() != last).then(|| recorder.last().to_vec()) };
        self.peers.iter_mut().for_each(|peer| peer.say_step(number, state, &message));
        Ok(outcome)
    }

    /// A step that another PC has decided. Nothing: none has come, or the battles are no longer the same. Then there is a [`Link::trouble`].
    pub fn follow<W: Write, T>(&mut self, recorder: &mut Recorder<W>, world: &mut World, step: impl FnOnce(&mut World, &mut dyn Shell) -> T) -> std::io::Result<Option<T>> {
        let Some(Decided { from, number, is_answer, taken, state, answers }) = self.waiting.pop_front() else { return Ok(None) };
        // The host knows who may decide. The others take it from him.
        let may = self.me != HOST || self.decider(world) == Some(from);
        if !may || taken & !self.to_take() != 0 {
            self.trouble = Some(Trouble::Garbled);
            return Ok(None);
        }
        self.take_over(recorder, world, taken);
        self.steps += 1;
        self.was_mine = false;
        let numbers = answers.clone().unwrap_or_else(|| recorder.last().to_vec());
        let outcome = if number == self.steps { recorder.follow(world, &numbers, is_answer, step)? } else { None };
        self.is_over |= world.stage.state == stage::State::Over;
        let here = note(world);
        if outcome.is_none() || here != state {
            self.part(self.steps);
            return Ok(None);
        }
        let message = Message::Step { number, is_answer, taken, state, answers };
        for peer in &mut self.peers {
            if peer.pc == from { peer.say(&Message::Followed { number, state: here }) } else { peer.say_step(number, state, &message) }
        }
        Ok(outcome)
    }

    /// Says goodbye, and waits a moment until everything that was said before is out.
    pub fn end(self) {
        let lines = self.peers.into_iter().filter_map(|peer| if let State::There(line) = peer.state { Some(line) } else { None });
        let ends: Vec<_> = lines.map(|line| std::thread::spawn(|| line.end())).collect();
        ends.into_iter().for_each(|end| { let _ = end.join(); });
    }
}

/// What a PC has to say first, and hear. Nothing yet: the other one has not said it.
pub fn hello() -> Message {
    Message::Hello { version: VERSION, program: env!("CARGO_PKG_VERSION").into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_come_back_as_they_were() {
        let all = [
            hello(),
            Message::Again { pass: 5, steps: 6 },
            Message::Begins { pass: 77, me: 2, places: vec![0, 1, 0], beginning: vec![72, 0, 255] },
            Message::Ready { state: 0xcafe_babe },
            Message::Step { number: 300, is_answer: false, taken: 5, state: u32::MAX, answers: None },
            Message::Step { number: 301, is_answer: true, taken: 0, state: 0, answers: Some(vec![0, 9, u32::MAX]) },
            Message::Step { number: 302, is_answer: true, taken: 0, state: 0, answers: Some(vec![]) },
            Message::Followed { number: 7, state: 8 },
            Message::Parted { number: 9 },
            Message::StillHere,
            Message::Leaves,
            Message::TooLate,
            Message::Gone { pc: 3 },
        ];
        for message in all {
            let bytes = message.bytes();
            assert_eq!(Message::read(&bytes), Some(message.clone()));
            if !matches!(message, Message::Hello { .. } | Message::Begins { .. }) {
                assert_eq!(Message::read(&[&bytes[..], &[0]].concat()), None, "something behind it");
                assert_eq!(Message::read(&bytes[..bytes.len() - 1]), None, "cut short");
            }
        }
    }

    #[test]
    fn nonsense_is_no_message() {
        let of = |numbers: &[u32]| numbers.iter().fold(Vec::new(), |mut out, &number| { put(&mut out, number); out });
        assert_eq!(Message::read(&[]), None);
        assert_eq!(Message::read(&of(&[99])), None);
        assert_eq!(Message::read(&of(&[1, 0, 1, u32::MAX])), None, "too many players");
        assert_eq!(Message::read(&of(&[1, 0, 1, 1, 256])), None, "no such PC");
        assert_eq!(Message::read(&of(&[3, 1, 0, 0, 0, u32::MAX])), None, "too many answers");
        assert_eq!(Message::read(&[0xff; 9]), None, "a number without an end");
    }
}
