//! The pigs' movements (`MCAP.MAD`): a table of places without names, for each a row of poses.

use crate::model::BONES;
use crate::{Error, Reader, Result};

/// One of the pictures a movement is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    /// Where the body is, from the pig's place.
    pub place: [i32; 3],
    /// A turn for every bone, as the three numbers of the file. What they mean is settled where the bones are computed.
    pub turns: [[f32; 3]; BONES],
}

const POSE: usize = 272;

pub fn read_movements(bytes: &[u8]) -> Result<Vec<Vec<Pose>>> {
    let mut table = Reader::new(bytes);
    let mut movements = Vec::new();
    let mut table_end = 8;
    let mut next = 0;
    while table.at() < table_end {
        let entry = table.at();
        let (start, length) = (table.size()?, table.size()?);
        if movements.is_empty() {
            table_end = start;
            next = start;
        }
        if start != next || length == 0 || length % POSE != 0 || length > bytes.len() - start.min(bytes.len()) {
            return Err(Error::new(entry, format!("movement of {length} bytes at {start}")));
        }
        next = start + length;
        let poses = bytes[start..next].chunks(POSE).enumerate();
        movements.push(poses.map(|(i, b)| pose(b).map_err(|e| Error::new(start + POSE * i + e.at, e.what))).collect::<Result<_>>()?);
    }
    if table.at() != table_end || next != bytes.len() {
        return Err(table.error("table and movements do not fit together"));
    }
    Ok(movements)
}

fn pose(bytes: &[u8]) -> Result<Pose> {
    let mut r = Reader::new(bytes);
    let place = [r.i32()?, r.i32()?, r.i32()?];
    r.take(4)?; // never read by the game
    // A second place, which the game adds but no file uses.
    r.zeros(12)?;
    r.take(4)?;
    let mut turns = [[0.0; 3]; BONES];
    for turn in &mut turns {
        *turn = [r.f32()?, r.f32()?, r.f32()?];
        if r.f32()? != 1.0 || !turn.iter().all(|x| x.is_finite()) {
            return Err(r.error(format!("turn {turn:?}")));
        }
    }
    r.end()?;
    Ok(Pose { place, turns })
}
