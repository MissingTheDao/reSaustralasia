//! Several persons at one PC, each with a controller of their own: who holds what, and whose keys count.
//!
//! The battle asks for each player by himself, so none of its rules knows of this. In a turn only the one at play is answered for. While the computer
//! plays anybody may pause and look around, and before and after the battle everybody counts.

use hogs_render::hud::text::{letters, Letters};
use hogs_render::pages::menu::players::{Holder, Presses};
use hogs_render::pages::menu::{ACCEPT, BACK};
use hogs_sim::stage::{keys, State};
use hogs_sim::world::World;

use crate::choices::{Language, Words};
use crate::pad::{button, read, Bindings, Denial, Devices, Held, PadState, Refusable};

/// Everything that can be played with, each by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plugged {
    pub keyboard: Held,
    /// With the numbers they have as long as they are plugged in, from 1 on.
    pub pads: Vec<(u8, PadState)>,
}

impl Plugged {
    pub fn has(&self, holder: Holder) -> bool {
        match holder {
            Holder::Keyboard => true,
            Holder::Pad(number) => self.pads.iter().any(|&(its, _)| its == number),
        }
    }

    /// What this one holds, as if there were nothing else.
    pub fn of(&self, holder: Holder) -> Devices {
        match holder {
            Holder::Keyboard => Devices { keyboard: self.keyboard, ..Devices::default() },
            Holder::Pad(number) => Devices { pad: self.pads.iter().find(|(its, _)| *its == number).map(|&(_, pad)| pad), ..Devices::default() },
        }
    }

    /// For the page on which places are taken: who has pressed something since then, and whether it says no.
    pub fn presses(&self, before: &Plugged, bindings: &Bindings) -> Presses {
        /// To walk about on the page, and for its help.
        const OTHER: u32 = button::UP | button::DOWN | button::LEFT | button::RIGHT | button::BACK | button::START;
        let mut presses = Presses::default();
        for holder in self.all() {
            let (now, before) = (self.of(holder), before.of(holder));
            let pressed = read(&now, bindings, false).0 & !read(&before, bindings, false).0;
            let buttons = |devices: &Devices| devices.pad.map_or(0, |pad| pad.buttons & !OTHER);
            let says_no = pressed & BACK != 0;
            presses.there |= holder.bit();
            if says_no {
                presses.gives |= holder.bit();
            } else if pressed & ACCEPT != 0 || buttons(&now) & !buttons(&before) != 0 {
                presses.takes |= holder.bit();
            }
        }
        presses
    }

    fn all(&self) -> impl Iterator<Item = Holder> + '_ {
        self.pads.iter().map(|&(number, _)| Holder::Pad(number)).chain([Holder::Keyboard])
    }
}

/// Which way the battle stands when it asks.
#[derive(Debug, Clone, Copy)]
struct Moment {
    state: State,
    at_play: usize,
    is_computer: bool,
    /// The one person the battle asks for a pause while the computer plays.
    first: Option<usize>,
    refusable: Refusable,
}

/// Which person has no controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The battle waits until somebody presses a button.
    Asks(usize),
    Gone(usize),
}

impl Notice {
    pub fn words(self, language: Language) -> Vec<Letters> {
        const PLAYER: Words = ["SPIELER", "PLAYER", "JOUEUR", "JUGADOR"];
        const NONE: Words = ["OHNE CONTROLLER", "HAS NO CONTROLLER", "SANS MANETTE", "SIN MANDO"];
        const PRESS: Words = ["WER EINEN KNOPF DRÜCKT, ÜBERNIMMT", "WHOEVER PRESSES A BUTTON TAKES OVER", "QUI APPUIE SUR UN BOUTON PREND LA MAIN", "QUIEN PULSE UN BOTÓN TOMA EL RELEVO"];
        let word = |words: Words| words[language as usize];
        let who = |number: usize| letters(&format!("{} {number}: {}", word(PLAYER), word(NONE)));
        match self {
            Notice::Asks(number) => vec![who(number), letters(word(PRESS))],
            Notice::Gone(number) => vec![who(number)],
        }
    }
}

/// One of the players.
#[derive(Debug, Default)]
struct Seat {
    is_person: bool,
    holder: Option<Holder>,
    denial: Denial,
    /// Steps without anything in the hands.
    empty_for: u32,
}

pub struct Hands {
    seats: Vec<Seat>,
    plugged: Plugged,
    moment: Option<Moment>,
    /// A button with which somebody took a place means nothing else until it is let go.
    hushed: Option<Holder>,
    /// The start key was given for somebody who has nothing in the hands. It counts only when it goes down.
    has_asked: bool,
    /// Pressed with the mouse in the menu of the pause, for whoever may answer there.
    by_mouse: Held,
    has_no: bool,
}

impl Hands {
    /// For every player: whether it is a person, and with what in the hands. `has_no`: see [`Denial`].
    pub fn new(players: impl IntoIterator<Item = (bool, Option<Holder>)>, has_no: bool) -> Hands {
        let seats = players.into_iter().map(|(is_person, holder)| Seat { is_person, holder: holder.filter(|_| is_person), denial: Denial::default(), empty_for: 0 }).collect();
        Hands { seats, plugged: Plugged::default(), moment: None, hushed: None, has_asked: false, by_mouse: Held::default(), has_no }
    }

    pub fn holders(&self) -> Vec<Option<Holder>> {
        self.seats.iter().map(|seat| seat.holder).collect()
    }

    /// Persons whose controller is gone.
    pub fn without(&self) -> impl Iterator<Item = usize> + '_ {
        self.seats.iter().enumerate().filter(|(_, seat)| seat.is_person && seat.holder.is_none()).map(|(player, _)| player)
    }

    /// Who has to press a button before the battle can go on.
    pub fn waits_for(&self) -> Option<usize> {
        let moment = self.moment.filter(|moment| !moment.is_computer)?;
        self.without().find(|&player| player == moment.at_play)
    }

    /// What to say about controllers that are gone: whose turn waits for one, or who has lost it a moment ago while others play. Counted like on the page on which
    /// they took their places: persons by themselves, from 1 on.
    pub fn notice(&self) -> Option<Notice> {
        const SEEN: u32 = 100;
        if let Some(player) = self.waits_for() {
            let is_asked = self.moment.is_some_and(|moment| moment.state == State::Paused);
            return is_asked.then(|| Notice::Asks(self.number_of(player)));
        }
        self.without().find(|&player| self.seats[player].empty_for < SEEN).map(|player| Notice::Gone(self.number_of(player)))
    }

    /// Whose controller shakes, and whose buttons are named. While the computer plays nobody's.
    pub fn in_turn(&self) -> Option<Holder> {
        let moment = self.moment.filter(|moment| !moment.is_computer)?;
        self.seats.get(moment.at_play)?.holder
    }

    /// Before every step, and before the menu of a pause may answer: what is held now, and how the battle stands. `true`: somebody holds something else than before.
    pub fn look(&mut self, plugged: &Plugged, bindings: &Bindings, world: &World) -> bool {
        let stage = &world.stage;
        let is_computer = stage.players.get(stage.at_play).is_none_or(|seat| seat.by_computer);
        self.see(plugged, bindings, Moment { state: stage.state, at_play: stage.at_play, is_computer, first: stage.person, refusable: Refusable::now(world) })
    }

    /// The same on a page that belongs to one of them. There somebody can take over at any time.
    pub fn look_at_page(&mut self, plugged: &Plugged, bindings: &Bindings, player: usize) -> bool {
        self.see(plugged, bindings, Moment { state: State::Paused, at_play: player, is_computer: false, first: None, refusable: Refusable::Nothing })
    }

    /// What the one whose turn or page it is holds, and nothing of the others.
    pub fn devices_in_turn(&self) -> Devices {
        self.in_turn().filter(|&holder| self.hushed != Some(holder)).map_or(Devices::default(), |holder| self.plugged.of(holder))
    }

    /// As it is counted for everybody to see: see [`Hands::notice`].
    pub fn number_of(&self, player: usize) -> usize {
        self.seats[..=player].iter().filter(|seat| seat.is_person).count()
    }

    pub fn is_person(&self, player: usize) -> bool {
        self.seats.get(player).is_some_and(|seat| seat.is_person)
    }

    fn see(&mut self, plugged: &Plugged, bindings: &Bindings, moment: Moment) -> bool {
        self.moment = Some(moment);
        // In the very moment in which it goes nobody can answer yet.
        let has_waited = self.waits_for().is_some();
        let before = std::mem::replace(&mut self.plugged, plugged.clone());
        let mut has_changed = false;
        for seat in &mut self.seats {
            if seat.holder.is_some_and(|holder| !plugged.has(holder)) {
                (seat.holder, has_changed) = (None, true);
            }
            // Whoever is not asked now lets go of the button all the same.
            if seat.holder.is_none_or(|holder| !Denial::is_down(&plugged.of(holder))) {
                seat.denial = Denial::default();
            }
        }
        if self.hushed.is_some_and(|holder| pressed(&plugged.of(holder), &Devices::default(), bindings) == 0) {
            self.hushed = None;
        }
        // Not before the battle stands still: a neighbour who only plays with his buttons would have the turn.
        if let (Some(player), State::Paused, true) = (self.waits_for(), moment.state, has_waited) {
            let is_new = |&holder: &Holder| pressed(&plugged.of(holder), &before.of(holder), bindings) != 0;
            // Somebody who has none is meant before one who has: a neighbour may still be playing with his.
            let (mut free, mut others): (Vec<_>, Vec<_>) = plugged.all().filter(is_new).partition(|&holder| self.seats.iter().all(|seat| seat.holder != Some(holder)));
            free.append(&mut others);
            if let Some(&holder) = free.first() {
                self.seats[player].holder = Some(holder);
                (self.hushed, has_changed) = (Some(holder), true);
            }
        }
        has_changed
    }

    /// The mouse has pressed something in the menu of the pause.
    pub fn press(&mut self, key: u16) {
        self.by_mouse.press(key);
    }

    /// After every step: what the mouse has pressed is used up.
    pub fn forget(&mut self) {
        self.by_mouse = Held::default();
        for seat in &mut self.seats {
            seat.empty_for = if seat.holder.is_some() { 0 } else { seat.empty_for.saturating_add(1) };
        }
    }

    fn of_seat(&mut self, player: usize, bindings: &Bindings, moves: bool, refusable: Refusable) -> (u32, u32) {
        let Some(seat) = self.seats.get_mut(player) else { return (0, 0) };
        let Some(holder) = seat.holder.filter(|&holder| self.hushed != Some(holder)) else { return (0, 0) };
        let devices = self.plugged.of(holder);
        if self.has_no { seat.denial.read(&devices, bindings, moves, refusable) } else { read(&devices, bindings, moves) }
    }

    /// As [`crate::pad::read`], for one of the players.
    pub fn keys(&mut self, player: usize, bindings: &Bindings, moves: bool) -> (u32, u32) {
        let Some(moment) = self.moment else { return (0, 0) };
        let is_at_play = player == moment.at_play;
        let by_mouse = |held: u32| if moment.state == State::Paused { held } else { 0 };
        let mouse = by_mouse(read(&Devices { keyboard: self.by_mouse, ..Devices::default() }, bindings, false).0);
        if moment.is_computer {
            if Some(player) != moment.first {
                return (0, 0);
            }
            let held = (0..self.seats.len()).fold(0, |all, player| all | self.of_seat(player, bindings, moves, moment.refusable).0);
            return (held | mouse, 0);
        }
        // Before the battle and after it.
        let is_for_all = matches!(moment.state, State::Opening | State::Over);
        if !is_at_play {
            return if is_for_all { self.of_seat(player, bindings, moves, moment.refusable) } else { (0, 0) };
        }
        if self.waits_for().is_some() {
            let can_pause = !is_for_all && !matches!(moment.state, State::Paused | State::Resumes);
            self.has_asked = can_pause && !self.has_asked;
            return (mouse | if self.has_asked { keys::START } else { 0 }, 0);
        }
        self.has_asked = false;
        let (held, stick) = self.of_seat(player, bindings, moves, moment.refusable);
        (held | mouse, stick)
    }

    /// What the one who may answer in the menu of a pause holds there.
    pub fn answer(&mut self, bindings: &Bindings) -> u32 {
        let Some(moment) = self.moment else { return 0 };
        if self.waits_for().is_some() {
            return read(&Devices { keyboard: self.by_mouse, ..Devices::default() }, bindings, false).0;
        }
        let player = if moment.is_computer { moment.first } else { Some(moment.at_play) };
        player.map_or(0, |player| self.keys(player, bindings, false).0)
    }
}

/// Buttons, and keys of the game on the keyboard, that are down now and were not before. A stick does not count: it trembles, and somebody may only put it away.
fn pressed(now: &Devices, before: &Devices, bindings: &Bindings) -> u32 {
    let buttons = |devices: &Devices| devices.pad.map_or(0, |pad| pad.buttons);
    let keys = |devices: &Devices| read(&Devices { pad: None, ..*devices }, bindings, false).0;
    buttons(now) & !buttons(before) | keys(now) & !keys(before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::ground::Ground;
    use hogs_sim::stage;

    const BINDINGS: Bindings = Bindings::CONSOLE;
    const SPACE: u16 = 44;

    fn world(computers: &[bool], at_play: usize, state: State) -> World {
        let mut world = World::new(Ground { heights: vec![0; 64 * 64], tiles: vec![Default::default(); 64 * 64] });
        world.stage.players = computers.iter().map(|&by_computer| stage::Seat { by_computer, ..Default::default() }).collect();
        (world.stage.at_play, world.stage.state) = (at_play, state);
        world.stage.person = computers.iter().position(|&is_one| !is_one);
        world
    }

    fn pads(held: &[(u8, u32)]) -> Plugged {
        Plugged { keyboard: Held::default(), pads: held.iter().map(|&(number, buttons)| (number, PadState { buttons, sticks: [0; 4] })).collect() }
    }

    fn four() -> Hands {
        Hands::new([Some(Holder::Pad(1)), Some(Holder::Keyboard), Some(Holder::Pad(2)), Some(Holder::Pad(3))].map(|holder| (true, holder)), true)
    }

    #[test]
    fn in_a_turn_only_its_owner_counts() {
        let (mut hands, mut plugged) = (four(), pads(&[(1, button::START), (2, button::WEST), (3, button::SOUTH)]));
        plugged.keyboard.press(SPACE);
        let mut all = |at_play, state| {
            hands.look(&plugged, &BINDINGS, &world(&[false; 4], at_play, state));
            [0, 1, 2, 3].map(|player| hands.keys(player, &BINDINGS, true).0)
        };
        assert_eq!(all(0, State::Normal), [keys::START, 0, 0, 0]);
        assert_eq!(all(1, State::Normal), [0, keys::ACTION, 0, 0]);
        assert_eq!(all(2, State::GetReady), [0, 0, keys::JUMP, 0]);
        assert_eq!(all(3, State::Paused), [0, 0, 0, keys::ACTION]);
        for state in [State::Opening, State::Over] {
            assert_eq!(all(2, state), [keys::START, keys::ACTION, keys::JUMP, keys::ACTION]);
        }
    }

    #[test]
    fn while_the_computer_plays_everybody_may_pause() {
        let mut hands = Hands::new([(false, None), (true, Some(Holder::Pad(1))), (true, Some(Holder::Pad(2)))], true);
        hands.look(&pads(&[(1, button::LEFT), (2, button::START), (3, button::SOUTH)]), &BINDINGS, &world(&[true, false, false], 0, State::Normal));
        // The battle asks the first person for it. A pad that nobody has taken means nothing.
        assert_eq!([1, 2].map(|player| hands.keys(player, &BINDINGS, false).0), [keys::LEFT | keys::START, 0]);
        assert_eq!((hands.in_turn(), hands.waits_for()), (None, None));
    }

    #[test]
    fn two_share_one() {
        let mut hands = Hands::new([(true, Some(Holder::Pad(1))), (true, Some(Holder::Pad(1)))], true);
        for at_play in [0, 1] {
            hands.look(&pads(&[(1, button::SOUTH)]), &BINDINGS, &world(&[false; 2], at_play, State::Normal));
            assert_eq!((hands.keys(at_play, &BINDINGS, true).0, hands.keys(1 - at_play, &BINDINGS, true).0), (keys::ACTION, 0));
        }
    }

    #[test]
    fn pulled_out_in_the_own_turn() {
        let mut hands = four();
        let (normal, paused) = (world(&[false; 4], 2, State::Normal), world(&[false; 4], 2, State::Paused));
        assert!(!hands.look(&pads(&[(1, 0), (2, button::SOUTH), (3, 0)]), &BINDINGS, &normal));
        // The third player's is gone. A button the neighbour presses in that moment is no answer yet.
        assert!(hands.look(&pads(&[(1, button::WEST), (3, 0)]), &BINDINGS, &normal), "the holders have changed");
        assert_eq!((hands.waits_for(), hands.in_turn()), (Some(2), None));
        // The start key goes up and down until the battle can be paused.
        let mut given = Vec::new();
        for _ in 0..3 {
            hands.look(&pads(&[(1, button::WEST), (3, 0)]), &BINDINGS, &normal);
            given.push(hands.keys(2, &BINDINGS, true).0);
        }
        assert_eq!(given, [keys::START, 0, keys::START]);
        hands.look(&pads(&[(1, button::WEST), (3, 0)]), &BINDINGS, &paused);
        assert_eq!((hands.keys(2, &BINDINGS, false).0, hands.notice()), (0, Some(Notice::Asks(3))), "and it stays paused");
        // Plugged in again, with a button that somebody else presses at the same time: the free one is meant.
        assert!(!hands.look(&pads(&[(1, button::WEST), (2, 0), (3, 0)]), &BINDINGS, &paused));
        let pressed = pads(&[(1, button::WEST), (2, button::SOUTH), (3, button::SOUTH)]);
        assert!(hands.look(&pressed, &BINDINGS, &paused));
        assert_eq!((hands.holders()[2], hands.waits_for()), (Some(Holder::Pad(2)), None));
        // That button does not choose in the menu, until it is pressed once more.
        assert_eq!(hands.keys(2, &BINDINGS, false).0, 0);
        hands.look(&pressed, &BINDINGS, &paused);
        assert_eq!(hands.keys(2, &BINDINGS, false).0, 0);
        hands.look(&pads(&[(1, 0), (2, 0), (3, 0)]), &BINDINGS, &paused);
        hands.look(&pressed, &BINDINGS, &paused);
        assert_eq!(hands.keys(2, &BINDINGS, false).0, keys::ACTION);
    }

    #[test]
    fn pulled_out_while_others_play() {
        let mut hands = four();
        let there = pads(&[(1, button::SOUTH), (3, 0)]);
        assert!(hands.look(&there, &BINDINGS, &world(&[false; 4], 0, State::Normal)));
        assert_eq!((hands.keys(0, &BINDINGS, true).0, hands.waits_for(), hands.without().collect::<Vec<_>>()), (keys::ACTION, None, vec![2]), "they play on");
        assert_eq!(hands.notice(), Some(Notice::Gone(3)));
        for _ in 0..100 { hands.forget(); }
        assert_eq!(hands.notice(), None, "it is said for a while");
        hands.look(&there, &BINDINGS, &world(&[false; 4], 2, State::NextPlayer));
        assert_eq!((hands.waits_for(), hands.answer(&BINDINGS)), (Some(2), 0));
        assert_eq!(hands.keys(2, &BINDINGS, false).0, keys::START, "the question comes with that turn, before its clock runs");
    }

    #[test]
    fn no_held_over_somebody_elses_turn_is_new_again() {
        let mut hands = four();
        let menu = |at_play| world(&[false; 4], at_play, State::SkillMenu);
        let (down, up) = (pads(&[(1, button::EAST), (2, 0), (3, 0)]), pads(&[(1, 0), (2, 0), (3, 0)]));
        hands.look(&down, &BINDINGS, &menu(0));
        assert_eq!(hands.keys(0, &BINDINGS, false).0, keys::PUT_AWAY);
        // Let go while nobody asks for him.
        hands.look(&up, &BINDINGS, &menu(3));
        hands.look(&down, &BINDINGS, &world(&[false; 4], 0, State::Normal));
        assert_eq!(hands.keys(0, &BINDINGS, true).0, keys::MENU);
    }

    #[test]
    fn a_page_listens_to_its_owner_only() {
        let mut hands = Hands::new([(true, Some(Holder::Pad(1))), (false, None), (true, Some(Holder::Pad(2)))], true);
        assert_eq!([0, 1, 2].map(|player| hands.is_person(player)), [true, false, true]);
        // The other one presses everything there is.
        let mut plugged = pads(&[(1, 0), (2, 0x1ffff)]);
        (0..Held::KEYS as u16).for_each(|key| plugged.keyboard.press(key));
        assert!(!hands.look_at_page(&plugged, &BINDINGS, 0));
        assert_eq!(hands.devices_in_turn(), Devices { pad: Some(PadState::default()), ..Devices::default() });
        hands.look_at_page(&plugged, &BINDINGS, 2);
        assert_eq!((hands.devices_in_turn().pad.unwrap().buttons, hands.devices_in_turn().keyboard, hands.number_of(2)), (0x1ffff, Held::default(), 2));
        // Pulled out there: nobody counts, then whoever presses anew takes over, and that press does nothing else.
        assert!(hands.look_at_page(&pads(&[(1, button::SOUTH)]), &BINDINGS, 2));
        assert_eq!((hands.devices_in_turn(), hands.notice()), (Devices::default(), Some(Notice::Asks(2))));
        assert!(!hands.look_at_page(&pads(&[(1, 0)]), &BINDINGS, 2) && hands.look_at_page(&pads(&[(1, button::WEST)]), &BINDINGS, 2));
        assert_eq!((hands.devices_in_turn(), hands.notice(), hands.in_turn()), (Devices::default(), None, Some(Holder::Pad(1))));
    }

    #[test]
    fn the_mouse_is_for_whoever_may_answer() {
        let mut hands = four();
        hands.look(&pads(&[(1, 0), (2, 0), (3, 0)]), &BINDINGS, &world(&[false; 4], 3, State::Paused));
        hands.press(SPACE);
        assert_eq!([1, 3].map(|player| hands.keys(player, &BINDINGS, false).0), [0, keys::ACTION]);
        hands.forget();
        assert_eq!(hands.answer(&BINDINGS), 0);
    }
}
