//! The newspaper that writes about a mission that was won.

use hogs_formats::Files;
use hogs_sim::war::Paper;

use crate::hud::art::{Art, Source};

use super::{sides, Brush, Drawing, Order, SIDES};

/// It is put away after so many milliseconds, if nobody presses anything.
pub const LASTS: u32 = 10_000;

/// By the number the battle gives the nations.
const PAPERS: [&str; 7] = ["british", "american", "french", "german", "russian", "japan", "teamlard"];

/// Where they lie on the page.
const ARTICLE: [usize; 2] = [23, 144];
const PHOTO: [usize; 2] = [309, 111];

pub struct PaperPage {
    pub art: Art,
}

impl PaperPage {
    pub fn load(files: &dyn Files, paper: &Paper) -> Result<PaperPage, String> {
        const FOLDER: &str = "language/tims/papers";
        let nation = (paper.nation as usize).min(PAPERS.len() - 1);
        let [page, article, picture] = [PAPERS[nation].to_string(), format!("text{}", paper.article), format!("pic{:02}", paper.picture)]
            .map(|stem| format!("{FOLDER}/{stem}.bmp"));
        Ok(PaperPage { art: Art::of_page(files, &[Source::Paper(&page, [(&article, ARTICLE), (&picture, PHOTO)]), SIDES])? })
    }

    pub fn draw(&self, window: (u32, u32)) -> Drawing {
        let mut brush = Brush::new(&self.art, window, Order::Up);
        brush.put(0, [0.0; 2]);
        brush.put(1, ARTICLE.map(|at| at as f32));
        brush.put(2, PHOTO.map(|at| at as f32));
        Drawing { sides: sides(&self.art, 3, window), quads: brush.finish(), ..Drawing::default() }
    }
}
