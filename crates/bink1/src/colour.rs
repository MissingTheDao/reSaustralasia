//! From brightness and colours to red, green and blue, as the original puts a film on the screen.

use crate::picture::Decoder;

/// The picture on the screen, line by line. Only fields in which something has changed are drawn anew.
pub struct Surface {
    size: (usize, usize),
    pub points: Vec<[u8; 3]>,
}

const FIELD: usize = 16;

impl Surface {
    pub fn new(size: (usize, usize)) -> Surface {
        Surface { size, points: vec![[0; 3]; size.0 * size.1] }
    }

    /// Fields at the edges that are not whole are always drawn.
    pub fn draw(&mut self, film: &Decoder) {
        let (width, height) = self.size;
        for (y, line) in self.points.chunks_exact_mut(width).enumerate() {
            for (field, points) in line.chunks_mut(FIELD).enumerate() {
                let is_whole = points.len() == FIELD && y < height / FIELD * FIELD;
                if is_whole && !film.has_changed([field, y / FIELD]) {
                    continue;
                }
                for (x, point) in (field * FIELD..).zip(points) {
                    *point = colour(film.point([x, y]));
                }
            }
        }
    }
}

/// Brightness goes from 16 to 235 and colours lie around 128, as in television, but blue and red have each other's factors: so it is in
/// the original, and the films were made for it. Every part is cut off on its own.
fn colour([brightness, first, second]: [u8; 3]) -> [u8; 3] {
    const FRACTION: i32 = 1 << 15;
    const BRIGHTNESS: i32 = 38_154;
    const RED: i32 = 66_101;
    const BLUE: i32 = 52_299;
    const GREEN: [i32; 2] = [-26_639, -12_837];
    let brightness = (i32::from(brightness) - 16).max(0) * BRIGHTNESS / FRACTION;
    let part = |factor: i32, colour: u8| factor * (i32::from(colour) - 128) / FRACTION;
    let sums = [part(RED, second), part(GREEN[0], first) + part(GREEN[1], second), part(BLUE, first)];
    sums.map(|sum| (brightness + sum).clamp(0, 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_cut_off_part_by_part() {
        assert_eq!(colour([16, 128, 128]), [0; 3]);
        assert_eq!(colour([0, 129, 127]), [0, 0, 1]);
        assert_eq!(colour([255, 255, 255]), [255, 126, 255]);
        assert_eq!(colour([16, 0, 0]), [0, 154, 0]);
    }
}
