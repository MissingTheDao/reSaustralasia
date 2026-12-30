//! The sounds of the battle: who gets one of the twenty-four voices, how long he has it, and how he is heard while things and
//! the camera move. A sound lasts as many steps of the battle as it has samples for, whether it is heard or not: the battle
//! asks whether a pig still groans, and has to get the same answer every time.

use std::collections::HashMap;
use std::ops::Range;

use hogs_sim::battle_step::STEP_TIME;
use hogs_sim::world::ThingId;

use crate::level::{below_speech, frequency, loudness, side, Listener, Tone, Volumes};
use crate::player::{Group, Live, Player, Samples};

/// Four voices for what goes on and on, eight for what must be heard and for what things say, and twelve for the rest.
const ENDLESS: Range<usize> = 0..4;
const KEPT: Range<usize> = 4..12;
const COMMON: Range<usize> = 12..24;
const VOICES: usize = 24;
/// These go on without being heard while the game is paused. The common ones end.
const LASTING: usize = COMMON.start;

/// The number of a sound that could not begin.
pub const NOT_HEARD: i32 = -1;
/// Numbers begin again after this one.
const LAST_NUMBER: i32 = 9999;

/// A sound from a file.
pub struct Clip {
    pub frames: usize,
    /// Pictures of the sound in a second.
    pub rate: u32,
    pub samples: Samples,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lasts {
    Once,
    Endless,
    /// Endless too, but it takes one of the voices for what must be heard.
    Motor,
}

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Not from the battlefield: with full volume, from this side.
    Side(i16),
    Place([i16; 3]),
    /// It goes with the thing.
    Thing(ThingId, [i16; 3]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub number: i32,
    pub volume: i16,
    pub pitch: i32,
    /// 2 has to be heard. Of the others a voice is taken by those with the same number or a higher one.
    pub sort: u8,
    pub lasts: Lasts,
    pub from: Origin,
}

/// How things are for one who listens, at the moment.
#[derive(Debug, Clone, Copy)]
pub struct Hearing {
    pub listener: Listener,
    pub volumes: Volumes,
    /// Somebody speaks.
    pub speech: bool,
}

/// The number of the sound a thing makes, for the battle: it asks for it. `None` once it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    pub thing: ThingId,
    pub sound: Option<i32>,
}

#[derive(Debug, Clone, Default)]
struct Voice {
    /// The number the battle knows the sound by. 0 is also what a free voice has.
    number: i32,
    is_used: bool,
    clip: usize,
    sort: u8,
    loops: bool,
    follows: Option<ThingId>,
    /// Before distance and settings.
    volume: i16,
    tone: Tone,
    /// The way to where it comes from, see [`Listener::direction_of`]. None: from no place.
    from: Option<i32>,
    /// Pictures of the sound so far, in thousandths.
    played: u64,
    live: Live,
}

/// What a voice plays just now, for comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    pub number: i32,
    pub clip: usize,
    pub sort: u8,
    /// Before distance and settings.
    pub volume: i16,
    pub loops: bool,
    pub thing: Option<ThingId>,
    pub tone: Tone,
}

pub struct Effects {
    clips: Vec<Clip>,
    voices: Vec<Voice>,
    /// The common voice that is asked first.
    next: usize,
    next_number: i32,
    is_held: bool,
    /// The volumes from before the pause.
    before_pause: [i16; LASTING],
    /// The last sound of each thing, as long as it lasts.
    of_things: HashMap<ThingId, i32>,
    notes: Vec<Note>,
}

impl Effects {
    pub fn new(clips: Vec<Clip>) -> Effects {
        Effects {
            clips,
            voices: vec![Voice::default(); VOICES],
            next: COMMON.start,
            next_number: 0,
            is_held: false,
            before_pause: [0; LASTING],
            of_things: HashMap::new(),
            notes: Vec::new(),
        }
    }

    /// Begins a sound and gives its number, or [`NOT_HEARD`].
    pub fn start(&mut self, order: Order, hearing: &Hearing, player: &mut Player) -> i32 {
        let Some(clip) = usize::try_from(order.number).ok().filter(|&clip| clip < self.clips.len()) else { return NOT_HEARD };
        let Some(at) = self.free_voice(&order) else { return NOT_HEARD };
        self.end_voice(at, player);
        let volume = below_speech(order.volume, hearing.speech);
        let ((heard, pan), follows) = match order.from {
            Origin::Side(pan) => ((volume, pan), None),
            Origin::Place(place) => (hearing.listener.hear_first(place, volume), None),
            Origin::Thing(thing, place) => (hearing.listener.hear_first(place, volume), Some(thing)),
        };
        let from = match order.from {
            Origin::Side(_) => None,
            Origin::Place(place) | Origin::Thing(_, place) => Some(hearing.listener.direction_of(place)),
        };
        let Clip { rate, ref samples, .. } = self.clips[clip];
        let tone = Tone { loudness: loudness(heard, hearing.volumes), side: side(pan), frequency: frequency(rate, order.pitch) };
        let loops = order.lasts != Lasts::Once;
        let number = self.next_number;
        self.next_number = if number == LAST_NUMBER { 0 } else { number + 1 };
        self.voices[at] = Voice {
            number,
            is_used: true,
            clip,
            sort: order.sort,
            loops,
            follows,
            volume: volume.clamp(0, 100),
            tone,
            from,
            played: 0,
            live: player.start(Group::Effects, samples, tone, from, loops),
        };
        if COMMON.contains(&at) {
            self.next = after(at);
        }
        if let Some(thing) = follows {
            self.of_things.insert(thing, number);
            self.notes.push(Note { thing, sound: Some(number) });
        }
        number
    }

    /// Whoever must be heard takes a voice nobody has, or is not heard. The others take their voices in turn, also from somebody
    /// who is still heard, if that one is not more important.
    fn free_voice(&mut self, order: &Order) -> Option<usize> {
        let must_be_heard = order.lasts != Lasts::Once || order.sort == 2 || matches!(order.from, Origin::Thing(..));
        if must_be_heard {
            let mut voices = if order.lasts == Lasts::Endless { ENDLESS } else { KEPT };
            return voices.find(|&at| !self.voices[at].is_used);
        }
        for _ in COMMON {
            if self.voices[self.next].sort <= order.sort {
                return Some(self.next);
            }
            self.next = after(self.next);
        }
        None
    }

    /// One step of the battle has gone by. `place` tells where a thing is, if it still exists.
    pub fn step(&mut self, hearing: &Hearing, place: &dyn Fn(ThingId) -> Option<[i16; 3]>, player: &mut Player) {
        for at in 0..VOICES {
            let voice = &mut self.voices[at];
            if !voice.is_used {
                continue;
            }
            voice.played += u64::from(voice.tone.frequency) * u64::from(STEP_TIME);
            if !voice.loops && voice.played >= self.clips[voice.clip].frames as u64 * 1000 {
                // It ends by itself. What is still on its way to the loudspeakers is not cut off.
                voice.live = None;
                self.end_voice(at, player);
            }
        }
        for at in 0..LASTING {
            let Voice { number, follows: Some(thing), volume, .. } = self.voices[at] else { continue };
            match place(thing) {
                Some(place) => {
                    let (heard, pan) = hearing.listener.hear(place, volume);
                    let tone = Tone { loudness: loudness(heard, hearing.volumes), side: side(pan), ..self.voices[at].tone };
                    let from = Some(hearing.listener.direction_of(place));
                    if self.voices[at].from != from {
                        self.voices[at].from = from;
                        player.turn(self.voices[at].live, from);
                    }
                    self.set_tone(at, tone, player);
                }
                // The last sound of a thing ends with it. Earlier ones run out where they were.
                None if self.voices[at].loops || self.of_things.get(&thing) == Some(&number) => self.end_voice(at, player),
                None => {}
            }
        }
    }

    /// Ends a sound by its number.
    pub fn end(&mut self, number: i32, player: &mut Player) {
        for at in 0..VOICES {
            if self.voices[at].is_used && self.voices[at].number == number {
                self.end_voice(at, player);
            }
        }
    }

    pub fn set_volume(&mut self, number: i32, mut volume: i16, hearing: &Hearing, player: &mut Player) {
        for at in 0..VOICES {
            if self.voices[at].number != number {
                continue;
            }
            // A fault of the original: free voices have the number 0, too, and each of them makes the first sound of a battle
            // quieter once more.
            volume = below_speech(volume, hearing.speech);
            if self.voices[at].is_used && !(self.is_held && at < LASTING) {
                self.set_volume_at(at, volume, hearing.volumes, player);
            }
        }
    }

    pub fn set_pitch(&mut self, number: i32, pitch: i32, player: &mut Player) {
        for at in 0..VOICES {
            if self.voices[at].is_used && self.voices[at].number == number {
                let tone = Tone { frequency: frequency(self.clips[self.voices[at].clip].rate, pitch), ..self.voices[at].tone };
                self.set_tone(at, tone, player);
            }
        }
    }

    /// The game is paused. What lasts goes on unheard, the rest ends.
    pub fn hold(&mut self, volumes: Volumes, player: &mut Player) {
        for at in 0..LASTING {
            self.before_pause[at] = self.voices[at].volume;
            self.set_volume_at(at, 0, volumes, player);
        }
        for at in COMMON {
            self.end_voice(at, player);
        }
        self.is_held = true;
    }

    /// A sound that began in the pause gets the volume the one before it had in the same voice.
    pub fn let_go(&mut self, volumes: Volumes, player: &mut Player) {
        for at in 0..LASTING {
            self.set_volume_at(at, self.before_pause[at], volumes, player);
        }
        self.is_held = false;
    }

    pub fn end_all(&mut self, player: &mut Player) {
        for at in 0..VOICES {
            self.end_voice(at, player);
        }
    }

    /// All voices in their order. `None`: free.
    pub fn voices(&self) -> Vec<Option<Heard>> {
        let heard = |v: &Voice| Heard { number: v.number, clip: v.clip, sort: v.sort, volume: v.volume, loops: v.loops, thing: v.follows, tone: v.tone };
        self.voices.iter().map(|voice| voice.is_used.then(|| heard(voice))).collect()
    }

    /// Which things have begun or ended a sound since somebody last asked, in order.
    pub fn take_notes(&mut self) -> Vec<Note> {
        std::mem::take(&mut self.notes)
    }

    /// What goes with a thing is only heard differently in the next step, when it is known how far away it is.
    fn set_volume_at(&mut self, at: usize, volume: i16, volumes: Volumes, player: &mut Player) {
        let voice = &mut self.voices[at];
        if !voice.is_used {
            return;
        }
        voice.volume = volume.clamp(0, 100);
        if voice.follows.is_none() {
            let tone = Tone { loudness: loudness(volume, volumes), ..voice.tone };
            self.set_tone(at, tone, player);
        }
    }

    fn set_tone(&mut self, at: usize, tone: Tone, player: &mut Player) {
        let voice = &mut self.voices[at];
        if voice.tone != tone {
            voice.tone = tone;
            player.tune(voice.live, tone, voice.from);
        }
    }

    fn end_voice(&mut self, at: usize, player: &mut Player) {
        let voice = std::mem::take(&mut self.voices[at]);
        player.stop(voice.live);
        if let Some(thing) = voice.follows {
            // Also when a later sound of the same thing still goes on: the thing then counts as silent.
            self.of_things.remove(&thing);
            self.notes.push(Note { thing, sound: None });
        }
    }
}

fn after(voice: usize) -> usize {
    if voice + 1 == COMMON.end { COMMON.start } else { voice + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIG: ThingId = ThingId(7);

    /// Sounds of one step, of ten steps, and of ten at half the rate.
    fn effects() -> Effects {
        let clip = |frames, rate| Clip { frames, rate, samples: None };
        Effects::new(vec![clip(40, 1000), clip(400, 1000), clip(200, 500)])
    }

    fn hearing() -> Hearing {
        Hearing { listener: Listener::default(), volumes: Volumes { all: 100, kind: 100 }, speech: false }
    }

    fn order(number: i32) -> Order {
        Order { number, volume: 100, pitch: 100, sort: 0, lasts: Lasts::Once, from: Origin::Side(0) }
    }

    fn of_pig(number: i32) -> Order {
        Order { from: Origin::Thing(PIG, [0; 3]), ..order(number) }
    }

    fn begin(effects: &mut Effects, order: Order) -> i32 {
        effects.start(order, &hearing(), &mut Player::silent())
    }

    fn step(effects: &mut Effects, place: Option<[i16; 3]>) {
        effects.step(&hearing(), &|_| place, &mut Player::silent());
    }

    fn used(effects: &Effects) -> Vec<usize> {
        (0..VOICES).filter(|&at| effects.voices[at].is_used).collect()
    }

    #[test]
    fn unknown_sounds_are_not_heard() {
        assert_eq!((begin(&mut effects(), order(3)), begin(&mut effects(), order(-1))), (NOT_HEARD, NOT_HEARD));
    }

    #[test]
    fn who_gets_a_voice() {
        let mut e = effects();
        for number in 0..4 {
            assert_eq!(begin(&mut e, Order { lasts: Lasts::Endless, sort: 2, ..order(0) }), number);
        }
        assert_eq!(begin(&mut e, Order { lasts: Lasts::Endless, ..order(0) }), NOT_HEARD, "only four go on and on");
        for _ in 0..6 {
            begin(&mut e, Order { sort: 2, ..order(1) });
        }
        begin(&mut e, Order { lasts: Lasts::Motor, ..of_pig(1) });
        begin(&mut e, of_pig(1));
        assert_eq!(begin(&mut e, Order { sort: 2, ..order(1) }), NOT_HEARD, "and eight are kept");
        assert_eq!(used(&e), (0..12).collect::<Vec<_>>());
        assert_ne!(begin(&mut e, order(1)), NOT_HEARD);
        assert_eq!(used(&e).last(), Some(&12));
    }

    #[test]
    fn common_sounds_push_others_out() {
        let mut e = effects();
        let numbers: Vec<i32> = (0..12).map(|i| begin(&mut e, Order { sort: u8::from(i == 0), ..order(1) })).collect();
        // The first voice has something more important: the second one is taken.
        let new = begin(&mut e, order(1));
        assert_eq!((e.voices[12].number, e.voices[13].number, e.next), (numbers[0], new, 14));
        // Whoever is as important takes the next in turn.
        begin(&mut e, Order { sort: 1, ..order(1) });
        assert_eq!((e.voices[12].number, e.next), (numbers[0], 15));
    }

    #[test]
    fn a_sound_lasts_as_long_as_its_samples() {
        let mut e = effects();
        begin(&mut e, order(0));
        step(&mut e, None);
        assert!(used(&e).is_empty());
        for (number, pitch, steps) in [(1, 100, 10), (1, 200, 5), (1, 90, 12), (2, 100, 10)] {
            begin(&mut e, Order { pitch, ..order(number) });
            for _ in 1..steps {
                step(&mut e, None);
                assert_eq!(used(&e).len(), 1);
            }
            step(&mut e, None);
            assert!(used(&e).is_empty(), "{number} at {pitch}");
        }
    }

    #[test]
    fn things_know_their_sound() {
        let mut e = effects();
        let first = begin(&mut e, of_pig(0));
        let second = begin(&mut e, of_pig(1));
        step(&mut e, Some([0; 3]));
        let note = |sound| Note { thing: PIG, sound };
        // When the first one ends the pig counts as silent, although the second goes on.
        assert_eq!(e.take_notes(), [note(Some(first)), note(Some(second)), note(None)]);
        assert_eq!(used(&e), [5]);
        begin(&mut e, of_pig(1));
        step(&mut e, None);
        assert_eq!(used(&e), [5], "the pig is gone and its last sound with it");
    }

    #[test]
    fn sounds_go_with_things() {
        let mut e = effects();
        begin(&mut e, of_pig(1));
        assert_eq!((e.voices[4].tone.loudness, e.voices[4].tone.side), (0, 0));
        step(&mut e, Some([0, 0, 8192]));
        assert_eq!((e.voices[4].tone.loudness, e.voices[4].tone.side), (-25 * 35, -10_000));
        step(&mut e, Some([0, 0, i16::MAX]));
        assert_eq!((e.voices[4].tone.loudness, e.voices[4].tone.side), (-10_000, 0));
    }

    #[test]
    fn pauses() {
        let mut e = effects();
        let mut player = Player::silent();
        let volumes = hearing().volumes;
        let alarm = begin(&mut e, Order { lasts: Lasts::Endless, volume: 60, ..order(0) });
        begin(&mut e, order(1));
        e.hold(volumes, &mut player);
        assert_eq!((used(&e), e.voices[0].tone.loudness), (vec![0], -10_000));
        e.set_volume(alarm, 90, &hearing(), &mut player);
        begin(&mut e, order(0));
        assert_eq!(e.voices[0].tone.loudness, -10_000, "nothing gets louder in a pause");
        e.let_go(volumes, &mut player);
        assert_eq!(e.voices[0].tone.loudness, -40 * 35);
        e.set_volume(alarm, 90, &Hearing { speech: true, ..hearing() }, &mut player);
        assert_eq!(e.voices[0].tone.loudness, (67 - 100) * 35);
        e.end(alarm, &mut player);
        assert_eq!(used(&e), [13]);
    }

    #[test]
    fn numbers_begin_again() {
        let mut e = effects();
        e.next_number = LAST_NUMBER;
        assert_eq!((begin(&mut e, order(0)), begin(&mut e, order(0))), (9999, 0));
    }
}
