//! A question with yes and no, on a page of its own.

use hogs_formats::Files;

use crate::hud::text::Texts;
use crate::pages::entrance::{PageKind, Part};
use crate::pages::help::Topic;
use crate::pages::menu_text::Font;
use crate::pages::{Brush, Drawing};

use super::{click, direction, leaves, wider, words, Frame, Pointer, Sheet, TextBox, Wanted, ACCEPT, ESCAPE, HANGING};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 26] = [
    0, 82, 83, 84, 85, 86, 87, 88, // background, board of the answers unfolding
    69, 70, 71, 72, 73, 74, 75, // pointer
    54, 55, 56, 57, 58, 59, 60, 61, 43, 52, 53, // arm, its plate turning over
];

mod picture {
    pub const ANSWERS: u16 = 1;
    pub const POINTER: u16 = 8;
    pub(super) const FRAME: super::Frame = super::Frame { arms: [15, 16], plate: 17, lid: 23, bars: [24, 25] };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// Whether to give up the campaign.
    Leaving,
    /// The same in other words: after the files, and for whoever leaves by the key for that.
    LeavingAtOnce,
    /// Whether the squad goes to the camp first.
    Training,
    /// Whether to leave the program.
    Quitting,
}

impl About {
    /// Number of the text. Yes and no follow it.
    fn text(self) -> i32 {
        match self {
            About::Leaving => 0x05,
            About::LeavingAtOnce => 0x57,
            About::Training => 0x8d,
            About::Quitting => 0x94,
        }
    }
}

pub struct QuestionPage {
    pub sheet: Sheet,
    about: About,
    is_no: bool,
    pointer: Pointer,
}

/// The last picture of the pointer points at the no.
const TURNED: i32 = 6;

impl QuestionPage {
    pub fn load(files: &dyn Files, about: About) -> Result<QuestionPage, String> {
        // What cannot be taken back is not what stands ready.
        let is_no = about != About::Training;
        let pointer = Pointer::at(if is_no { TURNED } else { 0 });
        Ok(QuestionPage { sheet: Sheet::load(files, &PICTURES, PageKind::Question)?, about, is_no, pointer })
    }

    pub fn topic(&self) -> Topic {
        Topic::question(self.about.text() + 2)
    }

    /// No, whatever the pointer points at.
    /// 0 is yes.
    pub fn point_at(&mut self, number: usize) {
        if self.is_no != (number != 0) {
            self.press(crate::pages::menu::RIGHT_KEY);
        }
    }

    pub fn refuse(&mut self) -> Wanted {
        self.sheet.hear(click::ACCEPTED);
        Wanted::No
    }

    /// The key for leaving, pressed once more, is a yes to whoever wants to leave.
    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, _] = direction(pressed);
        if aside != 0 {
            self.is_no = !self.is_no;
            self.pointer.turn(if self.is_no { TURNED } else { 0 }, self.sheet.now);
            // Only on its way to the yes it is heard.
            if !self.is_no {
                self.sheet.hear(click::SLIDES);
            }
        }
        if pressed & ESCAPE != 0 {
            return match self.about {
                About::Leaving => None,
                About::LeavingAtOnce | About::Quitting => Some(Wanted::Yes),
                About::Training => Some(Wanted::ToMain),
            };
        }
        if pressed & ACCEPT != 0 {
            self.sheet.hear(click::ACCEPTED);
            return Some(if self.is_no { Wanted::No } else { Wanted::Yes });
        }
        leaves(pressed)
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.sheet.go_on(milliseconds);
        self.sheet.page(window, |brush| self.draw_all(brush, texts))
    }

    fn draw_all(&self, brush: &mut Brush, texts: &Texts) {
        const ASKED: TextBox = wider([299, 77, 400]);
        const ANSWERS: [TextBox; 2] = [wider([600, 658, 10]), wider([710, 658, 10])];
        let first = self.about.text();
        /// Unfolded it stands farther to the right.
        const UNFOLDED: usize = 6;
        const PLACES: [[f32; 2]; 2] = [[237.0, 345.0], [269.0, 345.0]];
        self.sheet.move_to(brush, Part::TitleWords);
        self.sheet.write_title(brush, Font::Bright, words(texts, first), ASKED, HANGING);
        self.sheet.move_to(brush, Part::Title);
        picture::FRAME.draw_plate(brush, self.sheet.entrance.picture(Part::Title));
        self.sheet.move_to(brush, Part::Board);
        // The pointer alone says which answer is chosen.
        for (place, number) in ANSWERS.into_iter().zip(first + 1..).filter(|_| self.sheet.has_words()) {
            self.sheet.write(brush, Font::Small, words(texts, number), place, HANGING);
            self.sheet.spot(brush, usize::from(number != first + 1), place, HANGING, 44.0);
        }
        picture::FRAME.draw_lid(brush);
        let answers = self.sheet.entrance.picture(Part::Answers).min(UNFOLDED);
        let turned = self.pointer.now(self.sheet.now);
        let x = if turned > 1 { 365.0 } else { 349.0 };
        if answers == UNFOLDED {
            brush.put(picture::POINTER + turned as u16, [x, 393.0]);
        }
        brush.put(picture::ANSWERS + answers as u16, PLACES[usize::from(answers == UNFOLDED)]);
        picture::FRAME.draw_bars(brush);
    }
}
