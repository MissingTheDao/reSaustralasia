//! What a random map is made from (`.GEN`), written by hand as text.

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomMap {
    pub texture_count: u32,
    /// The first texture with a mine in it.
    pub mine_textures: u32,
    /// The grounds from low to high.
    pub grounds: Vec<Terrain>,
    /// The lava map announces five and lists three. The game counts on into the list of the large ones, so do we:
    /// there a tank may stand where a bush was meant.
    pub small_objects: Vec<String>,
    pub large_objects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Terrain {
    /// The kind of ground, as in a tile.
    pub kind: u8,
    /// With how many of the grounds below it has textures that join. The two lowest say nothing.
    pub joins: Option<u32>,
    pub interior: Option<Interior>,
}

/// How spots of other textures are strewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interior {
    pub tries: u32,
    pub target: u32,
    /// Out of a hundred.
    pub spread: u32,
    pub wiggly: u32,
}

/// The game looks for words. This reader goes line by line and knows every line there is.
pub fn read_random_map(bytes: &[u8]) -> Result<RandomMap> {
    let text = std::str::from_utf8(bytes).map_err(|e| Error::new(e.valid_up_to(), "not text"))?;
    let mut map = RandomMap { texture_count: 0, mine_textures: 0, grounds: Vec::new(), small_objects: Vec::new(), large_objects: Vec::new() };
    let mut joins = Vec::new();
    let mut interiors = Vec::new();
    let mut announced = [0; 3];
    let mut part = "";
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('*')) {
        let wrong = || Error::new(line.as_ptr() as usize - text.as_ptr() as usize, format!("unknown line {line:?}"));
        let words: Vec<&str> = line.split([' ', '\t', ',']).filter(|w| !w.is_empty()).collect();
        let value = |i: usize| words.get(i).and_then(|w| w.parse::<u32>().ok()).ok_or_else(wrong);
        if let Some(entry) = line.strip_prefix('+') {
            if part == "SMALL" || part == "LARGE" {
                let name = entry.strip_suffix('/').ok_or_else(wrong)?.to_string();
                if part == "SMALL" { map.small_objects.push(name) } else { map.large_objects.push(name) }
                continue;
            }
            let (number, rest) = entry.split_once(':').ok_or_else(wrong)?;
            let number: usize = number.parse().map_err(|_| wrong())?;
            match (part, words.len()) {
                ("TEXTURES:", 2) if rest.starts_with("JOINS ") => joins.push((number, value(1)?)),
                ("TEXTINFO:", 2) if number == map.grounds.len() => {
                    let kind = rest.split(' ').next().and_then(|w| w.parse().ok()).ok_or_else(wrong)?;
                    map.grounds.push(Terrain { kind, ..Terrain::default() });
                }
                ("INTERIOR", _) if rest.starts_with("TRIES ") => {
                    let after = |word: &str| words.iter().position(|w| *w == word).ok_or_else(wrong).and_then(|i| value(i + 1));
                    interiors.push((number, Interior { tries: value(1)?, target: after("TARGET")?, spread: after("SPREAD")?, wiggly: after("WIGGLY")? }));
                }
                _ => return Err(wrong()),
            }
            continue;
        }
        match words[0] {
            "TOTAL" if part == "TEXTURES:" => map.texture_count = value(1)?,
            "MINE_TEXTURES" if part == "TEXTURES:" => map.mine_textures = value(1)?,
            "FEATURES" if value(1)? == 0 => {}
            "INTERIOR" => (part, announced[0]) = ("INTERIOR", value(1)?),
            "SMALL" => (part, announced[1]) = ("SMALL", value(1)?),
            "LARGE" => (part, announced[2]) = ("LARGE", value(1)?),
            "TEXTURES:" | "TEXTINFO:" | "OBJECTS:" | "END:" => part = words[0],
            _ => return Err(wrong()),
        }
    }
    let missing_small = (announced[1] as usize).saturating_sub(map.small_objects.len());
    map.small_objects.extend(map.large_objects.iter().take(missing_small).cloned());
    let found = [interiors.len(), map.small_objects.len(), map.large_objects.len()];
    if part != "END:" || map.texture_count == 0 || map.mine_textures == 0 || found.map(|n| n as u32) != announced {
        return Err(Error::new(bytes.len(), format!("not complete: {map:?}, announced {announced:?}, found {found:?}")));
    }
    let missing = || Error::new(bytes.len(), "a line for a ground that is not listed");
    for (i, count) in joins {
        map.grounds.get_mut(i).ok_or_else(missing)?.joins = Some(count);
    }
    for (i, interior) in interiors {
        map.grounds.get_mut(i).ok_or_else(missing)?.interior = Some(interior);
    }
    Ok(map)
}
