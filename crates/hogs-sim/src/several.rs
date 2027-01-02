//! Several players at one PC: who plays, where, by which rules and with which squads, and what comes out in the end.

use crate::campaign::{Choice, Party};
use crate::chance::{mission_of_colours, Recipe};
use crate::makers::Person;
use crate::random::Random;
use crate::setup::{Member, Squad};
use crate::thing::Kind;
use crate::turns;
use crate::war::{draw_soldiers, number_in_nation, NOBODY, in_battle, Letters, Name, Secrets, Soldier, FIGHTERS, MAKERS, MEMBERS, NATIONS, OWN_NAMES, SIDE_NAMES};
use crate::world::World;

fn around(value: usize, by: i32, count: usize) -> usize {
    (value as i32 + by).rem_euclid(count as i32) as usize
}

/// One of the four places at the table. All persons use the same keys and the same pad, one after the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Person,
    Computer,
    Nobody,
}

pub const PLACES: usize = 4;

impl Place {
    const ALL: [Place; 3] = [Place::Person, Place::Computer, Place::Nobody];

    /// The next one or the one before, round and round.
    pub fn turned(self, by: i32) -> Place {
        Place::ALL[around(self as usize, by, Place::ALL.len())]
    }
}

/// Who sits where before anybody has changed it.
pub const AT_FIRST: [Place; PLACES] = [Place::Person, Place::Person, Place::Computer, Place::Nobody];

/// At least two have to play, and one of them has to be a person.
pub fn can_begin(places: &[Place; PLACES]) -> bool {
    places.contains(&Place::Person) && places.iter().filter(|&&place| place != Place::Nobody).count() > 1
}

/// The groups in which the levels are offered, in the order of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Rookies,
    Experts,
    Butchers,
    /// Whoever has the most points in the end has won: the dead come back.
    Slaughter,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Rookies, Group::Experts, Group::Butchers, Group::Slaughter];

    pub fn levels(self) -> &'static [Level] {
        match self {
            Group::Rookies => &ROOKIES,
            Group::Experts | Group::Slaughter => &EXPERTS,
            Group::Butchers => &BUTCHERS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    /// Number of the map, see [`crate::campaign::map_name`].
    pub mission: i32,
    /// Its name among the menus' texts.
    pub name: i32,
    /// Whether two, three and four can play on it.
    players: [bool; 3],
}

impl Level {
    pub fn is_for(&self, players: usize) -> bool {
        players.checked_sub(2).and_then(|more| self.players.get(more)).is_some_and(|&is_for| is_for)
    }
}

const fn level(name: i32, mission: i32) -> Level {
    Level { mission, name, players: [true; 3] }
}

/// Not for three, and for four only if `more`.
const fn not_for(name: i32, mission: i32, more: bool) -> Level {
    Level { mission, name, players: [true, false, more] }
}

const ROOKIES: [Level; 6] = [level(0x2d0, 44), level(0x2d1, 45), level(0x2d5, 42), level(0x2d4, 40), level(0x2d3, 41), level(0x2d2, 43)];
const EXPERTS: [Level; 10] = [
    level(0x2d9, 46), level(0x2db, 48), level(0x2d7, 35), level(0x2d8, 36), level(0x2de, 51), level(0x2d6, 31), level(0x2dd, 34), level(0x2df, 52),
    level(0x2da, 47), level(0x2dc, 50),
];
const BUTCHERS: [Level; 8] = [
    not_for(0x2e2, 27, false), not_for(0x2e8, 29, false), not_for(0x2e1, 28, false), level(0x2e3, 32), level(0x2e7, 33), level(0x2e4, 37),
    not_for(0x2e0, 38, true), not_for(0x2e5, 39, true),
];

/// What can be agreed on, in the order of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// One more or one less for everybody.
    Pigs,
    Turn,
    /// Points that end a slaughter. Without one it means nothing.
    Limit,
    Health,
    SuddenDeath,
    ChoosesPig,
}

impl Rule {
    pub const ALL: [Rule; 6] = [Rule::Pigs, Rule::Turn, Rule::Limit, Rule::Health, Rule::SuddenDeath, Rule::ChoosesPig];
    /// How many values each has.
    const COUNTS: [usize; 6] = [3, TURNS.len(), LIMITS.len(), HEALTH.len(), LAST_ROUNDS.len(), 2];
}

/// Seconds, points, how health is scaled (2 is the usual), and rounds.
const TURNS: [i32; 6] = [10, 20, 30, 45, 60, 99];
const LIMITS: [i16; 9] = [3, 4, 5, 6, 7, 8, 9, 10, 20];
const HEALTH: [i32; 3] = [2, 1, 4];
const LAST_ROUNDS: [Option<i32>; 4] = [None, Some(10), Some(20), Some(30)];

/// For each [`Rule`] which of its values is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyRules([usize; 6]);

impl Default for PartyRules {
    fn default() -> Self {
        PartyRules([1, 3, 2, 0, 0, 0])
    }
}

impl PartyRules {
    /// Nothing: one of them has no such value.
    pub fn of(values: [usize; 6]) -> Option<PartyRules> {
        values.iter().zip(Rule::COUNTS).all(|(&value, count)| value < count).then_some(PartyRules(values))
    }

    /// In the order of [`Rule::ALL`].
    pub fn values(&self) -> [usize; 6] {
        self.0
    }

    pub fn value(&self, rule: Rule) -> usize {
        self.0[rule as usize]
    }

    /// To the next value or the one before, round and round.
    pub fn change(&mut self, rule: Rule, by: i32) {
        self.0[rule as usize] = around(self.value(rule), by, Rule::COUNTS[rule as usize]);
    }

    /// Pigs of each player: the more play, the fewer.
    pub fn pigs(&self, players: usize) -> usize {
        (5 + self.value(Rule::Pigs)).saturating_sub(players)
    }
}

/// The squad of a player. The first five can come into a battle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartySquad {
    /// As the menus count them. Whoever takes the name of the game's makers gets their squad, 6.
    pub nation: usize,
    /// The nation that was chosen. No two players have the same.
    chosen: usize,
    pub name: Name,
    pub members: Vec<Soldier>,
    /// Places whose pig was given a name. It stays when the team changes, even if the pigs have changed their places since.
    renamed: [bool; FIGHTERS],
    is_ready: bool,
}

/// What the first pigs are at the beginning: commando, heavy, spy, engineer and a recruit.
const RANKS: [i32; MEMBERS] = [4, 1, 8, 5, 0, 4, 4, 4];
/// What a pig can be made, round and round.
const CALLINGS: [i32; 6] = [4, 1, 8, 5, 11, 0];

impl PartySquad {
    fn new(nation: usize, random: &mut Random) -> PartySquad {
        let members = draw_soldiers(nation, NOBODY, random);
        PartySquad { nation, chosen: nation, name: Name::of_squad(nation), members, renamed: [false; FIGHTERS], is_ready: false }
    }

    /// Other pigs for all that have no name of their own. They keep the ranks of those before them.
    fn join(&mut self, nation: usize, random: &mut Random) {
        (self.nation, self.chosen, self.name) = (nation, nation, Name::of_squad(nation));
        for i in (0..FIGHTERS).filter(|&i| !self.renamed[i]) {
            let is_taken = |speaker: u8| self.members.iter().enumerate().any(|(k, other)| k != i && other.person.speaker == speaker);
            let other = Soldier::new(nation, is_taken, random);
            let member = &mut self.members[i];
            (member.face, member.name, member.person) = (other.face, other.name, other.person);
        }
    }

    pub fn swap(&mut self, one: usize, other: usize) {
        if one.max(other) < FIGHTERS {
            self.members.swap(one, other);
        }
    }

    pub fn change_rank(&mut self, pig: usize, by: i32) {
        if let Some(member) = self.members.get_mut(pig) {
            let at = CALLINGS.iter().position(|&calling| calling == member.rank).unwrap_or(0);
            member.rank = CALLINGS[around(at, by, CALLINGS.len())];
        }
    }

    pub fn rename_pig(&mut self, pig: usize, letters: Letters) {
        if let (Some(member), Some(is_renamed)) = (self.members.get_mut(pig), self.renamed.get_mut(pig)) {
            (member.name, *is_renamed) = (Name::Own(letters), true);
        }
    }

    /// The name is lost when the team changes.
    pub fn rename(&mut self, letters: Letters, secrets: &Secrets, random: &mut Random) {
        if letters == secrets.makers && self.nation != MAKERS {
            let mut before = NOBODY;
            self.members.iter().zip(&mut before).for_each(|(member, speaker)| *speaker = member.person.speaker);
            self.members = draw_soldiers(MAKERS, before, random);
            (self.nation, self.name) = (MAKERS, Name::of_squad(MAKERS));
        } else {
            self.name = Name::Own(letters);
        }
    }
}

/// A pig of a squad in a few small numbers, for another PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recruit {
    /// Which of the callings it has, and which of its nation's names, with the voice that goes with that.
    pub calling: usize,
    pub number: usize,
    /// If it was given one.
    pub name: Option<Letters>,
}

/// A squad in the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roll {
    pub nation: usize,
    pub name: Option<Letters>,
    pub pigs: Vec<Recruit>,
}

/// Letters of the longest names, as the board of letters takes them.
pub const LONGEST_SQUAD: usize = 13;
pub const LONGEST_PIG: usize = 7;

impl PartySquad {
    pub fn roll(&self) -> Roll {
        let own = |name: &Name| if let Name::Own(letters) = name { Some(letters.clone()) } else { None };
        let pig = |soldier: &Soldier| Recruit {
            calling: CALLINGS.iter().position(|&calling| calling == soldier.rank).unwrap_or(0),
            number: number_in_nation(self.nation, &soldier.person),
            name: own(&soldier.name),
        };
        Roll { nation: self.nation, name: own(&self.name), pigs: self.members.iter().map(pig).collect() }
    }

    /// Nothing: no squad can be like that.
    pub fn of_roll(roll: &Roll) -> Option<PartySquad> {
        let Roll { nation, name, pigs } = roll;
        let is_name = |name: &Option<Letters>, longest: usize| name.as_ref().is_none_or(|letters| (1..=longest).contains(&letters.len()) && letters.iter().all(|&letter| letter >= b' '));
        if *nation > MAKERS || pigs.len() != MEMBERS || !is_name(name, LONGEST_SQUAD) || !pigs.iter().all(|pig| is_name(&pig.name, LONGEST_PIG)) {
            return None;
        }
        let mut squad = PartySquad::new(*nation, &mut Random(0));
        squad.is_ready = true;
        if let Some(name) = name {
            squad.name = Name::Own(name.clone());
        }
        for (i, (member, pig)) in squad.members.iter_mut().zip(pigs).enumerate() {
            *member = Soldier::numbered(*nation, pig.number)?;
            member.rank = *CALLINGS.get(pig.calling)?;
            if let Some(name) = &pig.name {
                member.name = Name::Own(name.clone());
                if let Some(is_renamed) = squad.renamed.get_mut(i) { *is_renamed = true }
            }
        }
        Some(squad)
    }
}

/// All that is settled before a battle. It stays for the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Several {
    /// Nobody's place is left out.
    by_computer: Vec<bool>,
    pub squads: Vec<PartySquad>,
    pub group: Group,
    pub level: Level,
    /// The level is made by lot, after this recipe.
    recipe: Option<Recipe>,
    pub rules: PartyRules,
}

impl Several {
    /// All have taken their places. Nothing if they cannot begin, see [`can_begin`].
    pub fn seat(places: &[Place; PLACES], rules: PartyRules, random: &mut Random) -> Option<Several> {
        let by_computer: Vec<bool> = places.iter().filter(|&&place| place != Place::Nobody).map(|&place| place == Place::Computer).collect();
        let squads = (0..by_computer.len()).map(|player| PartySquad::new(player, random)).collect();
        can_begin(places).then_some(Several { by_computer, squads, group: Group::Rookies, level: ROOKIES[0], recipe: None, rules })
    }

    /// As it was settled on several PCs: who plays, and with which squads. Nothing: that is no battle.
    pub fn of_room(by_computer: Vec<bool>, squads: Vec<PartySquad>, rules: PartyRules) -> Option<Several> {
        let is_one = (2..=PLACES).contains(&squads.len()) && by_computer.len() == squads.len() && by_computer.contains(&false);
        is_one.then(|| Several { by_computer, squads, group: Group::Rookies, level: ROOKIES[0], recipe: None, rules })
    }

    /// For the pages of squads that come from elsewhere. One more stands behind them, which has nothing yet.
    pub fn to_dress(mut squads: Vec<PartySquad>, rules: PartyRules) -> Several {
        squads.push(PartySquad::new(0, &mut Random(0)));
        Several { by_computer: vec![false; squads.len()], squads, group: Group::Rookies, level: ROOKIES[0], recipe: None, rules }
    }

    /// Before the page of a player's squad opens: the first time it gets its ranks, and a nation by lot that nobody before has.
    pub fn prepare(&mut self, player: usize, random: &mut Random) {
        if self.squads[player].is_ready {
            return;
        }
        let nation = loop {
            let nation = random.below(NATIONS as i32) as usize;
            if self.squads[..player].iter().all(|squad| squad.chosen != nation) {
                break nation;
            }
        };
        let squad = &mut self.squads[player];
        squad.is_ready = true;
        squad.members.iter_mut().zip(RANKS).for_each(|(member, rank)| member.rank = rank);
        squad.join(nation, random);
    }

    /// The next nation that nobody has whose squad was seen already.
    pub fn change_team(&mut self, player: usize, random: &mut Random) {
        let is_free = |nation: usize| self.squads.iter().all(|squad| !squad.is_ready || squad.chosen != nation);
        let now = self.squads[player].chosen;
        let next = (1..=NATIONS).map(|by| (now + by) % NATIONS).find(|&nation| is_free(nation));
        self.squads[player].join(next.unwrap_or(now), random);
    }

    /// The mission whose colours the pigs have after the battle.
    pub fn mission_of_colours(&self) -> i32 {
        self.recipe.as_ref().map_or(self.level.mission, |recipe| mission_of_colours(recipe.mission(), recipe.landscape))
    }

    pub fn choose_level(&mut self, group: Group, level: Level) {
        (self.group, self.level, self.recipe) = (group, level, None);
    }

    /// A level that is made by lot. `group`: rookies, or a slaughter.
    pub fn make_level(&mut self, group: Group, recipe: Recipe) {
        self.choose_level(group, level(0, recipe.mission()));
        self.recipe = Some(recipe);
    }

    /// The battle. The squads stay as they are, whatever happens in it.
    pub fn choice(&self, seed: u32) -> Choice {
        let squad = |(player, squad): (usize, &PartySquad)| {
            let nation = in_battle(squad.nation);
            let member = |(i, soldier): (usize, &Soldier)| {
                let name = match soldier.name {
                    Name::Text(number) => number,
                    _ => name_number(player, i),
                };
                Member { rank: soldier.rank, nation, person: Person { name, ..soldier.person } }
            };
            Squad { nation, members: squad.members.iter().enumerate().map(member).collect() }
        };
        let party = Party {
            by_computer: self.by_computer.clone(),
            pigs: self.rules.pigs(self.squads.len()),
            turn: TURNS[self.rules.value(Rule::Turn)],
            last_round: LAST_ROUNDS[self.rules.value(Rule::SuddenDeath)],
            score_to_win: (self.group == Group::Slaughter).then_some(LIMITS[self.rules.value(Rule::Limit)]),
            chooses_pig: self.rules.value(Rule::ChoosesPig) != 0,
            health_scale: HEALTH[self.rules.value(Rule::Health)],
        };
        let squads = self.squads.iter().enumerate().map(squad).collect();
        Choice { mission: self.level.mission, recipe: self.recipe.clone(), simple_weapons: false, squads, party: Some(party), enemy_is_perfect: false, seed }
    }

    /// Names the battle knows by numbers that are not those of texts: of all sides, and of pigs that were given one.
    pub fn names<'t>(&self, texts: impl Copy + Fn(i32) -> &'t [u8]) -> Vec<(i32, Letters)> {
        let mut names = Vec::new();
        for (player, squad) in self.squads.iter().enumerate() {
            names.push((SIDE_NAMES + player as i32, squad.name.letters(texts)));
            let own = squad.members.iter().enumerate().filter(|(_, soldier)| !matches!(soldier.name, Name::Text(_)));
            names.extend(own.map(|(i, soldier)| (name_number(player, i), soldier.name.letters(texts))));
        }
        names
    }

    /// The players of a battle that was not chosen here. Good for its score and nothing else. `names` as [`Several::names`] gives them.
    pub fn played(choice: &Choice, names: &[(i32, Letters)]) -> Option<Several> {
        let party = choice.party.as_ref()?;
        let name = |number: i32| names.iter().find(|(its, _)| *its == number).map(|(_, letters)| Name::Own(letters.clone()));
        let squad = |(player, squad): (usize, &Squad)| {
            let nation = (0..=MAKERS).find(|&nation| in_battle(nation) == squad.nation).unwrap_or_default();
            let mut played = PartySquad::new(nation, &mut Random(0));
            played.name = name(SIDE_NAMES + player as i32).unwrap_or(played.name);
            for (soldier, member) in played.members.iter_mut().zip(&squad.members) {
                soldier.name = name(member.person.name).unwrap_or(Name::Text(member.person.name));
            }
            played
        };
        let group = if party.score_to_win.is_some() { Group::Slaughter } else { Group::Rookies };
        let squads = choice.squads.iter().enumerate().map(squad).collect();
        Some(Several { by_computer: party.by_computer.clone(), squads, group, level: level(0, choice.mission), recipe: choice.recipe.clone(), rules: PartyRules::default() })
    }

    /// The battle is over. `winner`: the only one who has won. Nothing if there are more or none, or if the battle was left.
    pub fn score(&self, world: &World, winner: Option<usize>, was_left: bool) -> Score {
        let deeds: Vec<Vec<Deed>> = (0..self.squads.len()).map(|player| deeds_of(world, player)).collect();
        let scores: Vec<i32> = (0..self.squads.len()).map(|player| world.stage.players.get(player).map_or(0, |seat| seat.score)).collect();
        self.score_of(&deeds, &scores, winner, was_left)
    }

    /// `deeds` of the pigs of each player, `scores` of a slaughter.
    pub fn score_of(&self, deeds: &[Vec<Deed>], scores: &[i32], winner: Option<usize>, was_left: bool) -> Score {
        let bonus = bonus(deeds);
        let points = |(player, squad): (usize, &PartySquad)| {
            let sum = |of: fn(&Deed) -> i8| deeds[player].iter().map(|deed| i32::from(of(deed))).sum::<i32>();
            let (killed, killed_own) = (sum(|deed| deed.killed), sum(|deed| deed.killed_own));
            let won = if winner == Some(player) { WON } else { 0 };
            let extra = bonus.filter(|bonus| bonus.player == player).map_or(0, |bonus| bonus.points);
            Points { squad: squad.name.clone(), nation: in_battle(squad.nation), killed, killed_own, total: killed - killed_own + won + extra, score: scores[player] }
        };
        let players: Vec<Points> = self.squads.iter().enumerate().map(points).collect();
        let bonus = bonus.map(|bonus| (self.squads[bonus.player].members[bonus.pig].name.clone(), bonus));
        Score { best: only_best(&players), players, winner, bonus, was_left, is_slaughter: self.group == Group::Slaughter }
    }
}

/// Of the first pigs of a side.
fn deeds_of(world: &World, player: usize) -> Vec<Deed> {
    let deed = |id| match &world.thing(id).kind {
        Kind::Pig(pig) => {
            let record = &pig.record;
            Some(Deed { killed: record.killed as i8, killed_own: record.killed_own as i8, most_killed: record.most_killed as i8, hurt: record.hurt / 128 })
        }
        _ => None,
    };
    turns::squad(world, player).into_iter().take(FIGHTERS).filter_map(deed).collect()
}

fn name_number(player: usize, pig: usize) -> i32 {
    OWN_NAMES + (player * MEMBERS + pig) as i32
}

/// Points for the victory.
pub const WON: i32 = 3;

/// What counts of a pig's record. `hurt` in whole points of health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Deed {
    pub killed: i8,
    pub killed_own: i8,
    /// Most in one life.
    pub most_killed: i8,
    pub hurt: i32,
}

/// What a player has achieved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Points {
    pub squad: Name,
    /// By the number the battle gives it.
    pub nation: i32,
    pub killed: i32,
    pub killed_own: i32,
    pub total: i32,
    /// In a slaughter this alone counts.
    pub score: i32,
}

/// Extra points for the pig of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bonus {
    pub player: usize,
    pub pig: usize,
    /// What it is called for it: a text of the battle.
    pub title: i32,
    pub points: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub players: Vec<Points>,
    pub winner: Option<usize>,
    /// The only one with the most points.
    pub best: Option<usize>,
    /// With the name of the pig.
    pub bonus: Option<(Name, Bonus)>,
    pub was_left: bool,
    pub is_slaughter: bool,
}

/// The first pig with the most, if it has more than `least`: its player, its place and how much.
fn first_most(players: &[Vec<Deed>], least: i32, of: impl Fn(&Deed) -> i32) -> Option<(usize, usize, i32)> {
    let mut best = None;
    let mut most = least;
    for (player, deeds) in players.iter().enumerate() {
        for (pig, deed) in deeds.iter().enumerate() {
            if of(deed) > most {
                most = of(deed);
                best = Some((player, pig, most));
            }
        }
    }
    best
}

fn bonus(players: &[Vec<Deed>]) -> Option<Bonus> {
    // The second player never gets one of the large ones: a fault of the original, which means "nobody" and asks for this number.
    const FORGOTTEN: usize = 1;
    let killer = first_most(players, 1, |deed| deed.most_killed.into()).filter(|&(player, ..)| player != FORGOTTEN);
    let brute = first_most(players, 0, |deed| deed.hurt);
    // The titles are texts of the battle.
    let give = |(player, pig, _): (usize, usize, i32), title: i32, points: i32| Some(Bonus { player, pig, title, points });
    match (killer, brute) {
        (Some(killer), _) if killer.2 > 3 => give(killer, 203, 5),
        (Some(killer), _) if killer.2 == 3 => give(killer, 204, 3),
        (_, Some(brute)) if brute.0 != FORGOTTEN && brute.2 > 350 => give(brute, 205, 3),
        (Some(killer), _) => give(killer, 206, 2),
        (None, Some(brute)) if brute.2 > 175 => give(brute, 207, 2),
        (None, Some(brute)) => give(brute, 208, 1),
        (None, None) => None,
    }
}

fn only_best(players: &[Points]) -> Option<usize> {
    let most = players.iter().map(|points| points.total).max()?;
    let mut best = players.iter().enumerate().filter(|(_, points)| points.total == most).map(|(player, _)| player);
    let first = best.next();
    if best.next().is_some() { None } else { first }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_go_round_and_come_into_the_battle() {
        let mut several = Several::seat(&AT_FIRST, PartyRules::default(), &mut Random(5)).unwrap();
        assert_eq!(several.choice(1).party, Some(Party { pigs: 3, ..Party::new(vec![false, false, true]) }));
        Rule::ALL.into_iter().for_each(|rule| several.rules.change(rule, -1));
        several.group = Group::Slaughter;
        let party = Party { by_computer: vec![false, false, true], pigs: 2, turn: 30, last_round: Some(30), score_to_win: Some(4), chooses_pig: true, health_scale: 4 };
        assert_eq!(several.choice(1).party, Some(party));
    }

    #[test]
    fn squads_of_four() {
        for seed in 0..60 {
            let mut random = Random(seed);
            let mut several = Several::seat(&[Place::Person; 4], PartyRules::default(), &mut random).unwrap();
            (0..4).for_each(|player| several.prepare(player, &mut random));
            several.squads[2].rename_pig(1, b"HAM".to_vec());
            several.change_team(2, &mut random);
            let nations: std::collections::HashSet<usize> = several.squads.iter().map(|squad| squad.nation).collect();
            assert_eq!(nations.len(), 4);
            let squad = &several.squads[2];
            assert_eq!((&squad.members[1].name, &squad.name), (&Name::Own(b"HAM".to_vec()), &Name::of_squad(squad.nation)));
            assert_eq!(squad.members.iter().map(|member| member.rank).collect::<Vec<_>>(), RANKS);
            assert_eq!(several.names(|_| b"")[3], (OWN_NAMES + 17, b"HAM".to_vec()));
        }
    }

    #[test]
    fn the_pig_of_the_day() {
        let of = |deeds: [&[(i8, i32)]; 2]| {
            let deeds: [Vec<Deed>; 2] = deeds.map(|all| all.iter().map(|&(most_killed, hurt)| Deed { most_killed, hurt, ..Deed::default() }).collect());
            bonus(&deeds).map(|bonus| (bonus.player, bonus.pig, bonus.title, bonus.points))
        };
        assert_eq!(of([&[(0, 0), (4, 9)], &[(3, 900)]]), Some((0, 1, 203, 5)));
        assert_eq!(of([&[(0, 351), (2, 9)], &[(1, 0)]]), Some((0, 0, 205, 3)));
        assert_eq!(of([&[(0, 350), (2, 9)], &[(1, 0)]]), Some((0, 1, 206, 2)));
        // The second one has done far more.
        assert_eq!(of([&[(3, 100)], &[(4, 900)]]), Some((1, 0, 207, 2)));
    }

    /// Both last pigs fell in the same turn. Nobody has won the battle, and so nobody gets the points for that, but the pig of the day makes one the best.
    #[test]
    fn a_draw_is_decided_by_the_pig_of_the_day() {
        let several = Several::seat(&AT_FIRST, PartyRules::default(), &mut Random(5)).unwrap();
        let deed = |killed: i8, killed_own, hurt| Deed { killed, killed_own, most_killed: killed.min(1), hurt };
        let deeds = [vec![deed(0, 0, 14), deed(0, 0, 14), deed(3, 1, 110), deed(1, 0, 45), deed(1, 0, 44)], vec![deed(1, 0, 56), deed(1, 0, 26), deed(2, 0, 80)], Vec::new()];
        let score = several.score_of(&deeds, &[0; 3], None, false);
        assert_eq!(score.players.iter().take(2).map(|player| player.total).collect::<Vec<_>>(), [5, 4]);
        assert_eq!((score.winner, score.best, score.bonus.map(|(_, bonus)| (bonus.player, bonus.points))), (None, Some(0), Some((0, 1))));
    }

    #[test]
    fn a_squad_comes_back_from_its_roll() {
        let mut random = Random(5);
        for nation in 0..=MAKERS {
            let mut squad = PartySquad::new(nation, &mut random);
            squad.change_rank(2, 1);
            squad.rename_pig(1, b"PIG".to_vec());
            squad.is_ready = true;
            assert_eq!(PartySquad::of_roll(&squad.roll()), Some(squad.clone()));
            let broken = |change: fn(&mut Roll)| { let mut roll = squad.roll(); change(&mut roll); PartySquad::of_roll(&roll) };
            for change in [|roll: &mut Roll| roll.nation = 7, |roll: &mut Roll| roll.pigs[0].calling = 6, |roll: &mut Roll| roll.pigs[3].number = 20, |roll: &mut Roll| { roll.pigs.pop(); },
                |roll: &mut Roll| roll.name = Some(vec![b'A'; 14]), |roll: &mut Roll| roll.pigs[0].name = Some(vec![]), |roll: &mut Roll| roll.name = Some(vec![10])] {
                assert_eq!(broken(change), None);
            }
        }
    }
}
