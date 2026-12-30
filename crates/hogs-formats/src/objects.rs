//! The things placed on a map (`.POG`): one record of fixed length for each.

pub use crate::object_names::Kind;
use crate::{Error, Reader, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Number in the file, from 1.
    pub number: u16,
    /// Name of the model, or for a pig of its rank.
    pub name: String,
    pub kind: Kind,
    pub place: [i16; 3],
    /// 4096 to a full turn.
    pub angle: i16,
    /// A second angle, 0 or 4095.
    pub tilt: i16,
    /// For a pig its rank and calling as a number, otherwise a number of the model.
    pub number_of_kind: u16,
    pub body: Body,
    /// 0 to 250; 255 and 0 stand for the usual one.
    pub energy: u16,
    /// Bit 0 to 3: there with one to four and more players. Bit 4: not seen used. Bit 5: there at all.
    pub players: u8,
    /// Comes down from the air. Read for pigs; for other things the game keeps the bit, too.
    pub from_the_air: bool,
    /// One bit for each of six sides.
    pub side: u8,
    pub order: Order,
    pub flags: u16,
    /// A number only a few pigs have.
    pub pig_number: u16,
}

/// The shape that hits other things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Body {
    pub size: [u16; 3],
    pub shape: u16,
}

/// What the thing has to do with the mission. The game has no scripts, all is in these numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Order {
    /// 0: none. The meaning of the others is settled in the simulation, [`Order::CODES`] are those in the files.
    pub code: u16,
    pub group: u8,
    /// Mostly the weapon or skill in a crate.
    pub argument: u8,
    pub count: u16,
    pub target: [i16; 3],
}

impl Order {
    pub const CODES: &'static [u16] = &[0, 1, 2, 4, 7, 8, 13, 14, 19, 20, 21, 22, 23];
}

pub fn read_objects(bytes: &[u8]) -> Result<Vec<Object>> {
    let mut r = Reader::new(bytes);
    let count = r.u16()?;
    if count == 0 {
        return Err(r.error("no objects"));
    }
    let objects = (1..=count).map(|number| object(&mut r, number)).collect::<Result<Vec<_>>>()?;
    // Two zeros close the file. One map has the beginning of a longer end, which the game does not read.
    match r.take(r.left())? {
        [0, 0] | [1, 0, 0xf5, 0xf0, 0x1f, 6, 1, 0xf7] => Ok(objects),
        end => Err(r.error(format!("unknown end {end:x?}"))),
    }
}

fn object(r: &mut Reader, number: u16) -> Result<Object> {
    let start = r.at();
    let name = r.name(16)?.to_ascii_uppercase();
    let kind = Kind::of(&name).ok_or_else(|| Error::new(start, format!("unknown object {name:?}")))?;
    let second_name = r.name(16)?;
    let place = [r.i16()?, r.i16()?, r.i16()?];
    let written_number = r.u16()?;
    let (tilt, angle) = (r.i16()?, r.i16()?);
    r.zeros(2)?;
    let number_of_kind = r.u16()?;
    let body = Body { size: [r.u16()?, r.u16()?, r.u16()?], shape: r.u16()? };
    let energy = r.u16()?;
    let (seen, side) = (r.u8()?, r.u8()?);
    let mut order = Order { code: r.u16()?, group: r.u8()?, argument: r.u8()?, count: r.u16()?, target: [0; 3] };
    r.zeros(16)?;
    order.target = [r.i16()?, r.i16()?, r.i16()?];
    let (flags, pig_number) = (r.u16()?, r.u16()?);
    r.zeros(2)?;
    let object = Object { number, name, kind, place, angle, tilt, number_of_kind, body, energy, players: seen & 0x3f,
        from_the_air: seen & 0x40 != 0, side, order, flags, pig_number };
    let known = second_name == "NULL" && written_number == number && matches!(tilt, 0 | 4095) && (0..4096).contains(&angle)
        && body.shape <= 1 && energy <= 255 && seen & 0x80 == 0 && side.count_ones() == 1 && side <= 32
        && Order::CODES.contains(&order.code) && order.count <= 255 && flags & !0x75 == 0 && pig_number <= 30;
    if known { Ok(object) } else { Err(Error::new(start, format!("unknown value in {object:?}, number {written_number}"))) }
}
