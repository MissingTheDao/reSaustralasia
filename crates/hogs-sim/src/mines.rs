//! Pigs that smell mines: signs appear on the tiles around them while their side is at play.

use crate::ground::SIDE;
use crate::pig::{pig_mut, Pig};
use crate::world::{ThingId, Wish, World};

pub(crate) fn tile(at: i16) -> u8 {
    ((i32::from(at) + 0x4000) >> 9) as u8
}

/// The nine tiles around one, with their numbers in [`Pig::tiles_around`].
pub(crate) fn around([x, z]: [u8; 2]) -> impl Iterator<Item = (usize, [u8; 2])> {
    (0..9u8).map(move |i| {
        let (column, row) = (i / 3, i % 3);
        (usize::from(column + 3 * row), [x.wrapping_add(column).wrapping_sub(1), z.wrapping_add(row).wrapping_sub(1)])
    })
}

/// Counted from the row with the largest `z`. Beyond the edge the original reads and writes other memory; here nothing happens.
pub(crate) fn index([x, z]: [u8; 2]) -> Option<usize> {
    let side = SIDE as u8;
    (x < side && z < side).then(|| usize::from(side - 1 - z) * SIDE + usize::from(x))
}

fn smells(world: &mut World, id: ThingId) -> bool {
    let pig = pig_mut(world, id);
    !matches!(pig.state, Pig::DEAD | Pig::GONE) && pig.finds_mines()
}

fn put_back(world: &mut World, id: ThingId, middle: [u8; 2]) {
    let pictures = pig_mut(world, id).tiles_around;
    for (i, tile) in around(middle) {
        if let Some(at) = index(tile) {
            world.ground.tiles[at].picture = pictures[i];
        }
        world.wish(Wish::ShowTile { tile, picture: Some(pictures[i]) });
    }
}

/// The pigs of the side at play that smell mines, and the tiles they are on.
fn noses(world: &mut World) -> Vec<(ThingId, [u8; 2])> {
    let at_play = Some(world.stage.at_play);
    let mut noses = Vec::new();
    for id in world.pigs.clone() {
        if pig_mut(world, id).owner == at_play && smells(world, id) {
            let [x, _, z] = world.thing(id).place();
            noses.push((id, [x, z].map(tile)));
        }
    }
    noses
}

/// `on`: this pig has come to another tile, or all signs are to be seen again. Else all go.
pub fn search(world: &mut World, id: ThingId, on: bool) {
    if !on {
        for (id, middle) in noses(world) {
            put_back(world, id, middle);
        }
        return;
    }
    if smells(world, id) {
        let last = world.thing(id).last_seen.map(tile);
        put_back(world, id, last);
        let [x, _, z] = world.thing(id).place();
        for (i, tile) in around([x, z].map(tile)) {
            if let Some(at) = index(tile) {
                pig_mut(world, id).tiles_around[i] = world.ground.tiles[at].picture;
            }
        }
    }
    // Everybody's signs come back, whoever has moved.
    for (_, middle) in noses(world) {
        for (_, tile) in around(middle) {
            if index(tile).is_some_and(|at| world.ground.tiles[at].mine.is_some()) {
                world.wish(Wish::ShowTile { tile, picture: None });
            }
        }
    }
}
