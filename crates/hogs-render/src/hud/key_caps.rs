//! Keys of the keyboard that are painted into the pages after a battle: a bright frame with the name in it, on a plate at the lower edge. For
//! whoever has a pad in the hands they are painted over.

use super::art::Image;

/// Where a key is: left, top, right and bottom, with its frame.
pub type Cap = [usize; 4];

/// The keys in a picture, from left to right. Only the frame of a key is bright for so long in one row.
pub fn caps(image: &Image) -> Vec<Cap> {
    const LONG: usize = 35;
    const BRIGHT: u8 = 140;
    /// The rounded corners of the frame begin a little further out than its lines.
    const CORNER: usize = 3;
    /// Keys are on the lowest boards only.
    const LOWEST: usize = 60;
    let [width, height] = image.size;
    let mut caps: Vec<Cap> = Vec::new();
    for y in height.saturating_sub(LOWEST)..height {
        let row = &image.pixels[y * width..][..width];
        let mut x = 0;
        while x < width {
            let long = row[x..].iter().take_while(|pixel| pixel[..3].iter().all(|&part| part > BRIGHT)).count();
            if long >= LONG {
                let [left, right] = [x.saturating_sub(CORNER), (x + long + CORNER).min(width)];
                match caps.iter_mut().find(|cap| cap[0] < right && left < cap[2]) {
                    Some(cap) => *cap = [cap[0].min(left), cap[1], cap[2].max(right), (y + 2).min(height)],
                    None => caps.push([left, y - 1, right, y + 2]),
                }
            }
            x += long.max(1);
        }
    }
    caps.sort();
    caps
}

/// The picture with the plate where the keys were. Along a row a plate has one colour.
pub fn without(image: &Image, caps: &[Cap]) -> Image {
    /// So far beside a key there is only the plate: the word for what it does stands further away.
    const BESIDE: usize = 3;
    let width = image.size[0];
    let mut out = image.clone();
    for &[left, top, right, bottom] in caps {
        for y in top..bottom {
            let plate = image.pixels[y * width + (right + BESIDE).min(width - 1)];
            out.pixels[y * width + left..y * width + right].fill(plate);
        }
    }
    out
}

/// Takes a key and the words behind it from their plate.
pub fn empty_plate(image: &mut Image, [left, top, right, bottom]: Cap) {
    /// See [`without`].
    const BESIDE: usize = 3;
    /// Colours of a plate that differ by no more are the same.
    const ALIKE: u8 = 8;
    let width = image.size[0];
    // Words can stand a little higher and lower than the key.
    for y in top.saturating_sub(2)..(bottom + 2).min(image.size[1]) {
        let row = &mut image.pixels[y * width..][..width];
        let plate = row[(right + BESIDE).min(width - 1)];
        let is_plate = |pixel: &[u8; 4]| pixel.iter().zip(plate).all(|(a, b)| a.abs_diff(b) <= ALIKE);
        if let Some(last) = row.iter().rposition(is_plate).filter(|&last| last > right) {
            row[left..=last].fill(plate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_gets_empty() {
        const PLATE: [u8; 4] = [40, 60, 90, 255];
        const WHITE: [u8; 4] = [255; 4];
        const FRAME: [u8; 4] = [150, 90, 10, 255];
        let row: Vec<[u8; 4]> = (0..100).map(|x| match x { 0..10 | 90.. => FRAME, 20..50 | 60..80 => WHITE, _ => PLATE }).collect();
        let mut image = Image { size: [100, 20], pixels: row.repeat(20) };
        empty_plate(&mut image, [20, 5, 50, 15]);
        let clean = |y: usize| (0..100).all(|x| image.pixels[y * 100 + x] == if (10..90).contains(&x) { PLATE } else { FRAME });
        assert!(clean(5) && clean(14) && clean(3) && !clean(1));
    }

    #[test]
    fn a_key_is_found_and_goes() {
        const PLATE: [u8; 4] = [40, 60, 90, 255];
        let mut image = Image { size: [120, 60], pixels: vec![PLATE; 120 * 60] };
        let is_frame = |x: usize, y: usize| (10..=60).contains(&x) && (20..=40).contains(&y) && (x == 10 || x == 60 || y == 20 || y == 40);
        // The word beside it is bright, too, but not for long.
        let is_word = |x: usize, y: usize| y == 30 && (75..100).contains(&x);
        for i in (0..120 * 60).filter(|i| is_frame(i % 120, i / 120) || is_word(i % 120, i / 120)) {
            image.pixels[i] = [220, 220, 220, 255];
        }
        let found = caps(&image);
        assert_eq!(found, [[7, 19, 64, 42]]);
        let made = without(&image, &found);
        assert_eq!(made.pixels.iter().filter(|&&pixel| pixel != PLATE).count(), 25, "only the word is left");
    }
}
