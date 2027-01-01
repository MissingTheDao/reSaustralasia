//! Plays the person's side of a battle without a person. The game's own computer player thinks on a copy of the battle, and only the keys it would press for
//! that side go into the battle, as if somebody held them. It is a weak player, so each turn is tried out in several ways on copies, up to the person's next
//! turn, and the best one is taken. The enemy is the shipped one, and nobody's health or weapons are touched.

use std::sync::atomic::{AtomicUsize, Ordering};

use hogs_sim::angles::{distance, heading_and_rise};
use hogs_sim::computer::{deeds, is_lobbed, Computer, Plan, Trial};
use hogs_sim::computer_aim::{ammunition_of, damage_of};
use hogs_sim::game::Shell;
use hogs_sim::paths::Ways;
use hogs_sim::pickup::Sort;
use hogs_sim::scenery::undisguise;
use hogs_sim::stage::{keys, Outcome, State};
use hogs_sim::thing::Kind;
use hogs_sim::trial::try_shot;
use hogs_sim::war::steps;
use hogs_sim::world::{ThingId, World};

/// How the battle goes on by one step while the person's side holds something. The number is how many steps ago somebody began to speak, for whoever has to end
/// that line; it is counted on by whoever takes the step.
pub type Step<'a> = &'a (dyn Fn(&mut World, Held, &mut u32) -> Outcome + Sync);

/// What the person's side holds.
#[derive(Default, Clone, Copy)]
pub struct Held(pub u32, pub u32);

impl Shell for Held {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        (self.0, self.1)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

pub const PERSON: usize = 0;

/// The game's computer player walks past whoever is disguised as a crate or a bush. A person who has seen which one it is strikes at it, so on the copies nobody is.
fn unmask(copy: &mut World, side: usize) {
    let battle = (copy.stage.clone(), copy.battle);
    for id in copy.order.clone() {
        if copy.exists(id) && matches!(&copy.thing(id).kind, Kind::Pig(pig) if pig.is_disguised && pig.owner != Some(side)) { undisguise(copy, id) }
    }
    // The turn does not wait for it.
    (copy.stage, copy.battle) = battle;
}

/// What the computer would press in the place of `side`, and what it remembers of its thoughts.
pub fn advice(go: Step, world: &World, side: usize, mut spoken: u32, memory: &mut Computer, walks: bool) -> Held {
    let mut ghost = world.clone();
    unmask(&mut ghost, side);
    ghost.computers.walk = walks;
    let seat = &mut ghost.stage.players[side];
    (seat.by_computer, seat.computer) = (true, Some(Box::new(std::mem::take(memory))));
    ghost.battle.player.by_computer |= ghost.stage.at_play == side;
    for id in ghost.order.clone() {
        if let Kind::Pig(pig) = &mut ghost.thing_mut(id).kind {
            pig.by_computer |= pig.owner == Some(side);
        }
    }
    let is_mine = ghost.stage.at_play == side;
    go(&mut ghost, Held::default(), &mut spoken);
    *memory = *ghost.stage.players[side].computer.take().expect("it was put there");
    if is_mine { Held(ghost.stage.keys.now, ghost.stage.stick) } else { Held::default() }
}

/// A way to play a turn: so many steps with the search for ways, and then a new thought without it.
#[derive(Debug, Clone, Copy)]
pub struct Way {
    walks_for: u32,
    is_perfect: bool,
    waits: u32,
    /// Instead of that search: straight on to the nearest enemy, or so far to the side of it.
    beside: Option<i32>,
    /// Or along the route to one of the enemies, counted from the nearest.
    to: Option<usize>,
    /// Or to one of the crates, counted from the nearest, and then a new thought.
    crate_at: Option<usize>,
    /// Then not a thought of the computer player, but the best shot that hits from there, or the next best ones.
    shot: Option<usize>,
}

/// Straight on, and a jump where it does not go on.
fn march(world: &World, beside: i32, stood: &mut (u32, [i16; 3])) -> Held {
    let Some(pig) = world.stage.players[PERSON].pig else { return Held::default() };
    let from = world.thing(pig).place();
    let far = |to: [i16; 3]| distance([from[0], 0, from[2]], [to[0], 0, to[2]]);
    let enemies = world.order.iter().filter(|&&id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.owner.is_some_and(|owner| owner != PERSON)) && world.thing(id).health > 0);
    let Some(to) = enemies.map(|&id| world.thing(id).place()).min_by_key(|&to| far(to)) else { return Held::default() };
    *stood = if distance(stood.1, from) < 4 { (stood.0 + 1, stood.1) } else { (0, from) };
    steer(world, pig, from, to, beside, stood.0 > 10)
}

/// How far it is from every tile to an enemy, along what a pig can walk.
struct Route {
    far: Vec<f64>,
}

/// The tiles of the map that can be entered, as the game's own search counts them.
const FIRST: i32 = 7;
const SIDE: i32 = 50;

fn tile_of(place: [i16; 3]) -> usize {
    let [x, z] = [place[0], place[2]].map(|v| (((i32::from(v) + 0x4000) >> 9) - FIRST).clamp(0, SIDE - 1));
    (x + z * SIDE) as usize
}

fn middle(tile: usize) -> [i16; 3] {
    let tile = tile as i32;
    let [x, z] = [tile % SIDE, tile / SIDE].map(|v| ((v + FIRST) * 0x200 + 0x100 - 0x4000) as i16);
    [x, 0, z]
}

fn around(tile: usize) -> impl Iterator<Item = (usize, f64)> {
    let [x, z] = [tile as i32 % SIDE, tile as i32 / SIDE];
    let steps = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))).filter(|&step| step != (0, 0));
    steps.filter(move |(dx, dz)| (0..SIDE).contains(&(x + dx)) && (0..SIDE).contains(&(z + dz))).map(move |(dx, dz)| (((x + dx) + (z + dz) * SIDE) as usize, if dx != 0 && dz != 0 { 1.5 } else { 1.0 }))
}

impl Route {
    /// Closed tiles are not forbidden but dear, so that there is always a way, and steep ones the more so the steeper they are.
    fn to(world: &World, cells: &[u16], enemy: [i16; 3]) -> Route {
        const CLOSED: u16 = 0xff;
        const WATER: u16 = 0x40;
        const MINE: u16 = 0x10;
        const RAMP: u16 = 0x8000;
        let height: Vec<f64> = (0..cells.len()).map(|tile| { let [x, _, z] = middle(tile); f64::from(world.ground.height(x, z)) }).collect();
        let cost = |tile: usize| match cells[tile] {
            cell if cell & RAMP != 0 || cell & CLOSED == 0 => 0.0,
            cell if cell & (WATER | MINE) != 0 => 60.0,
            _ => 12.0,
        };
        let mut far = vec![f64::INFINITY; cells.len()];
        let mut open = std::collections::BTreeSet::new();
        far[tile_of(enemy)] = 0.0;
        open.insert((0, tile_of(enemy)));
        while let Some((_, tile)) = open.pop_first() {
            for (next, length) in around(tile) {
                // Walked from there to here: steep ways up do not go on, and falls hurt.
                let up = (height[tile] - height[next]) / 512.0 / length;
                let whole = far[tile] + length + cost(next) + if up > 0.8 { up * 12.0 } else if up < -0.9 { up * -15.0 } else { 0.0 };
                if whole < far[next] {
                    far[next] = whole;
                    open.insert(((whole * 1000.0) as u64, next));
                }
            }
        }
        Route { far }
    }

    /// The next step on it, and a jump or a step aside where it does not go on.
    fn follow(&self, world: &World, stood: &mut (u32, [i16; 3])) -> Held {
        let Some(pig) = world.stage.players[PERSON].pig else { return Held::default() };
        let from = world.thing(pig).place();
        *stood = if distance(stood.1, from) < 40 { (stood.0 + 1, stood.1) } else { (0, from) };
        let mut tile = tile_of(from);
        for _ in 0..2 {
            tile = around(tile).map(|(next, _)| next).min_by(|&a, &b| self.far[a].total_cmp(&self.far[b])).filter(|&next| self.far[next] < self.far[tile]).unwrap_or(tile);
        }
        // Whoever has stood for long turns away for a moment.
        let aside = if stood.0 % 160 > 110 { if stood.0 % 320 > 160 { 0x300 } else { -0x300 } } else { 0 };
        steer(world, pig, from, middle(tile), aside, stood.0 % 40 > 25)
    }
}

/// Turns to a place and walks there.
fn steer(world: &World, pig: ThingId, from: [i16; 3], to: [i16; 3], aside: i32, jumps: bool) -> Held {
    const ROUND: i32 = 0x1000;
    let heading = heading_and_rise([from[0], 0, from[2]], [to[0], 0, to[2]])[0] + aside;
    let off = (world.thing(pig).angles()[1] - heading + ROUND / 2).rem_euclid(ROUND) - ROUND / 2;
    if off.abs() > 0x80 {
        return Held(0, if off < 0 { 0x80 } else { 0x7f });
    }
    Held(if jumps { keys::JUMP } else { 0 }, 0x8100 | off as u32 & 0xff)
}

/// The places of a side's living pigs.
fn places(world: &World, mine: bool) -> Vec<[i16; 3]> {
    world.order.iter().filter(|&&id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.owner.is_some() && (pig.owner == Some(PERSON)) == mine) && world.thing(id).health > 0).map(|&id| world.thing(id).place()).collect()
}

/// The routes to all enemies.
fn routes(world: &World) -> Vec<Route> {
    let Some(me) = world.stage.players[PERSON].pig.filter(|&pig| world.exists(pig)) else { return Vec::new() };
    let mut ways = Ways::default();
    ways.survey(world, me);
    places(world, false).into_iter().map(|enemy| Route::to(world, &ways.cells, enemy)).collect()
}

/// The routes to all crates that lie there.
fn crates(world: &World) -> Vec<Route> {
    let Some(me) = world.stage.players[PERSON].pig.filter(|&pig| world.exists(pig)) else { return Vec::new() };
    let mut ways = Ways::default();
    ways.survey(world, me);
    let crates = world.order.iter().map(|&id| world.thing(id)).filter(|thing| matches!(&thing.kind, Kind::Pickup(pickup) if matches!(pickup.sort, Sort::Weapons | Sort::MoreWeapons | Sort::Health)));
    crates.map(|thing| Route::to(world, &ways.cells, thing.place())).collect()
}

/// Every weapon in the bag at every enemy: which shots hit from where the pig stands, the most harmful first. The game's own trial shots tell it. Its computer player has them, too, but
/// leaves many out before it tries, by points for what is near and easy.
fn shots(world: &World, pig: ThingId) -> Vec<(i32, ThingId)> {
    /// Nearer than this a lobbed weapon hurts the one that throws it.
    const TOO_NEAR: i32 = 0xa00;
    /// Guns that belong to vehicles and buildings.
    const MOUNTED: std::ops::RangeInclusive<i32> = 0x27..=0x31;
    let Kind::Pig(me) = &world.thing(pig).kind else { return Vec::new() };
    let is_shot = |weapon: i32| ((6..=0x12).contains(&weapon) || is_lobbed(weapon)) && !MOUNTED.contains(&weapon);
    let weapons: Vec<i32> = me.load.0.iter().filter(|item| item.usable && item.count != 0 && is_shot(item.weapon)).map(|item| item.weapon).collect();
    let enemies: Vec<ThingId> = world.order.iter().copied().filter(|&id| world.thing(id).health > 0 && matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.owner.is_some_and(|owner| owner != PERSON))).collect();
    // The trials leave small traces in the battle.
    let mut copy = world.clone();
    unmask(&mut copy, PERSON);
    let from = world.thing(pig).place();
    let mut found = Vec::new();
    for &enemy in &enemies {
        let (to, health) = (world.thing(enemy).place(), world.thing(enemy).health);
        for &weapon in weapons.iter().filter(|&&weapon| !is_lobbed(weapon) || distance(from, to) > TOO_NEAR) {
            if try_shot(&mut copy, Trial { ammunition: ammunition_of(weapon), from, to }).hits {
                let damage = damage_of(weapon);
                found.push((damage.min(health) + if damage >= health { 40 * 128 } else { 0 }, weapon, enemy));
            }
        }
    }
    found.sort_by_key(|&(worth, weapon, enemy)| (-worth, weapon, enemy.0));
    found.into_iter().map(|(_, weapon, enemy)| (weapon, enemy)).collect()
}

/// The computer player's thoughts when it has made up its mind for this one shot.
fn decided(world: &World, pig: ThingId, (weapon, enemy): (i32, ThingId)) -> Computer {
    let mut mind = Computer { is_perfect: true, has_plan: true, is_awake: true, has_walked: true, current: Some(0), count: 1, enemy: Some(enemy), enemy_place: world.thing(enemy).place(), turn_since: Some(world.battle.clock - 1000), ..Computer::default() };
    mind.plans[0] = Plan { deed: deeds::SHOOT, pig: Some(pig), target: Some(enemy), weapon, is_set: true, score: 10_000, ..Plan::NONE };
    mind
}

/// How a turn went that was tried out.
pub struct Tried {
    pub way: Way,
    pub keys: Vec<Held>,
    pub score: f64,
    pub end: Option<State>,
    /// The random number it ends with: whoever comes to another one has not played what was tried out.
    pub random: u32,
}

/// Health of a side, its living pigs, and how far its next enemy is.
pub fn strength(world: &World, side: usize) -> (f64, f64) {
    let pigs = world.order.iter().filter_map(|&id| match &world.thing(id).kind {
        Kind::Pig(pig) if pig.owner == Some(side) && world.thing(id).health > 0 => Some(f64::from(world.thing(id).health) / 128.0),
        _ => None,
    });
    pigs.fold((0.0, 0.0), |(health, count), its| (health + its, count + 1.0))
}

/// How far my pigs have to walk to the next enemy, in tiles, on the average.
fn nearest(world: &World, routes: &[Route]) -> f64 {
    let mine = places(world, true);
    let sum: f64 = mine.iter().map(|&place| routes.iter().map(|route| route.far[tile_of(place)]).fold(500.0, f64::min)).sum();
    sum / mine.len().max(1) as f64
}

/// Plays from the beginning of a turn to the beginning of the person's next one.
fn try_out(go: Step, from: &World, mut spoken: u32, [routes, crates]: [&[Route]; 2], eager: f64, way: Way) -> Tried {
    const LONGEST: u32 = 12_000;
    let mut world = from.clone();
    let turn = world.battle.turn;
    let new = || Computer { is_perfect: way.is_perfect, ..Computer::default() };
    let (mut memory, mut keys, mut end) = (new(), Vec::new(), None);
    let (mut in_turn, mut stood) = (0, (0, [0; 3]));
    // The enemies by how far the pig of this turn has to them. Which one that is, is known when the turn has begun.
    let mut route = None;
    while keys.len() < LONGEST as usize {
        let is_mine = world.stage.at_play == PERSON;
        if world.battle.turn != turn && is_mine {
            break;
        }
        let mut held = Held::default();
        if is_mine && world.stage.state == State::Normal {
            in_turn += 1;
        }
        if is_mine && in_turn >= way.waits {
            if in_turn == way.waits + way.walks_for {
                let pig = world.stage.players[PERSON].pig;
                let shot = way.shot.zip(pig).and_then(|(number, pig)| shots(&world, pig).get(number).map(|&shot| decided(&world, pig, shot)));
                memory = shot.unwrap_or_else(new);
            }
            let walks = in_turn < way.waits + way.walks_for;
            if let (Some(to), None, Some(pig)) = (way.to.or(way.crate_at), route, world.stage.players[PERSON].pig) {
                let tile = tile_of(world.thing(pig).place());
                let mut order: Vec<&Route> = if way.crate_at.is_some() { crates } else { routes }.iter().collect();
                order.sort_by(|a, b| a.far[tile].total_cmp(&b.far[tile]));
                route = order.get(to).or(order.last()).copied();
            }
            held = match (way.beside, route) {
                (Some(beside), _) if walks => march(&world, beside, &mut stood),
                (None, Some(route)) if walks => route.follow(&world, &mut stood),
                _ => advice(go, &world, PERSON, spoken, &mut memory, walks),
            };
        }
        // What a person answers by hand and the computer does not: go on.
        let asks = matches!(world.stage.state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
        if asks && keys.len() % 12 < 6 {
            held.0 |= keys::ACTION;
        }
        keys.push(held);
        if let Outcome::Ends(state) = go(&mut world, held, &mut spoken) {
            end = Some(state);
            break;
        }
    }
    let gain = |side: usize| {
        let ((health, pigs), (left, alive)) = (strength(from, side), strength(&world, side));
        (health - left) + 40.0 * (pigs - alive)
    };
    // What the pigs carry is worth something, too: a crate is not opened for nothing.
    let carried = |world: &World| -> f64 {
        let loads = world.order.iter().filter_map(|&id| match &world.thing(id).kind { Kind::Pig(pig) if pig.owner == Some(PERSON) && world.thing(id).health > 0 => Some(pig.load.0.len()), _ => None });
        loads.sum::<usize>() as f64
    };
    let mut score = 6.0 * (carried(&world) - carried(from)).max(0.0) + gain(1) - gain(0) - (nearest(&world, routes) - nearest(from, routes)) * eager;
    if end.is_some() {
        score += if world.stage.winners[PERSON] { 1000.0 } else { -1000.0 };
    }
    Tried { way, keys, score, end, random: world.random.0 }
}

/// The ranks a squad can have before a mission: two points for each one won before, one for the victory and one because all came home, and none for medals.
/// They are spent by the game's own prices, the cheapest step first.
pub fn ranks(place: usize) -> [i32; 5] {
    /// Heavy weapons, engineer, spy, medic, heavy weapons: as different as five can be.
    const CALLINGS: [i32; 5] = [1, 5, 8, 11, 1];
    let (mut ranks, mut points) = ([0; 5], 2 * (place as i16 - 1));
    loop {
        let next = ranks.iter().enumerate().filter_map(|(i, &rank)| {
            let steps = steps(rank);
            let step = if rank == 0 { steps.iter().find(|step| step.to == CALLINGS[i]) } else { steps.first() }?;
            Some((step.price, i, step.to))
        }).min();
        let Some((price, i, to)) = next.filter(|next| next.0 <= points) else { return ranks };
        points -= price;
        ranks[i] = to;
    }
}

/// What the player remembers from turn to turn.
#[derive(Default)]
pub struct Player {
    enemies: (f64, f64),
    /// So many turns of its own have passed without any harm to the enemy.
    idle: u32,
}

/// `idle`: somewhat other ways each time, so that not the same thing is tried again and again.
fn ways(idle: u32) -> Vec<Way> {
    let mut ways = Vec::new();
    for walks_for in [0, 400, 1300] {
        ways.extend([(true, idle % 5), (false, idle % 3), (true, 7 + idle % 11)].map(|(is_perfect, waits)| Way { walks_for, is_perfect, waits, beside: None, to: None, crate_at: None, shot: None }));
    }
    for to in 0..3 {
        ways.extend([150, 400, 800, 1300, 1800].map(|walks_for| Way { walks_for, is_perfect: true, waits: 0, beside: None, to: Some(to), crate_at: None, shot: None }));
    }
    // The first step of the turn has to be over before it decides.
    ways.extend((0..6).map(|shot| Way { walks_for: 0, is_perfect: true, waits: 1, beside: None, to: None, crate_at: None, shot: Some(shot) }));
    for to in 0..3 {
        ways.extend([150, 400, 800, 1300].map(|walks_for| Way { walks_for, is_perfect: true, waits: 0, beside: None, to: Some(to), crate_at: None, shot: Some(0) }));
    }
    for crate_at in 0..3 {
        ways.extend([500, 1100, 1800].map(|walks_for| Way { walks_for, is_perfect: true, waits: 0, beside: None, to: None, crate_at: Some(crate_at), shot: None }));
    }
    for beside in [0, 0x2ab, -0x2ab, 0x555, -0x555] {
        ways.extend([200, 900].map(|walks_for| Way { walks_for, is_perfect: true, waits: 0, beside: Some(beside), to: None, crate_at: None, shot: None }));
    }
    ways
}

impl Player {
    /// The best of all ways from here to the person's next turn.
    pub fn best_turn(&mut self, go: Step, from: &World, spoken: u32, threads: usize) -> Tried {
        let enemies = strength(from, 1);
        self.idle = if enemies == self.enemies { self.idle + 1 } else { 0 };
        self.enemies = enemies;
        let eager = 0.5 + 0.4 * f64::from(self.idle.min(12));
        let (ways, routes, crates, next) = (ways(self.idle), routes(from), crates(from), AtomicUsize::new(0));
        let tried = std::thread::scope(|scope| {
            let work = || std::iter::from_fn(|| ways.get(next.fetch_add(1, Ordering::Relaxed))).map(|&way| try_out(go, from, spoken, [&routes, &crates], eager, way)).collect::<Vec<_>>();
            let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect::<Vec<_>>()
        });
        if std::env::var_os("ROUTES").is_some() {
            for (route, enemy) in routes.iter().zip(places(from, false)) {
                println!("    enemy at {enemy:?} on the ground {}: my pigs have {:?} tiles", from.ground.height(enemy[0], enemy[2]), places(from, true).iter().map(|&me| (me, route.far[tile_of(me)] as i32)).collect::<Vec<_>>());
            }
            for thing in from.order.iter().map(|&id| from.thing(id)) {
            let far = |route: &Route| route.far[tile_of(thing.place())] as i32;
            match &thing.kind {
                Kind::Vehicle(vehicle) => println!("    vehicle of sort {} at {:?}, from it to the enemies {:?}", vehicle.sort, thing.place(), routes.iter().map(far).collect::<Vec<_>>()),
                Kind::Building(building) => println!("    building of sort {} at {:?}", building.sort, thing.place()),
                Kind::Pickup(pickup) => println!("    crate {:?} at {:?}", pickup.sort, thing.place()),
                _ => {}
            }
        }
        for id in from.order.iter().filter(|&&id| from.thing(id).health > 0) {
                if let Kind::Pig(pig) = &from.thing(*id).kind {
                    println!("    pig of {:?}: weapons {:?}, state {}, inside {:?}, health {}", pig.owner, pig.load.0.iter().map(|item| (item.weapon, item.count)).collect::<Vec<_>>(), pig.state, pig.inside.map(|shell| format!("{:?}", from.thing(shell).kind).chars().take(60).collect::<String>()), from.thing(*id).health / 128);
                }
            }
            let mut all: Vec<_> = tried.iter().map(|tried| (tried.score as i32, tried.keys.len(), tried.way)).collect();
            all.sort_by_key(|its| -its.0);
            println!("    {:?}", all.iter().map(|(score, steps, way)| format!("{score} {steps} walks {} beside {:?} to {:?}", way.walks_for, way.beside, way.to)).collect::<Vec<_>>());
        }
        // Of equal ones always the same, whichever thread was faster.
        tried.into_iter().max_by(|a, b| a.score.total_cmp(&b.score).then_with(|| format!("{:?}", b.way).cmp(&format!("{:?}", a.way)))).expect("there are ways")
    }
}
