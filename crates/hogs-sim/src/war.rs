//! The campaign of one person: the squad with its names, ranks and dead, the points for promotion, and how far the war has come. What
//! a battle leaves is taken from its [`World`]; what the pages between two battles show comes from here. No drawing, no files.
//!
//! The course of it: [`War::new`], [`War::muster`] whenever the page of the squad opens, there [`War::promote`], [`War::swap`] and the
//! names; [`War::begin`] and [`War::choice`] for the next battle; [`War::after`] when it is over, and with what the player answers on
//! the page of its result [`War::go_on`] or [`War::leave_result`].

use crate::campaign::{Choice, CAMPAIGN};
use crate::makers::Person;
use crate::pig::Pig;
use crate::random::Random;
use crate::setup::{Member, Squad};
use crate::thing::Kind;
use crate::turns;
use crate::world::World;

/// Pigs of a squad, and how many of them can be in a battle. The others wait.
pub const MEMBERS: usize = 8;
pub const FIGHTERS: usize = 5;
/// Missions of the war without the training camp.
pub const MISSIONS: usize = CAMPAIGN.len() - 1;
/// The nations as the menus count them; behind the six comes the makers' own squad.
pub const NATIONS: usize = 6;
pub const MAKERS: usize = NATIONS;
/// What the battle calls them.
const IN_BATTLE: [i32; 7] = [0, 2, 1, 4, 5, 3, 6];
/// The highest rank.
const LEGEND: i32 = 16;

/// Letters as the fonts of the game count them.
pub type Letters = Vec<u8>;

/// Maps whose rules differ, by their numbers.
mod map {
    pub const ISLANDS: i32 = 2;
    pub const GUNS: i32 = 7;
    pub const BAY: i32 = 16;
    pub const EMPLACEMENTS: i32 = 19;
    pub const FOOT: i32 = 23;
    pub const LAST: i32 = 24;
}

/// Numbers of the menus' texts.
mod text {
    /// The names of the nations' squads, each followed by those of its pigs.
    pub const SQUADS: i32 = 0xa6;
    pub const EACH: i32 = 10;
    pub const RECRUIT: i32 = 0x113;
    pub const RICH: i32 = 0x2eb;
    pub const MAKERS: i32 = 0x2ed;
    pub const FILMS: i32 = 0x2ef;
    pub const LAST_ENEMY: i32 = 0x2f4;
    /// The leaders of the six nations, who fight in the last mission.
    pub const LEADERS: i32 = 0x2f6;
}

/// How a pig or a squad is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    /// A text of the menus.
    Text(i32),
    /// Came for one that fell; they are numbered.
    Recruit(u8),
    /// The player has written it.
    Own(Letters),
}

/// The battle knows names as numbers. Those from here on are no texts of the menus: see [`War::other_names`].
pub const RECRUIT_NAMES: i32 = 1000;
pub const OWN_NAMES: i32 = 2000;
/// And those of the sides.
pub const SIDE_NAMES: i32 = 3000;

impl Name {
    /// What a nation's squad is called at first.
    pub fn of_squad(nation: usize) -> Name {
        Name::Text(text::SQUADS + nation as i32 * text::EACH)
    }

    /// Letters of it, when `texts` gives those of the menus' texts.
    pub fn letters<'t>(&self, texts: impl Fn(i32) -> &'t [u8]) -> Letters {
        match self {
            Name::Text(number) => texts(*number).to_vec(),
            Name::Recruit(number) => [texts(text::RECRUIT), number.to_string().as_bytes()].concat(),
            Name::Own(letters) => letters.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Dead,
    /// Was there when a mission failed. Nothing but its death and return makes that good again, so the papers go on complaining: a
    /// fault of the original.
    Blamed,
    Fit,
}

/// What a pig did in the last battle in which it was. It stays until the next one, also when it has to wait in between.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deeds {
    pub hurt: i32,
    pub hurt_own: i32,
    pub killed: i8,
    pub killed_own: i8,
    /// Most in one of its turns.
    pub most_killed: i8,
    pub broken: i32,
    pub weapons_used: i16,
    pub medals: i16,
    /// As which of its side it fell, counted from 0.
    pub fell_as: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Soldier {
    pub condition: Condition,
    pub rank: i32,
    /// Which of the nine faces it has, on the pages between the battles.
    pub face: u8,
    pub name: Name,
    /// Its voice, and what it says next. The name in it is not used, see [`Soldier::name`].
    pub person: Person,
    /// Missions it has been in and pigs it has killed, only of missions that were won.
    pub battles: i16,
    pub kills: i16,
    pub last: Deeds,
}

/// A step up: the rank and what it costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub to: i32,
    pub price: i16,
}

/// The ways up from a rank. Only one without any has a choice, that of a calling.
pub fn steps(rank: i32) -> &'static [Step] {
    const fn to(to: i32, price: i16) -> Step {
        Step { to, price }
    }
    const CALLINGS: [Step; 4] = [to(1, 1), to(5, 1), to(8, 1), to(11, 1)];
    static NEXT: [Step; 13] = [
        to(2, 2), to(3, 3), to(4, 6), to(14, 8), to(6, 2), to(7, 3), to(4, 6), to(9, 2), to(10, 3), to(4, 6), to(12, 2), to(13, 3), to(4, 6),
    ];
    match rank {
        0 => &CALLINGS,
        1..=13 => std::slice::from_ref(&NEXT[rank as usize - 1]),
        _ => &[],
    }
}

/// Why nobody is promoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NoSuchPig,
    /// There is no way up, or not this one.
    NoStep,
    TooPoor,
}

/// Everything that is kept from one battle to the next, and that is taken back when a mission is tried again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Army {
    nation: usize,
    name: Name,
    members: Vec<Soldier>,
    points: i16,
    /// Place in the campaign: 0 the camp, then the missions.
    place: usize,
    /// How often the whole war was won.
    round: u8,
    /// The nation that holds the land of each mission. A mission that is won makes it the player's.
    holders: [u8; MISSIONS],
    /// How many recruits have come.
    recruits: u8,
    /// Which of the fighters killed most in the last mission.
    best: usize,
    /// Those that were found alive after the last mission although they fell in it.
    returned: Vec<usize>,
    /// Points the last mission has brought.
    gained: u8,
    /// The player has given a pig its calling once.
    has_called: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct War {
    army: Army,
    /// As it went into the battle, with the enemy it meets there.
    before: Option<Box<Army>>,
    enemy: Squad,
    result: Option<Report>,
}

/// How a pig is shown on the page of the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Unhurt,
    Wounded,
    Buried,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub fate: Fate,
    pub face: u8,
    pub rank: i32,
    pub name: Name,
}

/// What the page of the result shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub won: bool,
    /// The nation as the battle counts them, and the name of the squad.
    pub nation: i32,
    pub squad: Name,
    /// The five that are first in the squad, whether they were in the battle or not.
    pub rows: Vec<Row>,
    /// Medals that could be found, and whether each was.
    pub medals: Vec<bool>,
    /// The medal for a squad that comes home whole.
    pub all_are_home: bool,
    /// Points for all this. The five that come after every fifth mission are not shown.
    pub points: i16,
}

/// What follows a battle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// The page of the result.
    Result(Report),
    /// The camp has no such page: back to the page of the squad.
    Camp,
}

/// What follows the page of the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The same mission once more, against the same enemy: at once to the page with its orders.
    Again,
    /// The page of the squad.
    Squad,
    /// The mission is won: the newspaper, then these films by their numbers, then the page of the squad.
    Won { paper: Paper, films: &'static [u8] },
    /// As before, but more pigs than two fell in the last mission. The war does not begin anew.
    WonForNothing { paper: Paper, films: &'static [u8] },
}

/// The newspaper after a mission that was won.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    /// Whose paper it is, as the battle counts the nations.
    pub nation: i32,
    /// Number of the picture, from 1, and of the article.
    pub picture: u8,
    pub article: u8,
}

/// Names of squads that do something. They are texts of the menus, so they have to be asked for in the player's language.
#[derive(Debug, Clone, Copy)]
pub struct Secrets<'t> {
    pub rich: &'t [u8],
    pub makers: &'t [u8],
    pub films: &'t [u8],
}

impl<'t> Secrets<'t> {
    pub fn read(texts: impl Fn(i32) -> &'t [u8]) -> Self {
        Secrets { rich: texts(text::RICH), makers: texts(text::MAKERS), films: texts(text::FILMS) }
    }
}

/// What the name of a squad has done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// 99 points, and any mission may be chosen: [`War::jump_to`].
    AnyMission,
    /// It has become the squad of the makers, with new pigs and at the beginning of the war.
    Makers,
    /// All films are shown where the next battle would begin.
    Films,
}

impl Soldier {
    pub(crate) fn new(nation: usize, taken: impl Fn(u8) -> bool, random: &mut Random) -> Soldier {
        Soldier::of(nation, draw_person(nation, taken, random))
    }

    /// The one with this number among its nation's names. Nothing: there is none.
    pub(crate) fn numbered(nation: usize, number: usize) -> Option<Soldier> {
        let person = (number < names_of(nation)).then(|| person(nation, number as i32))?;
        Some(Soldier::of(nation, person))
    }

    fn of(nation: usize, person: Person) -> Soldier {
        /// In the lists of names, nine faces follow each other again and again.
        const FACES: i32 = 9;
        let first = first_name(nation);
        Soldier {
            condition: Condition::Fit,
            rank: 0,
            face: ((person.name - first) % FACES) as u8,
            name: Name::Text(person.name),
            person,
            battles: 0,
            kills: 0,
            last: Deeds::default(),
        }
    }
}

const SPEAKERS: i32 = 9;
/// The makers of the game: whose voice each has, and whose way of speaking.
const HEROES: [(u8, usize); 20] = [
    (4, 3), (8, 1), (2, 3), (5, 3), (0, 0), (2, 0), (6, 4), (7, 0), (1, 2), (3, 2),
    (3, 0), (6, 2), (0, 2), (6, 5), (3, 4), (8, 4), (4, 0), (8, 2), (8, 0), (0, 1),
];

/// How many names a nation has.
fn names_of(nation: usize) -> usize {
    if nation < NATIONS { SPEAKERS as usize } else { HEROES.len() }
}

fn first_name(nation: usize) -> i32 {
    text::SQUADS + 1 + nation.min(MAKERS) as i32 * text::EACH
}

/// The pig with this number among the names of a nation.
fn person(nation: usize, number: i32) -> Person {
    let (speaker, voice) = if nation < NATIONS { (number as u8, nation) } else { HEROES[number as usize] };
    Person { name: first_name(nation) + number, voice: IN_BATTLE[voice] as u8, speaker, next_word: 0, next_shout: 0, next_farewell: 0 }
}

pub(crate) fn number_in_nation(nation: usize, person: &Person) -> usize {
    usize::try_from(person.name - first_name(nation)).unwrap_or(0)
}

/// Draws the name of a pig by lot, and with it its voice, until it is one that nobody else has.
pub fn draw_person(nation: usize, taken: impl Fn(u8) -> bool, random: &mut Random) -> Person {
    loop {
        let drawn = person(nation, random.below(names_of(nation) as i32));
        if !taken(drawn.speaker) {
            return drawn;
        }
    }
}

/// The speakers of a place where no squad was yet.
pub(crate) const NOBODY: [u8; MEMBERS] = [0; MEMBERS];

/// Eight new pigs. `before`: the speakers of those that had their places. Nobody gets the voice of one whose place is not taken yet,
/// so where no squad was before, only the last can be the first speaker.
pub(crate) fn draw_soldiers(nation: usize, before: [u8; MEMBERS], random: &mut Random) -> Vec<Soldier> {
    let mut speakers = before;
    (0..MEMBERS).map(|i| {
        let soldier = Soldier::new(nation, |speaker| speakers.iter().enumerate().any(|(k, &other)| k != i && other == speaker), random);
        speakers[i] = soldier.person.speaker;
        soldier
    }).collect()
}

/// Who holds which land: in every five missions each of the other nations once, and the makers of the game at the end.
fn draw_holders(own: usize, random: &mut Random) -> [u8; MISSIONS] {
    const AT_A_TIME: usize = 5;
    let mut holders = [MAKERS as u8; MISSIONS];
    let mut times = [0; NATIONS];
    for (i, holder) in holders.iter_mut().enumerate() {
        let nation = loop {
            let nation = random.below(NATIONS as i32) as usize;
            if nation != own && times[nation] <= i / AT_A_TIME {
                break nation;
            }
        };
        times[nation] += 1;
        *holder = nation as u8;
    }
    // Drawn for the last one, too, and then not used.
    holders[MISSIONS - 1] = MAKERS as u8;
    holders
}

/// The text in front of the number in the name of a recruit.
pub const RECRUIT: i32 = text::RECRUIT;

impl Army {
    fn new(nation: usize, random: &mut Random) -> Army {
        let nation = nation.min(MAKERS);
        let members = draw_soldiers(nation, NOBODY, random);
        Army { members, holders: draw_holders(nation, random), ..Army::empty(nation) }
    }

    /// A squad without pigs at the beginning of the war.
    fn empty(nation: usize) -> Army {
        Army {
            nation,
            name: Name::of_squad(nation),
            members: Vec::new(),
            points: 0,
            place: 0,
            round: 0,
            holders: [0; MISSIONS],
            recruits: 0,
            best: 0,
            returned: Vec::new(),
            gained: 0,
            has_called: false,
        }
    }

    fn speakers(&self) -> [u8; MEMBERS] {
        let mut speakers = NOBODY;
        self.members.iter().zip(&mut speakers).for_each(|(soldier, speaker)| *speaker = soldier.person.speaker);
        speakers
    }

    fn mission(&self) -> i32 {
        CAMPAIGN[self.place.min(MISSIONS)]
    }

    /// How many go into the battle at this place of the campaign.
    fn fighters(&self) -> usize {
        match self.place {
            0 => 1,
            1 => 3,
            _ => FIGHTERS,
        }
    }

    fn alive(&self) -> usize {
        self.members.iter().filter(|soldier| soldier.condition != Condition::Dead).count()
    }

    /// The mission is won: who fell and comes back, and on to the next one. `false`: the war is over and does not begin again.
    fn advance(&mut self) -> bool {
        self.best = 0;
        let mut most = -10;
        for i in 0..self.fighters() {
            let soldier = &mut self.members[i];
            let killed = soldier.last.killed;
            soldier.battles = soldier.battles.wrapping_add(1);
            soldier.kills = soldier.kills.wrapping_add(killed.into());
            if soldier.condition != Condition::Dead && most < killed {
                (self.best, most) = (i, killed);
            }
        }
        /// The last ones to fall are found alive.
        const FOUND: usize = 2;
        let missing = MEMBERS - self.alive();
        let mut fallen = 0;
        if missing > 0 {
            self.returned.clear();
            // A pig that fell in an earlier battle and has not been in one since counts again.
            for (i, soldier) in self.members.iter_mut().enumerate() {
                let Some(order) = soldier.last.fell_as else { continue };
                fallen += 1;
                if usize::from(order) + FOUND >= missing {
                    soldier.condition = Condition::Fit;
                    self.returned.push(i);
                }
            }
        }
        self.place += 1;
        if self.place <= MISSIONS {
            return true;
        }
        if self.round == 0 && fallen > FOUND {
            return false;
        }
        self.round = if self.round == 0 { 1 } else { 2 };
        self.place = 1;
        self.members.iter_mut().for_each(|soldier| soldier.rank = 0);
        (self.points, self.gained) = (0, 0);
        true
    }

    /// Recruits come for the dead. They stand at the end, and the last ones who waited move up.
    fn replace_dead(&mut self, word: Option<usize>, random: &mut Random) {
        /// Letters that have room in the name of a pig. The byte that ends a longer one is written over its face.
        const ROOM: usize = 11;
        let mut end = self.alive();
        for i in 0..MEMBERS {
            if self.members[i].condition != Condition::Dead {
                continue;
            }
            let speakers: Vec<u8> = self.members.iter().map(|soldier| soldier.person.speaker).collect();
            let is_taken = |speaker: u8| speakers.iter().enumerate().any(|(k, &other)| k != i && other == speaker);
            self.recruits = self.recruits.wrapping_add(1);
            let mut recruit = Soldier::new(self.nation, is_taken, random);
            recruit.name = Name::Recruit(self.recruits);
            if word.is_some_and(|letters| letters + self.recruits.to_string().len() > ROOM) {
                recruit.face = 0;
            }
            self.members[i] = recruit;
            self.members.swap(i, end);
            end += 1;
        }
    }

    /// The article depends on how many of the five fighters are not fit, and on the mission that is over.
    fn paper(&self, mission: i32) -> Paper {
        /// Less than this many points are nothing special.
        const PROUD: u8 = 2;
        let missing = self.members.iter().take(FIGHTERS).filter(|soldier| soldier.condition != Condition::Fit).count();
        let turn = (self.place % 4) as u8;
        let (picture, article) = match missing {
            0 if self.gained < PROUD => (2, 5 + turn),
            0 => (1, 1 + turn),
            1 | 2 => (3, 9 + turn),
            3 => (4, 13 + turn),
            _ => (5, 16 + turn),
        };
        let article = match mission {
            _ if missing >= FIGHTERS => article,
            map::ISLANDS => 21,
            map::GUNS => 22,
            map::BAY => 23,
            map::EMPLACEMENTS => 24,
            map::FOOT => 25,
            map::LAST => 26,
            _ => article,
        };
        Paper { nation: IN_BATTLE[self.nation], picture, article }
    }

    /// Films come after every fifth mission, before the last one, and when the war is won.
    fn films(&self) -> &'static [u8] {
        match self.place {
            1 if self.round > 0 => &[8, 9],
            6 => &[3],
            11 => &[4],
            16 => &[5],
            21 => &[6],
            // Behind the last mission it only stands when the war was won for nothing: then the same film comes again.
            25 | 26 => &[7],
            _ => &[],
        }
    }
}

/// Medals that lie in the mission at each place of the campaign, or are given for something in it.
const MEDALS: [usize; CAMPAIGN.len()] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 4, 5, 0];

/// How the battle numbers the nations that the menus count from 0 to 5.
pub fn in_battle(nation: usize) -> i32 {
    IN_BATTLE[nation.min(MAKERS)]
}

impl War {
    /// A new squad of a nation, 0 to 5 as the menus count them, before its training.
    pub fn new(nation: usize, random: &mut Random) -> War {
        War { army: Army::new(nation, random), before: None, enemy: Squad::default(), result: None }
    }

    pub fn members(&self) -> &[Soldier] {
        &self.army.members
    }

    pub fn squad_name(&self) -> &Name {
        &self.army.name
    }

    /// As the menus count it.
    pub fn nation(&self) -> usize {
        self.army.nation
    }

    /// As the battle counts it. Uniforms, newspapers and colours go by this number.
    pub fn nation_in_battle(&self) -> i32 {
        IN_BATTLE[self.army.nation]
    }

    pub fn points(&self) -> i16 {
        self.army.points
    }

    /// Those that the last mission has brought. On the page of the squad they fly in one by one; until then they are missing.
    pub fn new_points(&self) -> u8 {
        self.army.gained
    }

    /// They have flown in.
    pub fn count_new_points(&mut self) {
        self.army.gained = 0;
    }

    /// 0 the camp, 1 to 25 the missions.
    pub fn place(&self) -> usize {
        self.army.place
    }

    /// 0 at first, 1 when the war is fought once more with the makers' squad, 2 when that is won, too.
    pub fn round(&self) -> u8 {
        self.army.round
    }

    pub fn best(&self) -> usize {
        self.army.best
    }

    pub fn returned(&self) -> &[usize] {
        &self.army.returned
    }

    /// Number of the map that comes next.
    pub fn mission(&self) -> i32 {
        self.army.mission()
    }

    /// How many go into the next battle.
    pub fn fighters(&self) -> usize {
        self.army.fighters()
    }

    /// In the second round the computer never misses by intention.
    pub fn enemy_is_perfect(&self) -> bool {
        self.army.round != 0
    }

    /// Whose the lands of the missions are, as the battle counts the nations.
    pub fn holders(&self) -> [i32; MISSIONS] {
        self.army.holders.map(|nation| IN_BATTLE[usize::from(nation).min(MAKERS)])
    }

    /// The page of the squad opens. Recruits come for the dead; after a won war the squad becomes that of the makers.
    ///
    /// `word`: how many letters stand before the number in the name of a recruit, if one whose name is too long loses its face. In
    /// the shipped German game that happens to all from the tenth on: they look alike.
    pub fn muster(&mut self, word: Option<usize>, random: &mut Random) {
        self.army.replace_dead(word, random);
        if self.army.round == 1 && self.army.nation != MAKERS {
            self.army.nation = MAKERS;
            self.army.name = Name::Text(text::MAKERS);
        }
        if self.army.round == 2 {
            self.army.name = Name::Text(text::FILMS);
        }
    }

    /// Looks whether the squad has one of the names that do something. When the page of the squad opens, before [`War::muster`] gives
    /// it a new name, and when the player has named it.
    pub fn heed_name<'t>(&mut self, secrets: &Secrets, texts: impl Fn(i32) -> &'t [u8], random: &mut Random) -> Option<Secret> {
        const RICH: i16 = 99;
        let name = self.army.name.letters(texts);
        if name == secrets.rich {
            self.army.points = RICH;
            Some(Secret::AnyMission)
        } else if name == secrets.makers {
            if self.army.nation == MAKERS {
                return None;
            }
            // A new squad in the place of the old one. What the last battle has left stays.
            let old = &self.army;
            let members = draw_soldiers(MAKERS, old.speakers(), random);
            let holders = draw_holders(MAKERS, random);
            let (best, gained, returned) = (old.best, old.gained, old.returned.clone());
            self.army = Army { members, holders, best, gained, returned, ..Army::empty(MAKERS) };
            Some(Secret::Makers)
        } else if name == secrets.films {
            Some(Secret::Films)
        } else {
            None
        }
    }

    /// Goes to any place of the campaign, for who knows the secret. The land it lies in keeps its holder.
    pub fn jump_to(&mut self, place: usize) {
        self.army.place = place.min(MISSIONS);
    }

    /// The player does not want to be trained.
    pub fn skip_camp(&mut self) {
        self.army.place = self.army.place.max(1);
    }

    pub fn rename_squad(&mut self, letters: Letters) {
        const LONGEST: usize = 13;
        if !letters.is_empty() {
            self.army.name = Name::Own(letters.into_iter().take(LONGEST).collect());
        }
    }

    pub fn rename(&mut self, member: usize, letters: Letters) {
        const LONGEST: usize = 7;
        if let Some(soldier) = self.army.members.get_mut(member).filter(|_| !letters.is_empty()) {
            soldier.name = Name::Own(letters.into_iter().take(LONGEST).collect());
        }
    }

    /// Two pigs change their places. They take their turns in this order, and only the first ones fight.
    pub fn swap(&mut self, one: usize, other: usize) {
        if one < MEMBERS && other < MEMBERS {
            self.army.members.swap(one, other);
        }
    }

    /// Whether the points are enough for any step this pig can take. The page marks those.
    pub fn can_promote(&self, member: usize) -> bool {
        let Some(soldier) = self.army.members.get(member) else { return false };
        self.army.points > 0 && steps(soldier.rank).iter().any(|step| step.price <= self.army.points)
    }

    /// Takes one of the ways up from its rank, see [`steps`].
    pub fn promote(&mut self, member: usize, way: usize) -> Result<Step, Refusal> {
        let soldier = self.army.members.get_mut(member).ok_or(Refusal::NoSuchPig)?;
        let step = *steps(soldier.rank).get(way).ok_or(Refusal::NoStep)?;
        if self.army.points < step.price {
            return Err(Refusal::TooPoor);
        }
        self.army.points -= step.price;
        self.army.has_called |= soldier.rank == 0;
        soldier.rank = step.to;
        Ok(step)
    }

    /// The squad leaves for the next battle, and the enemy it meets gets its pigs.
    pub fn begin(&mut self, random: &mut Random) {
        self.before = Some(Box::new(self.army.clone()));
        self.result = None;
        let holder = match self.army.place {
            0 => (self.army.nation + 1) % NATIONS,
            place => usize::from(self.army.holders[place - 1]).min(MAKERS),
        };
        let member = |soldier: Soldier| Member { rank: 0, nation: IN_BATTLE[holder], person: soldier.person };
        let mut before = NOBODY;
        // The enemy of the mission before had their places.
        self.enemy.members.iter().zip(&mut before).for_each(|(member, speaker)| *speaker = member.person.speaker);
        let members = draw_soldiers(holder, before, random).into_iter().map(member).collect();
        // Drawn for every squad, also for one that has no war of its own.
        draw_holders(holder, random);
        self.enemy = Squad { nation: IN_BATTLE[holder], members };
        if self.army.mission() == map::LAST {
            self.call_leaders();
        }
    }

    /// In the last mission the leaders of the other nations stand beside the last enemy.
    fn call_leaders(&mut self) {
        self.enemy.members[0].person.name = text::LAST_ENEMY;
        let others = (0..NATIONS).filter(|&nation| nation != self.army.nation);
        for (nation, member) in others.zip(&mut self.enemy.members[1..]) {
            member.nation = IN_BATTLE[nation];
            (member.person.name, member.person.voice) = (text::LEADERS + nation as i32, IN_BATTLE[nation] as u8);
        }
    }

    /// Meets the same enemy as another one last did, for comparisons.
    pub fn with_enemy_of(self, other: War) -> War {
        War { enemy: other.enemy, ..self }
    }

    /// The next battle. [`War::begin`] comes first, but not when a mission is tried again.
    pub fn choice(&self, seed: u32) -> Choice {
        let nation = self.nation_in_battle();
        let member = |(i, soldier): (usize, &Soldier)| {
            let name = match soldier.name {
                Name::Text(number) => number,
                Name::Recruit(number) => RECRUIT_NAMES + i32::from(number),
                Name::Own(_) => OWN_NAMES + i as i32,
            };
            Member { rank: soldier.rank, nation, person: Person { name, ..soldier.person } }
        };
        let members = self.army.members.iter().enumerate().map(member).collect();
        Choice { mission: self.army.mission(), simple_weapons: false, recipe: None, enemy_is_perfect: self.enemy_is_perfect(), squads: vec![Squad { nation, members }, self.enemy.clone()], party: None, seed }
    }

    /// Names that the next battle knows by numbers which are not those of texts.
    pub fn other_names<'t>(&self, texts: impl Copy + Fn(i32) -> &'t [u8]) -> Vec<(i32, Letters)> {
        let number = |(i, soldier): (usize, &Soldier)| match soldier.name {
            Name::Text(_) => None,
            Name::Recruit(number) => Some((RECRUIT_NAMES + i32::from(number), soldier.name.letters(texts))),
            Name::Own(_) => Some((OWN_NAMES + i as i32, soldier.name.letters(texts))),
        };
        self.army.members.iter().enumerate().filter_map(number).collect()
    }

    /// The battle is over. `won`: it was decided and the person has won; a battle that was left is lost.
    pub fn after(&mut self, world: &World, won: bool) -> After {
        const PERSON: usize = 0;
        for (soldier, id) in self.army.members.iter_mut().zip(turns::squad(world, PERSON)) {
            let Kind::Pig(pig) = &world.thing(id).kind else { continue };
            take_deeds(soldier, pig);
        }
        self.after_deeds(won)
    }

    fn after_deeds(&mut self, won: bool) -> After {
        if self.army.place == 0 {
            if won {
                self.army.advance();
            }
            return After::Camp;
        }
        let report = if won { self.report_victory() } else { self.report_failure() };
        self.result = Some(report.clone());
        After::Result(report)
    }

    fn report(&self, fates: impl Fn(&Soldier) -> Fate) -> Report {
        let fighters = self.army.fighters();
        let row = |(i, soldier): (usize, &Soldier)| {
            let fate = if i < fighters { fates(soldier) } else { Fate::Unhurt };
            Row { fate, face: soldier.face, rank: soldier.rank, name: soldier.name.clone() }
        };
        Report {
            won: false,
            nation: self.nation_in_battle(),
            squad: self.army.name.clone(),
            rows: self.army.members.iter().take(FIGHTERS).enumerate().map(row).collect(),
            medals: Vec::new(),
            all_are_home: false,
            points: 0,
        }
    }

    /// Nobody comes home well. All of them live on, whoever fell.
    fn report_failure(&mut self) -> Report {
        let report = self.report(|soldier| if soldier.condition == Condition::Dead { Fate::Buried } else { Fate::Wounded });
        self.army.members.iter_mut().take(FIGHTERS).for_each(|soldier| soldier.condition = Condition::Blamed);
        report
    }

    fn report_victory(&self) -> Report {
        /// So many are found alive again; those that fell before them are dead.
        const FOUND: usize = 2;
        let five = &self.army.members[..FIGHTERS];
        let mission = self.army.mission();
        let dead = five.iter().filter(|soldier| soldier.condition == Condition::Dead).count();
        let fate = |soldier: &Soldier| match soldier.last.fell_as {
            Some(order) if dead > FOUND && usize::from(order) + FOUND < dead => Fate::Buried,
            _ if soldier.condition == Condition::Dead => Fate::Wounded,
            _ => Fate::Unhurt,
        };
        // In the bay one medal is given to everybody; why is not settled. In the last mission it is enough if three come home.
        let found = five.iter().map(|soldier| i32::from(soldier.last.medals)).sum::<i32>() + i32::from(mission == map::BAY);
        let all_are_home = if mission == map::LAST { dead <= FOUND } else { dead == 0 };
        let possible = MEDALS[self.army.place.min(MISSIONS)];
        Report {
            won: true,
            medals: (0..possible as i32).map(|i| i < found).collect(),
            all_are_home,
            points: (found as i16).wrapping_add(1 + i16::from(all_are_home)),
            ..self.report(fate)
        }
    }

    /// The player goes on from the page of the result: after a victory to the newspaper, after a failure to another try.
    pub fn go_on(&mut self) -> Next {
        /// Points on top after every fifth mission.
        const EVERY: usize = 5;
        const BONUS: i16 = 5;
        let Some(report) = self.result.take() else { return Next::Squad };
        if !report.won {
            return self.try_again();
        }
        let army = &mut self.army;
        let (mission, place) = (army.mission(), army.place);
        let points = report.points.wrapping_add(if place > 1 && place % EVERY == 0 { BONUS } else { 0 });
        army.points = army.points.wrapping_add(points);
        army.gained = points as u8;
        army.holders[place - 1] = army.nation as u8;
        let goes_on = army.advance();
        let (paper, films) = (army.paper(mission), army.films());
        if goes_on {
            return Next::Won { paper, films };
        }
        // Whoever goes on all the same stands before the last mission again.
        army.place = MISSIONS;
        Next::WonForNothing { paper, films }
    }

    /// The other key on the page of the result. It means the opposite: a victory that was too dear is tried again, and after a failure
    /// the player wants to see the squad first.
    pub fn leave_result(&mut self) -> Next {
        match self.result.take() {
            Some(report) if report.won => self.try_again(),
            _ => Next::Squad,
        }
    }

    fn try_again(&mut self) -> Next {
        if let Some(before) = &self.before {
            self.army = (**before).clone();
        }
        Next::Again
    }
}

fn take_deeds(soldier: &mut Soldier, pig: &Pig) {
    const LIVES: u8 = 0xff;
    if pig.state == Pig::GONE {
        soldier.condition = Condition::Dead;
    }
    let record = &pig.record;
    soldier.last = Deeds {
        hurt: record.hurt,
        hurt_own: record.hurt_own,
        killed: record.killed as i8,
        killed_own: record.killed_own as i8,
        most_killed: record.most_killed as i8,
        broken: record.broken,
        weapons_used: pig.weapons_used,
        medals: pig.points,
        fell_as: Some(pig.left_as).filter(|&order| order != LIVES),
    };
    let person = &mut soldier.person;
    (person.next_word, person.next_shout, person.next_farewell) = (pig.next_word, pig.next_shout, pig.next_farewell);
}

/// A war as it is kept in a file. Everything is in little endian; a text has its length before it.
mod file {
    use super::*;

    const MARK: &[u8; 8] = b"HOGSWAR\0";
    /// Goes up when the format changes.
    const VERSION: u8 = 1;
    /// Bytes of the sum at the end.
    const SUM: usize = 4;

    fn sum(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0x811c_9dc5, |sum, &byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
    }

    struct Writer(Vec<u8>);

    impl Writer {
        fn byte(&mut self, byte: u8) {
            self.0.push(byte);
        }
        fn short(&mut self, number: i16) {
            self.0.extend(number.to_le_bytes());
        }
        fn number(&mut self, number: i32) {
            self.0.extend(number.to_le_bytes());
        }
        fn name(&mut self, name: &Name) {
            match name {
                Name::Text(number) => {
                    self.byte(0);
                    self.number(*number);
                }
                Name::Recruit(number) => self.0.extend([1, *number]),
                Name::Own(letters) => {
                    self.0.extend([2, letters.len() as u8]);
                    self.0.extend(letters);
                }
            }
        }
        fn soldier(&mut self, soldier: &Soldier) {
            let Soldier { condition, rank, face, name, person, battles, kills, last } = soldier;
            self.0.extend([*condition as u8, *rank as u8, *face]);
            self.name(name);
            let Person { name, voice, speaker, next_word, next_shout, next_farewell } = *person;
            self.number(name);
            self.0.extend([voice, speaker, next_word, next_shout, next_farewell]);
            self.short(*battles);
            self.short(*kills);
            let Deeds { hurt, hurt_own, killed, killed_own, most_killed, broken, weapons_used, medals, fell_as } = *last;
            [hurt, hurt_own, broken].into_iter().for_each(|number| self.number(number));
            [killed, killed_own, most_killed].into_iter().for_each(|number| self.byte(number as u8));
            self.short(weapons_used);
            self.short(medals);
            self.byte(fell_as.unwrap_or(0xff));
        }
    }

    struct Reader<'a>(&'a [u8]);

    impl Reader<'_> {
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            let (bytes, rest) = self.0.split_first_chunk::<N>()?;
            self.0 = rest;
            Some(*bytes)
        }
        fn byte(&mut self) -> Option<u8> {
            self.take::<1>().map(|[byte]| byte)
        }
        /// One that has to be less than this.
        fn below(&mut self, end: usize) -> Option<usize> {
            self.byte().map(usize::from).filter(|&number| number < end)
        }
        fn short(&mut self) -> Option<i16> {
            self.take().map(i16::from_le_bytes)
        }
        fn number(&mut self) -> Option<i32> {
            self.take().map(i32::from_le_bytes)
        }
        fn name(&mut self) -> Option<Name> {
            Some(match self.byte()? {
                0 => Name::Text(self.number()?),
                1 => Name::Recruit(self.byte()?),
                2 => {
                    let length = usize::from(self.byte()?);
                    let (letters, rest) = self.0.split_at_checked(length)?;
                    self.0 = rest;
                    Name::Own(letters.to_vec())
                }
                _ => return None,
            })
        }
        fn soldier(&mut self) -> Option<Soldier> {
            let condition = [Condition::Dead, Condition::Blamed, Condition::Fit][self.below(3)?];
            let rank = self.below(LEGEND as usize + 1)? as i32;
            let face = self.below(9)? as u8;
            let name = self.name()?;
            let number = self.number()?;
            let voice = self.below(IN_BATTLE.len())? as u8;
            let [speaker, next_word, next_shout, next_farewell] = self.take()?;
            let person = Person { name: number, voice, speaker, next_word, next_shout, next_farewell };
            let (battles, kills) = (self.short()?, self.short()?);
            let (hurt, hurt_own, broken) = (self.number()?, self.number()?, self.number()?);
            let [killed, killed_own, most_killed] = self.take::<3>()?.map(|byte| byte as i8);
            let (weapons_used, medals) = (self.short()?, self.short()?);
            let fell_as = self.byte().map(|order| Some(order).filter(|&order| order != 0xff))?;
            let last = Deeds { hurt, hurt_own, killed, killed_own, most_killed, broken, weapons_used, medals, fell_as };
            Some(Soldier { condition, rank, face, name, person, battles, kills, last })
        }
        fn army(&mut self) -> Option<Army> {
            let nation = self.below(MAKERS + 1)?;
            let name = self.name()?;
            let points = self.short()?;
            let (place, round) = (self.below(CAMPAIGN.len())?, self.below(3)? as u8);
            let holders: [u8; MISSIONS] = self.take()?;
            if holders.iter().any(|&nation| usize::from(nation) > MAKERS) {
                return None;
            }
            let (recruits, best, gained, has_called) = (self.byte()?, self.below(MEMBERS)?, self.byte()?, self.below(2)? == 1);
            let returned = (0..self.below(MEMBERS + 1)?).map(|_| self.below(MEMBERS)).collect::<Option<_>>()?;
            let members = (0..MEMBERS).map(|_| self.soldier()).collect::<Option<_>>()?;
            let army = Army { nation, name, members, points, place, round, holders, recruits, best, returned, gained, has_called };
            self.0.is_empty().then_some(army)
        }
    }

    impl War {
        /// For a file. Only what the page of the squad has counts: a battle that is going on is not in it.
        pub fn write(&self) -> Vec<u8> {
            let Army { nation, name, members, points, place, round, holders, recruits, best, returned, gained, has_called } = &self.army;
            let mut out = Writer(MARK.to_vec());
            out.byte(VERSION);
            out.byte(*nation as u8);
            out.name(name);
            out.short(*points);
            out.0.extend([*place as u8, *round]);
            out.0.extend(holders);
            out.0.extend([*recruits, *best as u8, *gained, u8::from(*has_called), returned.len() as u8]);
            out.0.extend(returned.iter().map(|&i| i as u8));
            members.iter().for_each(|soldier| out.soldier(soldier));
            let sum = sum(&out.0);
            out.0.extend(sum.to_le_bytes());
            out.0
        }

        pub fn read(bytes: &[u8]) -> Result<War, String> {
            let rest = bytes.strip_prefix(MARK).ok_or("this is no saved campaign")?;
            let (&version, _) = rest.split_first().ok_or("the saved campaign is cut off")?;
            if version != VERSION {
                return Err(format!("a campaign of version {version}, this program reads {VERSION}"));
            }
            let (content, end) = bytes.split_last_chunk::<SUM>().ok_or("the saved campaign is cut off")?;
            let content_of_army = content.get(MARK.len() + 1..).ok_or("the saved campaign is cut off")?;
            if sum(content) != u32::from_le_bytes(*end) {
                return Err("the saved campaign is damaged".into());
            }
            let army = Reader(content_of_army).army().ok_or("the saved campaign has something in it that cannot be")?;
            Ok(War { army, before: None, enemy: Squad::default(), result: None })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn war(place: usize) -> War {
        let mut war = War::new(3, &mut Random(7));
        war.army.place = place;
        war
    }

    /// So many of the first ones fall, in this order.
    fn fall(war: &mut War, order: &[usize]) {
        for (as_which, &i) in order.iter().enumerate() {
            let soldier = &mut war.army.members[i];
            (soldier.condition, soldier.last.fell_as) = (Condition::Dead, Some(as_which as u8));
        }
    }

    fn fates(report: &Report) -> Vec<Fate> {
        report.rows.iter().map(|row| row.fate).collect()
    }

    fn result(after: After) -> Report {
        match after {
            After::Result(report) => report,
            After::Camp => panic!("no page"),
        }
    }

    #[test]
    fn a_new_war() {
        for nation in 0..NATIONS {
            for seed in 0..40 {
                let war = War::new(nation, &mut Random(seed));
                let mut speakers: Vec<u8> = war.members().iter().map(|soldier| soldier.person.speaker).collect();
                speakers.sort_unstable();
                speakers.dedup();
                assert_eq!(speakers.len(), MEMBERS);
                assert!(war.members().iter().all(|soldier| soldier.face == soldier.person.speaker));
                // Every nation but the own one in each five; the last of the last five is the makers' instead.
                for (i, five) in war.army.holders.chunks(5).enumerate() {
                    let mut five = five.to_vec();
                    if i == 4 {
                        assert_eq!(five.pop(), Some(MAKERS as u8));
                    }
                    five.sort_unstable();
                    five.dedup();
                    assert_eq!(five.len(), if i == 4 { 4 } else { 5 });
                    assert!(!five.contains(&(nation as u8)) && five.iter().all(|&other| usize::from(other) < NATIONS));
                }
            }
        }
    }

    /// The squad draws as [`Squad::recruit`] does, so that a play recorded with it begins with the same pigs.
    #[test]
    fn soldiers_are_drawn_like_a_squad() {
        for nation in 0..=MAKERS {
            let (mut one, mut other) = (Random(99), Random(99));
            let squad = Squad::recruit(nation, &mut one);
            let soldiers = draw_soldiers(nation, NOBODY, &mut other);
            assert_eq!(one, other);
            assert_eq!(squad.members.iter().map(|m| m.person).collect::<Vec<_>>(), soldiers.iter().map(|s| s.person).collect::<Vec<_>>());
        }
    }

    #[test]
    fn prices() {
        let up = |mut rank: i32| {
            let mut price = 0;
            while let [step] = steps(rank) {
                (rank, price) = (step.to, price + step.price);
            }
            (rank, price)
        };
        assert_eq!([1, 5, 8, 11].map(up), [(14, 19), (14, 19), (14, 19), (14, 19)]);
        assert!([14, 15, 16, 17, -1].iter().all(|&rank| steps(rank).is_empty()));
    }

    #[test]
    fn promotion_costs() {
        let mut war = war(3);
        assert!(!war.can_promote(0));
        assert_eq!(war.promote(0, 2), Err(Refusal::TooPoor));
        war.army.points = 2;
        assert!(war.can_promote(0));
        assert_eq!(war.promote(0, 2), Ok(Step { to: 8, price: 1 }));
        assert_eq!((war.points(), war.members()[0].rank), (1, 8));
        assert!(!war.can_promote(0) && war.can_promote(1));
        assert_eq!(war.promote(0, 1), Err(Refusal::NoStep));
        assert_eq!(war.promote(8, 0), Err(Refusal::NoSuchPig));
    }

    #[test]
    fn a_whole_victory() {
        let mut war = war(5);
        war.army.members[1].last.medals = 1;
        let holder = usize::from(war.army.holders[4]);
        assert_ne!(holder, 3);
        let report = result(war.after_deeds(true));
        assert_eq!((fates(&report), report.all_are_home, report.points), (vec![Fate::Unhurt; 5], true, 3));
        // The fifth mission: five more.
        let next = war.go_on();
        assert_eq!((war.points(), war.new_points(), war.place()), (8, 8, 6));
        assert_eq!(war.army.holders[4], 3);
        assert_eq!(next, Next::Won { paper: Paper { nation: 4, picture: 1, article: 21 }, films: &[3] }, "the islands have an article of their own");
        assert_eq!(war.members().iter().map(|soldier| soldier.battles).collect::<Vec<_>>(), [1, 1, 1, 1, 1, 0, 0, 0]);
    }

    #[test]
    fn the_last_two_that_fall_come_back() {
        let mut war = war(9);
        fall(&mut war, &[4, 0, 2]);
        let names: Vec<Name> = war.members().iter().map(|soldier| soldier.name.clone()).collect();
        let report = result(war.after_deeds(true));
        assert_eq!(fates(&report), [Fate::Wounded, Fate::Unhurt, Fate::Wounded, Fate::Unhurt, Fate::Buried]);
        assert_eq!((report.points, report.medals.as_slice()), (1, &[false][..]));
        let Next::Won { paper, .. } = war.go_on() else { panic!() };
        assert_eq!((war.returned(), paper.picture, paper.article), (&[0, 2][..], 3, 9 + 10 % 4));
        assert_eq!(war.army.alive(), 7);
        war.muster(None, &mut Random(1));
        // The last of those who wait moves up, and the recruit takes its place.
        let now: Vec<Name> = war.members().iter().map(|soldier| soldier.name.clone()).collect();
        assert_eq!((&now[..4], &now[4], &now[7]), (&names[..4], &names[7], &Name::Recruit(1)));
        assert_eq!(war.army.alive(), 8);
    }

    #[test]
    fn long_names_of_recruits() {
        let faces = |word| {
            let mut war = war(3);
            war.army.recruits = 8;
            war.army.members.iter_mut().take(4).for_each(|soldier| soldier.condition = Condition::Dead);
            war.muster(word, &mut Random(5));
            war.members().iter().filter(|soldier| matches!(soldier.name, Name::Recruit(_))).map(|soldier| soldier.face).collect::<Vec<_>>()
        };
        let kept = faces(None);
        assert!(kept[1..].iter().all(|&face| face != 0), "a bad seed for this test: {kept:?}");
        assert_eq!(faces(Some(10)), [kept[0], 0, 0, 0]);
        assert_eq!(faces(Some(7)), kept);
    }

    #[test]
    fn a_failure_is_tried_again_or_looked_at() {
        let mut war = war(4);
        war.begin(&mut Random(3));
        let (before, enemy) = (war.army.clone(), war.enemy.clone());
        fall(&mut war, &[1]);
        war.army.members[0].last.medals = 1;
        let report = result(war.after_deeds(false));
        let wounded = Fate::Wounded;
        assert_eq!(fates(&report), [wounded, Fate::Buried, wounded, wounded, wounded]);
        let mut other = war.clone();
        assert_eq!(war.go_on(), Next::Again);
        assert_eq!((&war.army, &war.enemy), (&before, &enemy));
        assert_eq!(other.leave_result(), Next::Squad);
        assert_eq!((other.place(), other.points()), (4, 0));
        assert!(other.members().iter().take(FIGHTERS).all(|soldier| soldier.condition == Condition::Blamed));
        // Blamed once, the papers find five missing after every victory.
        other.after_deeds(true);
        let Next::Won { paper, .. } = other.go_on() else { panic!() };
        assert_eq!((paper.picture, paper.article), (5, 16 + 5 % 4));
    }

    #[test]
    fn a_dear_victory_can_be_tried_again() {
        let mut war = war(4);
        war.begin(&mut Random(3));
        let before = war.army.clone();
        fall(&mut war, &[0, 1, 2]);
        war.after_deeds(true);
        assert_eq!(war.leave_result(), Next::Again);
        assert_eq!(war.army, before);
    }

    #[test]
    fn only_the_fighters_can_be_wounded() {
        let mut war = war(1);
        assert_eq!(war.fighters(), 3);
        fall(&mut war, &[4]);
        assert_eq!(fates(&result(war.after_deeds(true)))[4], Fate::Unhurt);
    }

    #[test]
    fn medals() {
        let report = |place: usize, found: i16| {
            let mut war = war(place);
            war.army.members[2].last.medals = found;
            result(war.after_deeds(true))
        };
        assert!(report(8, 0).medals.is_empty());
        assert_eq!(report(21, 2).medals, [true, true, false]);
        assert_eq!(report(24, 5).medals, [true; 5]);
        let bay = CAMPAIGN.iter().position(|&mission| mission == map::BAY).unwrap();
        assert_eq!((bay, report(bay, 0).medals, report(bay, 0).points), (15, vec![true], 3));
    }

    #[test]
    fn the_last_mission_and_the_second_round() {
        let mut war = war(25);
        war.army.points = 12;
        war.army.members[0].rank = 14;
        fall(&mut war, &[3, 1]);
        let report = result(war.after_deeds(true));
        assert!(report.all_are_home && report.points == 2);
        let Next::Won { films, paper } = war.go_on() else { panic!() };
        assert_eq!((films, paper.article), (&[8, 9][..], 26));
        assert_eq!((war.place(), war.round(), war.points(), war.members()[0].rank), (1, 1, 0, 0));
        assert!(war.enemy_is_perfect());
        war.muster(None, &mut Random(0));
        assert_eq!((war.nation(), war.squad_name()), (MAKERS, &Name::Text(text::MAKERS)));
        // The land that was won before is defended by the squad one had then.
        war.begin(&mut Random(0));
        assert_ne!(war.enemy.nation, IN_BATTLE[3]);
        assert_eq!(war.army.holders[24], 3);
    }

    #[test]
    fn a_war_won_with_too_many_dead_is_over() {
        let mut war = war(25);
        fall(&mut war, &[3, 1, 0]);
        war.after_deeds(true);
        assert!(matches!(war.go_on(), Next::WonForNothing { films: &[7], .. }));
        war.army.round = 1;
        war.army.place = 25;
        fall(&mut war, &[3, 1, 0]);
        war.after_deeds(true);
        assert!(matches!(war.go_on(), Next::Won { .. }));
        assert_eq!(war.round(), 2);
    }

    #[test]
    fn the_leaders_come_last() {
        let mut war = war(25);
        war.begin(&mut Random(5));
        let names: Vec<i32> = war.enemy.members.iter().map(|member| member.person.name).collect();
        assert_eq!(names[..6], [text::LAST_ENEMY, 0x2f6, 0x2f7, 0x2f8, 0x2fa, 0x2fb]);
        assert_eq!(war.enemy.members[5].nation, IN_BATTLE[5]);
        assert_eq!(war.enemy.nation, 6);
    }

    #[test]
    fn the_camp_has_no_result() {
        let mut war = war(0);
        assert_eq!((war.after_deeds(false), war.place()), (After::Camp, 0));
        assert_eq!((war.after_deeds(true), war.place()), (After::Camp, 1));
        assert_eq!(war.points(), 0);
    }

    #[test]
    fn names_in_a_battle() {
        let mut war = war(2);
        war.rename(1, b"HAMLETTO".to_vec());
        war.army.members[2].name = Name::Recruit(4);
        war.begin(&mut Random(1));
        let choice = war.choice(9);
        let names: Vec<i32> = choice.squads[0].members.iter().map(|member| member.person.name).collect();
        assert_eq!(names[1..3], [OWN_NAMES + 1, RECRUIT_NAMES + 4]);
        let texts = |_: i32| &b"ROOKIE"[..];
        assert_eq!(war.other_names(texts), [(OWN_NAMES + 1, b"HAMLETT".to_vec()), (RECRUIT_NAMES + 4, b"ROOKIE4".to_vec())]);
    }

    #[test]
    fn secret_names() {
        let texts = |number: i32| match number {
            text::RICH => &b"NAUGHTY"[..],
            text::MAKERS => b"MARDY",
            text::FILMS => b"PRYING",
            _ => b"X",
        };
        let secrets = Secrets::read(texts);
        let mut war = war(7);
        assert_eq!(war.heed_name(&secrets, texts, &mut Random(1)), None);
        war.rename_squad(b"NAUGHTY".to_vec());
        assert_eq!((war.heed_name(&secrets, texts, &mut Random(1)), war.points()), (Some(Secret::AnyMission), 99));
        war.rename_squad(b"MARDY".to_vec());
        assert_eq!(war.heed_name(&secrets, texts, &mut Random(1)), Some(Secret::Makers));
        assert_eq!((war.nation(), war.place(), war.points()), (MAKERS, 0, 0));
    }

    #[test]
    fn a_saved_war_comes_back() {
        let mut war = war(17);
        fall(&mut war, &[2]);
        war.rename_squad(b"MY PIGS".to_vec());
        war.after_deeds(true);
        war.go_on();
        war.muster(None, &mut Random(4));
        let bytes = war.write();
        let read = War::read(&bytes).unwrap();
        assert_eq!(read.army, war.army);
        assert_eq!(read.write(), bytes);
        assert!(War::read(&bytes[..bytes.len() - 1]).is_err());
        let mut damaged = bytes.clone();
        damaged[20] ^= 1;
        assert!(War::read(&damaged).is_err() && War::read(b"HOGSWAR\0\x09").is_err() && War::read(b"").is_err());
    }
}
