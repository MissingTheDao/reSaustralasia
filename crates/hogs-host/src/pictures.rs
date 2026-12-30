//! The game's large pictures: title, briefings.

use hogs_formats::bitmap::{Bitmap, Pixels};
use hogs_formats::Files;
use hogs_render::hud::art::redrawn_page;

/// Red, green and blue, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub size: (usize, usize),
    pub pixels: Vec<[u8; 3]>,
}

impl Picture {
    pub fn read(files: &dyn Files, name: &str) -> Result<Picture, String> {
        let Bitmap { width, height, pixels } = Bitmap::read(&files.read(name)?).map_err(|e| format!("{name}: {e}"))?;
        let pixels = match pixels {
            Pixels::Direct(pixels) => pixels,
            Pixels::Indexed { indices, colours } => indices.iter().map(|&i| colours.get(usize::from(i)).copied().unwrap_or_default()).collect(),
        };
        Ok(Picture { size: (width, height), pixels })
    }

    /// Drawn anew with clean edges, larger. `has_grain`: it is a photo, or painted like one, and keeps most of what it is made of.
    pub fn redrawn(&self, has_grain: bool) -> Picture {
        let ([width, height], pixels) = redrawn_page([self.size.0, self.size.1], &self.pixels, has_grain);
        Picture { size: (width, height), pixels }
    }

    /// Who has published it, between the first films.
    pub fn publisher(files: &dyn Files) -> Result<Picture, String> {
        Picture::read(files, "language/tims/title/bruno1.bmp")
    }

    /// While a battle of several is made ready.
    pub fn several(files: &dyn Files) -> Result<Picture, String> {
        Picture::read(files, "language/tims/loadmult.bmp")
    }

    /// What is told before a mission, by its place in the campaign. Before the first one hangs a picture of the enemy.
    pub fn briefing(files: &dyn Files, number: usize, enemy: i32) -> Result<Picture, String> {
        const FOLDER: &str = "language/tims/briefing";
        const ENEMY_AT: (usize, usize) = (0x156, 0xbe);
        let mut page = Picture::read(files, &format!("{FOLDER}/level{number}.bmp"))?;
        if number == 1 {
            page.lay_on(&Picture::read(files, &format!("{FOLDER}/level1n{enemy}.bmp"))?, ENEMY_AT);
        }
        Ok(page)
    }

    /// Where the other one is white nothing changes.
    fn darken_by(&mut self, other: &Picture, place: (usize, usize)) {
        self.mix(other, place, |below, above| std::array::from_fn(|i| (u16::from(below[i]) * u16::from(above[i]) / 255) as u8));
    }

    /// Lays another picture on this one. What sticks out is cut off.
    fn lay_on(&mut self, other: &Picture, place: (usize, usize)) {
        self.mix(other, place, |_, above| above);
    }

    fn mix(&mut self, other: &Picture, (left, top): (usize, usize), mix: impl Fn([u8; 3], [u8; 3]) -> [u8; 3]) {
        let width = other.size.0.min(self.size.0.saturating_sub(left));
        for row in 0..other.size.1.min(self.size.1.saturating_sub(top)) {
            let (to, from) = ((top + row) * self.size.0 + left, row * other.size.0);
            for (below, &above) in self.pixels[to..to + width].iter_mut().zip(&other.pixels[from..from + width]) {
                *below = mix(*below, above);
            }
        }
    }
}

/// The first page: a picture with three words that ask for a key and ride on a wave.
pub struct Title {
    page: Picture,
    words: [Picture; 3],
    /// Where the word in the middle begins.
    middle: usize,
    /// Its pictures are so many times as large as the shipped ones.
    times: usize,
}

impl Title {
    pub fn load(files: &dyn Files) -> Result<Title, String> {
        let read = |name: &str| Picture::read(files, &format!("language/tims/title/{name}.bmp"));
        let [press, any, key] = ["press", "any", "key"].map(read);
        // In the German game the pig stands in the middle, and the words beside its tank. The word in the middle is an empty one there.
        const GERMAN: usize = 0x201;
        const OTHERS: usize = 0x143;
        let words = [press?, any?, key?];
        let has_two = words[1].size.0 < 8;
        Ok(Title { page: read("title")?, words, middle: if has_two { GERMAN } else { OTHERS }, times: 1 })
    }

    /// Drawn anew with clean edges.
    pub fn redrawn(self) -> Title {
        let page = self.page.redrawn(false);
        let times = page.size.0 / self.page.size.0;
        Title { page, words: self.words.map(|word| word.redrawn(false)), middle: self.middle * times, times }
    }

    pub fn corner(&self) -> [u8; 3] {
        self.page.pixels[0]
    }

    /// How far down each word is.
    pub fn wave(milliseconds: u32) -> [i32; 3] {
        const APART: u32 = 0x400;
        const ROUND: u32 = 0x1000;
        const HIGH: f64 = 5.0;
        [0, 1, 2].map(|i| ((f64::from((i * APART + 5 * milliseconds) % ROUND) / f64::from(ROUND) * std::f64::consts::TAU).sin() * HIGH) as i32)
    }

    /// `in_boxes`: with the white around the words, as the shipped game has it.
    pub fn picture(&self, wave: [i32; 3], in_boxes: bool) -> Picture {
        const TOP: i32 = 0x1bb;
        const BETWEEN: usize = 10;
        let between = BETWEEN * self.times;
        let [press, any, _] = &self.words;
        let lefts = [self.middle - press.size.0 - between, self.middle, self.middle + any.size.0 + between];
        let mut page = self.page.clone();
        for ((word, left), down) in self.words.iter().zip(lefts).zip(wave) {
            let place = (left, (TOP + down) as usize * self.times);
            if in_boxes { page.lay_on(word, place) } else { page.darken_by(word, place) }
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_title_ride_on_a_wave() {
        // An eighth and a quarter of a round, and the same the other way half a round later.
        assert_eq!([0, 102, 205, 410, 615].map(|time| Title::wave(time)[0]), [0, 3, 4, 0, -4]);
        assert_eq!(Title::wave(0), [0, 5, 0]);
        let plain = |size: (usize, usize), colour: u8| Picture { size, pixels: vec![[colour; 3]; size.0 * size.1] };
        let title = Title { page: plain((640, 480), 100), words: [plain((60, 16), 255), plain((40, 16), 0), plain((30, 20), 255)], middle: 0x143, times: 1 };
        let at = |picture: &Picture, x: usize, y: usize| picture.pixels[y * 640 + x][0];
        let (boxes, none) = (title.picture([0, 5, 0], true), title.picture([0, 5, 0], false));
        assert_eq!([(260, 445), (330, 445), (330, 450), (380, 445)].map(|(x, y)| (at(&boxes, x, y), at(&none, x, y))), [(255, 100), (100, 100), (0, 0), (255, 100)]);
    }

    #[test]
    fn what_sticks_out_is_cut_off() {
        let plain = |size: (usize, usize), colour| Picture { size, pixels: vec![[colour; 3]; size.0 * size.1] };
        let mut page = plain((4, 3), 0);
        page.lay_on(&plain((3, 9), 7), (2, 1));
        let seen: Vec<u8> = page.pixels.iter().map(|pixel| pixel[0]).collect();
        assert_eq!(seen, [0, 0, 0, 0, 0, 0, 7, 7, 0, 0, 7, 7]);
        page.lay_on(&plain((1, 1), 9), (4, 3));
    }
}
