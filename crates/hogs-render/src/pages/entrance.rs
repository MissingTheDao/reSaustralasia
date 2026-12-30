//! How the boards of the menus come and go: they swing to their places as on springs or are pulled away, and what turns over does it
//! picture by picture. Whoever draws a page keeps an [`Entrance`], or asks [`shift`] for a moment.

use crate::hud::list::Layout;

/// Milliseconds of a pass, by which the original counted. They are those of the pages' own clock, see [`Pace`].
pub const PASS: f32 = 1000.0 / 60.0;

/// How many passes a page makes in a second. The shipped game means 25: it waits for 40 milliseconds to go by. But it subtracts the wrong way
/// round, and so makes a pass with every picture, as fast as the PC can. The one for the PlayStation makes a pass with each picture of a European
/// television.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace(f32);

impl Pace {
    pub const MEANT: Pace = Pace(25.0);
    pub const PLAYSTATION: Pace = Pace(50.0);
    /// Sixty: a [`PASS`] lasts as long as it says.
    pub const EVEN: Pace = Pace(1000.0 / PASS);

    /// The time on the clock of the pages.
    pub fn time(self, milliseconds: u32) -> u32 {
        (milliseconds as f32 * (self.0 * PASS / 1000.0)).round() as u32
    }
}

/// The clock of the pages. It never goes back, whatever becomes of their pace: a page whose clock did would stand still until it had
/// caught up. While no page is shown it stops.
#[derive(Debug, Clone, Copy, Default)]
pub struct PageClock {
    /// When the page that is shown was opened.
    opened: u32,
    now: u32,
}

impl PageClock {
    pub fn open(&mut self) {
        self.opened = self.now;
    }

    /// So many milliseconds after that.
    pub fn at(&mut self, milliseconds: u32, pace: Pace) -> u32 {
        self.now = self.now.max(self.opened + pace.time(milliseconds));
        self.now
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageKind {
    /// The main menu, and those that look like it: one player, options.
    #[default]
    Main,
    /// The choice of the team.
    Team,
    /// A question with yes and no.
    Question,
    Squad,
    /// What can be done with a pig, over the page of the squad.
    Deeds,
    /// The choice of a calling, over the page of the squad.
    Calling,
    /// The board of letters.
    Letters,
    /// Volumes, below the menu of the options.
    Sound,
    Controls,
    /// The eight places for a squad.
    Files,
    /// The choice of the level when several play.
    Levels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// What is written on the title.
    TitleWords,
    /// In the main menu it hangs on the board, but turns over by itself.
    Title,
    /// On the page of the squad only its left half.
    Board,
    RightBoard,
    /// The dark board in the middle of the page of the squad, its two buttons, the faces, and the signs of the ranks.
    Profile,
    Buttons,
    Portraits,
    Signs,
    /// Beside the pigs that can be promoted. Those of the right column go the other way to the side.
    Arrows,
    /// The left one of the toothed rails of the main menu. The right one goes the other way.
    Rail,
    /// Its two small wheels, which only turn.
    Wheels,
    OtherWheel,
    /// The rail of the choice of the team, the pointer on it, which goes twice as far, and the pipe.
    Column,
    Pointer,
    Pipe,
    /// The small board with "yes" and "no".
    Answers,
    /// What is written, below the board of letters.
    Lines,
    /// All words but the title.
    Words,
    /// The menu of the options while the volumes are open.
    Menu,
}

/// How far a part is from where it rests, on the screen of 640 x 480.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shift {
    pub at: [f32; 2],
}

/// Something that moves along a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Slide {
    pub at: i32,
    /// Half of what it does in a pass.
    speed: i32,
}

impl Slide {
    pub(crate) const fn new(at: i32) -> Slide {
        Slide { at, speed: 0 }
    }

    /// The speed of the last pass is forgotten.
    pub(crate) fn halt(&mut self) {
        self.speed = 0;
    }

    /// As on a spring: `pull` in tenths of the way, a `drag` of more than ten, and no speed above `fastest` is kept.
    pub(crate) fn swing(&mut self, goal: i32, [pull, drag, fastest]: [i32; 3]) {
        if self.speed.abs() > fastest {
            self.speed = if self.speed < 1 { -fastest } else { fastest };
        }
        self.speed = ((goal - self.at) * pull / 10 + self.speed) * 10 / drag / 2;
        let way = self.speed * 2;
        if self.at != goal {
            self.at += if way != 0 { way } else { (goal - self.at).signum() };
        } else if way.abs() > 2 {
            self.at = goal + way.signum();
        } else {
            self.speed = 0;
        }
    }

    /// Faster and faster, until it is there.
    pub(crate) fn pull(&mut self, goal: i32, [gain, fastest]: [i32; 2]) {
        const WHILE_TURNING: i32 = 5;
        let most = if (goal - self.at) * self.speed >= 0 { fastest } else { WHILE_TURNING };
        self.speed += if goal <= self.at { -gain } else { gain };
        if self.speed.abs() > most {
            self.speed = if self.speed < 1 { -most } else { most };
        }
        let next = self.at + self.speed * 2;
        self.at = if self.at < goal { next.min(goal) } else { next.max(goal) };
        if self.at == goal {
            self.speed = 0;
        }
    }
}

/// Something that turns over or unfolds, one picture in a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Flap {
    at: i32,
    goal: i32,
    moves: bool,
}

impl Flap {
    const fn new(at: i32) -> Flap {
        Flap { at, goal: at, moves: false }
    }

    fn step(&mut self) {
        if self.at == self.goal {
            self.moves = false;
        } else if self.moves {
            self.at += (self.goal - self.at).signum();
        }
    }
}

/// Pictures of a board that turns over.
const TURNS: i32 = 6;
const TURNED: i32 = 3;

/// From a screen of 1024 x 820.
fn across(x: i32) -> i32 {
    x * 640 / 1024
}

fn down(y: i32) -> i32 {
    y * 480 / 820
}

/// Of 100. Words are either drawn or not, whatever is in between.
const HIDDEN: i32 = 100;
const SEEN_BELOW: i32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Machine {
    page: PageKind,
    title: Slide,
    board: Slide,
    second: Slide,
    third: Slide,
    /// The names of the choice of the team, and the pig on its stand, for which that page waits.
    column: Slide,
    stand: Slide,
    /// The pig is taken away when its stand is down, and the page waits a pass longer for that.
    is_somebody_there: bool,
    title_flap: Flap,
    flap: Flap,
    /// The question waits a little before it goes.
    delay: Flap,
    /// How faint the words are, of [`HIDDEN`].
    faint: i32,
    /// How far they have come on the page of the squad, the arrows after the signs.
    signs: i32,
    arrows: i32,
    /// Something was told to turn over in this pass.
    is_busy: bool,
    is_over: bool,
}

const SIGNS: i32 = 12;
const ARROWS: i32 = 23;

impl Machine {
    fn new(page: PageKind) -> Machine {
        use PageKind::*;
        let mut machine = Machine { page, faint: HIDDEN, ..Machine::default() };
        let m = &mut machine;
        match page {
            Main => {
                (m.board, m.second) = (Slide { at: -650, speed: 20 }, Slide { at: -36, speed: 10 });
                (m.title_flap, m.faint) = (Flap::new(2), 0);
            }
            Team => {
                (m.title, m.board, m.title_flap, m.faint) = (Slide::new(-150), Slide::new(1224), Flap::new(TURNED), 0);
                (m.second, m.third) = (Slide::new(1044), Slide::new(1640));
                (m.column, m.stand, m.is_somebody_there) = (Slide::new(546), Slide::new(600), true);
            }
            Question => (m.title, m.board, m.title_flap) = (Slide::new(-150), Slide::new(1224), Flap::new(TURNED)),
            Squad => {
                (m.title, m.board, m.title_flap) = (Slide::new(-150), Slide::new(-50), Flap::new(TURNED));
                (m.second, m.third) = (Slide::new(1020), Slide::new(400));
            }
            Deeds => (m.board, m.faint) = (Slide::new(500), 0),
            Calling => {}
            Letters => (m.title, m.board, m.second) = (Slide::new(-800), Slide::new(-250), Slide::new(-700)),
            Sound => (m.board, m.faint) = (Slide::new(400), 0),
            Controls => m.board = Slide::new(200),
            Files => m.board = Slide::new(800),
            Levels => (m.board, m.faint) = (Slide::new(800), 0),
        }
        machine
    }

    /// Unless it still turns.
    fn turn(&mut self, which: fn(&mut Machine) -> &mut Flap, goal: i32) {
        let flap = which(self);
        if flap.moves {
            return;
        }
        (flap.goal, flap.moves) = (goal, true);
        let differs = flap.at != goal;
        self.is_busy |= differs;
    }

    fn step(&mut self, is_leaving: bool) {
        use PageKind::*;
        self.is_busy = is_leaving;
        match (self.page, is_leaving) {
            (Main, false) => self.enter_main(),
            (Main, true) => self.leave_main(),
            (Team, false) => self.enter_team(),
            (Team, true) => self.leave_team(),
            (Question, false) => self.enter_question(),
            (Question, true) => self.leave_question(),
            (Squad, false) => self.enter_squad(),
            (Squad, true) => self.leave_squad(),
            (Letters, false) => self.enter_letters(),
            (Letters, true) => self.leave_letters(),
            (Sound, false) => {
                self.board.swing(0, [8, 30, 30]);
                self.second.swing(Machine::RAISED, [5, 14, 20]);
            }
            (Sound, true) => self.leave_sound(),
            (Deeds, false) => self.board.swing(0, [12, 20, 40]),
            (Deeds, true) => {
                self.board.pull(500, [14, 70]);
                self.is_over |= self.board.at == 500;
            }
            (Calling, _) => {
                const FADES_BY: i32 = 10;
                self.faint = (self.faint + if is_leaving { FADES_BY } else { -FADES_BY }).clamp(0, HIDDEN);
                self.is_over |= is_leaving && self.faint == HIDDEN;
            }
            (Controls, _) => self.step_controls(is_leaving),
            (Files, _) => self.step_files(is_leaving),
            (Levels, false) => {
                self.board.swing(0, [8, 17, 80]);
                self.title.swing(0, [8, 17, 80]);
            }
            (Levels, true) => {
                const AWAY: i32 = 800;
                self.faint = HIDDEN;
                self.board.pull(AWAY, [15, 80]);
                self.title.pull(-300, [15, 80]);
                self.is_over |= self.board.at == AWAY;
            }
        }
        for flap in [&mut self.title_flap, &mut self.flap, &mut self.delay] {
            flap.step();
        }
    }

    const NEAR: i32 = -50;

    /// The rails come first, then the board on them.
    fn enter_main(&mut self) {
        if self.second.at != 0 {
            return self.second.swing(0, [4, 12, 21]);
        }
        self.board.swing(0, [8, 17, 80]);
        if self.board.at > Machine::NEAR {
            self.turn(|m| &mut m.title_flap, TURNS);
        }
    }

    fn leave_main(&mut self) {
        const AWAY: i32 = -649;
        const RAIL_AWAY: i32 = -50;
        if self.board.at == AWAY {
            self.second.at = (self.second.at - 6).max(RAIL_AWAY);
            self.is_over |= self.second.at == RAIL_AWAY;
            return;
        }
        if self.board.at > Machine::NEAR && !self.title_flap.moves {
            self.title_flap.at = 0;
            self.turn(|m| &mut m.title_flap, TURNED);
        }
        self.board.pull(AWAY, [15, 80]);
    }

    /// The names come when the pipe beside them is there.
    fn enter_team(&mut self) {
        self.turn(|m| &mut m.title_flap, 0);
        self.title.swing(0, [3, 30, 6]);
        self.board.swing(0, [13, 30, 30]);
        if self.second.at != 0 || self.third.at != 0 {
            self.second.swing(0, [10, 12, 20]);
            self.third.swing(0, [6, 15, 10]);
        }
        if self.second.at == 0 && self.third.at == 0 {
            self.column.swing(0, [10, 15, 15]);
        }
    }

    fn leave_team(&mut self) {
        const STAND_AWAY: i32 = 2000;
        const FAR: i32 = 151;
        self.turn(|m| &mut m.title_flap, -TURNED);
        // Its speed is lost in every pass.
        self.stand.halt();
        self.stand.pull(STAND_AWAY, [10, 200]);
        if self.is_somebody_there && self.stand.at == STAND_AWAY {
            (self.stand.at, self.is_somebody_there) = (STAND_AWAY - 1, false);
        }
        let waits = self.column.at < FAR || self.stand.at < STAND_AWAY;
        self.column.pull(547, [14, 80]);
        if waits {
            return;
        }
        self.title.pull(-150, [4, 80]);
        self.board.pull(1224, [15, 90]);
        self.second.pull(1074, [6, 30]);
        self.third.pull(820, [6, 80]);
        self.is_over |= self.title.at == -150 && self.board.at == 1224;
    }

    fn enter_question(&mut self) {
        self.turn(|m| &mut m.flap, TURNS);
        self.turn(|m| &mut m.title_flap, 0);
        let is_there = self.flap.at == TURNS && self.board.at == 0;
        self.faint = if is_there { (self.faint - 10).max(0) } else { HIDDEN };
        self.title.swing(0, [3, 30, 6]);
        self.board.swing(0, [10, 40, 20]);
    }

    fn leave_question(&mut self) {
        if self.faint < HIDDEN {
            self.faint = (self.faint + 30).min(HIDDEN);
            return;
        }
        self.turn(|m| &mut m.title_flap, -TURNED);
        if self.delay.at != TURNED {
            return self.turn(|m| &mut m.delay, TURNED);
        }
        self.turn(|m| &mut m.flap, 0);
        self.title.pull(-150, [2, 40]);
        self.board.pull(1224, [15, 60]);
        self.is_over |= self.board.at == 1224;
    }

    fn enter_squad(&mut self) {
        if self.flap.at != TURNS {
            (self.signs, self.arrows) = (0, 0);
        }
        self.title.swing(0, [10, 11, 10]);
        if self.title.at == 0 {
            self.turn(|m| &mut m.title_flap, 0);
        }
        self.board.swing(0, [7, 30, 6]);
        if self.board.at == 0 {
            self.turn(|m| &mut m.flap, TURNS);
        }
        if self.second.at == 0 && self.third.at == 0 {
            self.faint = 0;
        }
        if self.flap.at == TURNS {
            self.signs = (self.signs + 2).min(SIGNS);
        }
        if self.signs == SIGNS {
            self.arrows = (self.arrows + 2).min(ARROWS);
        }
        self.second.swing(0, [12, 20, 40]);
        self.third.swing(0, [5, 14, 40]);
    }

    fn leave_squad(&mut self) {
        const BOARD_AWAY: i32 = -50;
        if self.title_flap.at != -TURNED {
            self.turn(|m| &mut m.title_flap, -TURNED);
        } else {
            self.title.pull(-150, [4, 40]);
        }
        if self.flap.at == 0 {
            self.board.pull(BOARD_AWAY, [2, 40]);
        }
        self.faint = HIDDEN;
        self.arrows = (self.arrows - 5).max(0);
        if self.arrows == 0 {
            self.signs = (self.signs - 4).max(0);
        }
        if self.signs == 0 {
            self.turn(|m| &mut m.flap, 0);
            self.second.pull(1620, [16, 60]);
        }
        self.third.pull(450, [6, 80]);
        self.is_over |= self.board.at == BOARD_AWAY;
    }

    fn enter_letters(&mut self) {
        self.title.swing(0, [15, 30, 30]);
        self.board.swing(Machine::LETTERS_REST, [15, 30, 30]);
        if self.flap.at == 0 {
            self.turn(|m| &mut m.flap, TURNS);
        }
        if self.flap.at == TURNS {
            self.faint = 0;
            self.second.swing(0, [10, 17, 50]);
        }
    }

    const LETTERS_REST: i32 = 70;

    fn leave_letters(&mut self) {
        const AWAY: i32 = -250;
        self.faint = HIDDEN;
        self.turn(|m| &mut m.flap, 0);
        self.flap.goal = 0;
        self.second.pull(-400, [12, 30]);
        if self.flap.at < 1 {
            self.title.pull(-800, [12, 30]);
            self.board.pull(AWAY, [12, 30]);
        }
        self.is_over |= self.board.at == AWAY;
    }

    /// So far the menu goes up to make room for the volumes.
    const RAISED: i32 = -180;

    fn leave_sound(&mut self) {
        const AWAY: i32 = 400;
        if self.is_over {
            return self.second.swing(0, [8, 17, 80]);
        }
        self.board.pull(AWAY, [15, 80]);
        self.is_over = self.board.at == AWAY;
    }

    fn step_controls(&mut self, is_leaving: bool) {
        const AWAY: i32 = 500;
        const FAR: i32 = 400;
        const SLIDES: [i32; 3] = [2, 11, 20];
        if is_leaving {
            self.faint = HIDDEN;
            self.board.swing(AWAY, SLIDES);
            if self.board.at > FAR {
                self.turn(|m| &mut m.flap, 0);
            }
            self.is_over |= self.board.at == AWAY && self.flap.at == 0;
            return;
        }
        self.turn(|m| &mut m.flap, TURNS);
        if self.flap.at >= TURNED {
            self.board.swing(0, SLIDES);
        }
        if self.flap.at == TURNS {
            self.faint = 0;
        }
    }

    fn step_files(&mut self, is_leaving: bool) {
        const AWAY: i32 = 800;
        const REST: i32 = 1;
        const UNFOLDED: i32 = 4;
        self.turn(|m| &mut m.flap, if is_leaving { 0 } else { UNFOLDED });
        self.faint = if is_leaving { HIDDEN } else { 0 };
        if !is_leaving {
            self.board.swing(REST, [8, 20, 20]);
        } else if self.flap.at == 0 {
            self.board.pull(AWAY, [8, 30]);
            self.is_over |= self.board.at == AWAY;
        }
    }

    /// `None`: it is not to be seen, or the page has nothing of that name.
    fn place(&self, part: Part) -> Option<[i32; 2]> {
        use PageKind::*;
        use Part::*;
        // Most heights are counted in lines of a screen half as high.
        let twice = |y: i32| 2 * down(y);
        let halves = |y: i32| down(y) / 2 * 2;
        let (is_unfolded, board) = (self.flap.at == TURNS, across(self.board.at));
        // The whole board reaches higher than the folded one.
        let folded = if is_unfolded { 0 } else { 32 };
        if part == Words {
            // Those of the main menu lie on the board, but are not brought to whole lines of the lower screen with it.
            let lower = match self.page { Main => self.board.at, Sound => self.second.at, _ => 0 };
            return (self.faint < SEEN_BELOW).then_some([0, down(lower)]);
        }
        match (self.page, part) {
            // They come half as far as their plate: a fault of the original.
            (Question, TitleWords) => Some([0, down(self.title.at)]),
            (_, TitleWords) => self.place(Title),
            (Main, Board | Title | Wheels | OtherWheel) => Some([0, halves(self.board.at)]),
            (Main, Rail) => Some([self.second.at, 0]),
            (Team, Title) => Some([0, down(self.title.at)]),
            (Question, Title) => Some([0, twice(self.title.at)]),
            (Team | Question, Board | Answers) => Some([board, 0]),
            (Team, Pipe) => Some([across(self.second.at), twice(self.third.at)]),
            (Team, Column) => Some([0, halves(self.column.at)]),
            // Names, and the words and knobs of the volumes, are not brought to whole lines of the lower screen, or come half as far as their board.
            (Team, Lines) => Some([0, down(self.column.at)]),
            (Sound, Lines) => Some([0, down(self.board.at)]),
            (Team, Pointer) => Some([0, twice(self.column.at)]),
            (Squad, Title) => Some([0, twice(self.title.at)]),
            (Squad, Board) => Some([board, folded]),
            (Squad, RightBoard) => Some([-board, folded]),
            (Squad, Buttons) => Some([0, twice(self.second.at)]),
            (Squad, Profile) => Some([0, twice(self.third.at)]),
            (Squad, Portraits) => is_unfolded.then_some([board, 0]),
            (Squad, Signs) => (is_unfolded && self.signs > 0).then_some([board, 0]),
            (Squad, Arrows) => {
                let missing = ARROWS - self.arrows;
                (is_unfolded && self.signs == SIGNS && self.arrows > 0).then_some([board - missing, 2 * (-missing / 6)])
            }
            (Letters, Board) => Some([across(self.title.at), twice(self.board.at) - twice(Machine::LETTERS_REST)]),
            (Letters, Lines) => Some([0, down(self.second.at)]),
            (Deeds | Sound, Board) => Some([0, twice(self.board.at)]),
            (Sound, Menu) => Some([0, halves(self.second.at)]),
            (Controls, Board) => Some([board, 0]),
            (Files, Board) => Some([0, down(self.board.at)]),
            (Levels, Title) => Some([0, down(self.title.at)]),
            (Levels, Board) => Some([0, down(self.board.at) / 2]),
            (Levels, Lines) => Some([0, down(self.board.at)]),
            _ => None,
        }
    }

    fn picture(&self, part: Part) -> usize {
        use PageKind::*;
        use Part::*;
        /// The wheels are this far from turning when the board rests.
        const PLAY: i32 = 5;
        let wheel = (self.board.at - PLAY) / 16;
        let around = |number: i32| number.rem_euclid(TURNS) as usize;
        match (self.page, part) {
            (Main, Wheels) => around(wheel),
            (Main, OtherWheel) => around(-wheel),
            (_, Title) => around(self.title_flap.at),
            (Squad | Letters | Controls | Files, Board) => self.flap.at.max(0) as usize,
            (Squad, RightBoard) | (Question, Answers) => self.flap.at.max(0) as usize,
            _ => 0,
        }
    }
}

impl PageKind {
    /// How far to the side its boards wait until they come. Nothing for a page on which nothing comes from there.
    fn waits_at(self) -> Option<f32> {
        match self {
            // Only the toothed rails.
            PageKind::Main => Some(50.0),
            PageKind::Team => Some(652.0),
            PageKind::Question => Some(765.0),
            PageKind::Squad => Some(31.0),
            PageKind::Letters => Some(500.0),
            PageKind::Controls => Some(312.0),
            _ => None,
        }
    }
}

/// A page on its way in or out. [`Entrance::step`] is to be called once for each [`PASS`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entrance {
    before: Machine,
    now: Machine,
    is_leaving: bool,
    /// Passes since the rail was heard last.
    quiet_for: i32,
    heard: [Option<(i32, i16)>; 2],
    /// How much wider than the original's screen the window is, on each side.
    beside: f32,
}

impl Entrance {
    /// In a wide window the boards come from its own edges. To be told before a page is drawn.
    pub fn in_window(&mut self, window: (u32, u32)) {
        self.beside = super::beside(Layout::of(window));
    }

    /// The boards were told to go, or have gone.
    pub fn is_leaving(&self) -> bool {
        self.is_leaving
    }

    /// A page that comes.
    pub fn new(page: PageKind) -> Entrance {
        let machine = Machine::new(page);
        Entrance { before: machine, now: machine, is_leaving: false, quiet_for: 0, heard: [None; 2], beside: 0.0 }
    }

    /// A page that stands still.
    pub fn at_rest(page: PageKind) -> Entrance {
        const PASSES: usize = 600;
        let mut entrance = Entrance::new(page);
        for _ in 0..PASSES {
            entrance.step();
            if entrance.is_resting() {
                break;
            }
        }
        entrance.before = entrance.now;
        entrance
    }

    pub fn leave(&mut self) {
        self.is_leaving = true;
        for flap in [&mut self.now.title_flap, &mut self.now.flap, &mut self.now.delay] {
            (flap.goal, flap.moves) = (flap.at, false);
        }
    }

    pub fn step(&mut self) {
        self.before = self.now;
        self.now.step(self.is_leaving);
        self.heard = [self.rail(), self.flaps()];
    }

    /// Number and volume of what was heard in this pass.
    pub fn heard(&self) -> impl Iterator<Item = (i32, i16)> {
        self.heard.into_iter().flatten()
    }

    /// The boards of the main menu and of the teams rattle along their rails, the faster the more often.
    fn rail(&mut self) -> Option<(i32, i16)> {
        const RATTLES: (i32, i16) = (5, 20);
        /// Nothing is heard of what hardly moves.
        const SLOW: i32 = 2;
        let speed = match self.now.page {
            PageKind::Main if self.now.second.at == 0 || self.is_leaving => self.now.board.speed.abs(),
            PageKind::Team => self.now.column.speed.abs(),
            _ => return None,
        };
        self.quiet_for += 1;
        let waits = (if self.is_leaving { 60 } else { 50 } - speed) / 10;
        let is_heard = self.quiet_for > waits && speed > SLOW;
        if is_heard {
            self.quiet_for = 0;
        }
        is_heard.then_some(RATTLES)
    }

    /// Boards that unfold or are folded.
    fn flaps(&self) -> Option<(i32, i16)> {
        const BEGINS: (i32, i16) = (8, 100);
        const TURNS_ONE: (i32, i16) = (6, 50);
        const UNFOLDS: (i32, i16) = (6, 100);
        const IS_THERE: (i32, i16) = (9, 100);
        const ANSWERS: (i32, i16) = (7, 50);
        const KEYS: (i32, i16) = (17, 100);
        let (was, is) = (self.before.flap, self.now.flap);
        let begins = is.moves && !was.moves && is.goal != was.at;
        if was.at == is.at && !begins {
            return None;
        }
        let is_there = is.at == is.goal;
        match self.now.page {
            PageKind::Squad if begins => Some(BEGINS),
            PageKind::Squad => Some(if is_there { IS_THERE } else { TURNS_ONE }),
            PageKind::Letters if begins => Some(UNFOLDS),
            PageKind::Controls if begins => Some(KEYS),
            PageKind::Question if is_there => Some(ANSWERS),
            PageKind::Letters | PageKind::Controls | PageKind::Files if is_there => Some(IS_THERE),
            _ => None,
        }
    }

    /// It has come, and nothing moves any more.
    pub fn is_resting(&self) -> bool {
        let still = |machine: Machine| Machine { is_busy: false, ..machine };
        !self.is_leaving && still(self.before) == still(self.now)
    }

    /// It has gone, and the next page may come.
    pub fn is_over(&self) -> bool {
        self.now.is_over
    }

    /// Nothing was told to turn over in this pass. Only then something may fly, and the page takes keys.
    pub fn is_calm(&self) -> bool {
        !self.now.is_busy
    }

    /// The board comes so fast along its rails that sparks fly.
    pub fn strikes_sparks(&self) -> bool {
        let now = &self.now;
        !self.is_leaving && (now.page == PageKind::Main && now.second.at == 0 && now.board.speed > 2 || now.page == PageKind::Team && now.column.speed < -2)
    }

    /// `part_of_pass`: how much of the way from the pass before to this one is done.
    pub fn shift(&self, part: Part, part_of_pass: f32) -> Option<Shift> {
        let now = self.now.place(part)?;
        let before = self.before.place(part).unwrap_or(now);
        let mut at = [0, 1].map(|i| before[i] as f32 + (now[i] - before[i]) as f32 * part_of_pass);
        if let Some(far) = self.now.page.waits_at().filter(|_| part != Part::Arrows) {
            at[0] = super::from_beside(at[0], far, self.beside);
        }
        Some(Shift { at })
    }

    /// Which of its pictures a part that turns or unfolds shows.
    pub fn picture(&self, part: Part) -> usize {
        self.now.picture(part)
    }

    /// How far the wheels beside the main menu have turned: with the way of its board, also when the volumes push it up.
    pub fn wheels(&self) -> i32 {
        /// They are this far from turning when the board rests.
        const PLAY: i32 = 5;
        let way = if self.now.page == PageKind::Sound { self.now.second.at } else { self.now.board.at };
        (way - PLAY) / 16
    }

    /// The words of the title are pressed flat while it turns: how high letters of this height are then, and how much lower they stand.
    pub fn title_words(&self, height: i32) -> [i32; 2] {
        flattened(self.picture(Part::Title), self.now.page == PageKind::Main, height)
    }
}

/// The words of a title that shows this picture, see [`Entrance::title_words`].
pub fn flattened(picture: usize, is_main: bool, height: i32) -> [i32; 2] {
    /// Of 100, for each picture.
    const FLAT: [i32; 6] = [0, 30, 60, 100, -60, -20];
    const FLAT_IN_MENU: [i32; 6] = [0, 30, 90, -90, -40, 0];
    if is_main { pressed(FLAT_IN_MENU[picture], 1, height) } else { pressed(FLAT[picture], 2, height) }
}

/// The same for the words of the main menu's lines, which turn over together with its title.
pub fn flattened_line(picture: usize, height: i32) -> [i32; 2] {
    const FLAT: [i32; 6] = [0, 100, 100, -70, -20, 0];
    pressed(FLAT[picture], 1, height)
}

/// `flat`: how flat, of 100. `lower`: by which the letters go down with it. Of the letters only so many of their upper rows are left.
fn pressed(flat: i32, lower: i32, height: i32) -> [i32; 2] {
    if flat == 0 {
        return [height, 0];
    }
    let left = 100 - flat.abs();
    [height * left / 100, (flat * lower * 6 / 100 - left * height / 200 + height / 2) * 2]
}

/// The same for a moment after the page began to come or to go. `None`: the part is not to be seen.
pub fn shift(page: PageKind, part: Part, milliseconds: u32, is_leaving: bool) -> Option<Shift> {
    const LONGEST: f32 = 600.0;
    let mut entrance = if is_leaving { Entrance::at_rest(page) } else { Entrance::new(page) };
    if is_leaving {
        entrance.leave();
    }
    let passes = (milliseconds as f32 / PASS).min(LONGEST);
    for _ in 0..=passes as usize {
        entrance.step();
    }
    entrance.shift(part, passes.fract())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(page: PageKind, passes: usize) -> Entrance {
        let mut entrance = Entrance::new(page);
        (0..passes).for_each(|_| entrance.step());
        entrance
    }

    #[test]
    fn the_clock_goes_on_from_where_it_is_when_the_pace_changes() {
        let mut clock = PageClock::default();
        clock.open();
        assert_eq!(clock.at(600_000, Pace::EVEN), 600_000);
        clock.open();
        assert_eq!([40, 80].map(|passed| clock.at(passed, Pace::MEANT)), [600_017, 600_033]);
        clock.open();
        assert_eq!([0, 40].map(|passed| clock.at(passed, Pace::EVEN)), [600_033, 600_073]);
    }

    #[test]
    fn a_second_has_as_many_passes_as_the_pace_says() {
        let passes = |pace: Pace| (pace.time(1000) as f32 / PASS).round();
        assert_eq!([Pace::MEANT, Pace::PLAYSTATION, Pace::EVEN].map(passes), [25.0, 50.0, 60.0]);
        assert_eq!(Pace::EVEN.time(12_345), 12_345);
    }

    #[test]
    fn a_title_swings_to_its_place() {
        let mut title = Slide::new(-150);
        let way: Vec<i32> = (0..8).map(|_| { title.swing(0, [10, 11, 10]); title.at }).collect();
        assert_eq!(way, [-14, 6, 8, 2, -2, -1, 0, 0]);
    }

    #[test]
    fn a_board_is_pulled_away() {
        let mut board = Slide::new(0);
        let way: Vec<i32> = (0..7).map(|_| { board.pull(-649, [15, 80]); board.at }).collect();
        assert_eq!(way, [-30, -90, -180, -300, -450, -610, -649]);
    }

    /// Two, twelve, 22 and 32 passes after the page began, as it was seen in the original.
    #[test]
    fn the_page_of_the_squad_comes() {
        let at = |passes: usize, part: Part| after(PageKind::Squad, passes).shift(part, 1.0).map(|shift| shift.at);
        assert_eq!((at(2, Part::Profile), at(2, Part::Title)), (Some([0.0, 160.0]), Some([0.0, 6.0])));
        assert_eq!((after(PageKind::Squad, 2).picture(Part::Title), at(2, Part::Words)), (3, None));
        assert_eq!((at(12, Part::Buttons), at(12, Part::Portraits)), (Some([0.0, 0.0]), None));
        assert_eq!((after(PageKind::Squad, 12).picture(Part::Title), at(12, Part::Words), at(13, Part::Words)), (0, None, Some([0.0; 2])));
        assert_eq!([13, 14, 19].map(|passes| after(PageKind::Squad, passes).picture(Part::Board)), [0, 1, 6]);
        assert_eq!((at(22, Part::Portraits), at(22, Part::Arrows)), (Some([0.0; 2]), None));
        assert_eq!((at(32, Part::Arrows), at(47, Part::Arrows)), (Some([-7.0, -2.0]), Some([0.0; 2])));
    }

    #[test]
    fn every_page_comes_to_rest_and_goes() {
        use PageKind::*;
        for page in [Main, Team, Question, Squad, Deeds, Calling, Letters, Sound, Controls, Files, Levels] {
            let mut entrance = Entrance::at_rest(page);
            assert!(entrance.is_resting(), "{page:?}");
            for part in [Part::Board, Part::Title, Part::Profile, Part::Buttons, Part::Column, Part::Pipe, Part::Lines] {
                assert!(entrance.shift(part, 1.0).is_none_or(|shift| shift.at == [0.0; 2]), "{page:?} {part:?}");
            }
            assert!(entrance.shift(Part::Words, 1.0).is_some(), "{page:?}");
            entrance.leave();
            let passes = (0..600).take_while(|_| { entrance.step(); !entrance.is_over() }).count();
            assert!(passes < 200, "{page:?}");
        }
    }

    #[test]
    fn words_are_flat_while_the_title_turns() {
        assert_eq!(after(PageKind::Squad, 1).title_words(20), [0, 44]);
    }
}
