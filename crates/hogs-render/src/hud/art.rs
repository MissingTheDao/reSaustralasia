//! All pictures of the instruments, pages and fonts on one sheet, made from the game's files when a battle is loaded.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use hogs_formats::archive::Archive;
use hogs_formats::bitmap::{Bitmap, Pixels};
use hogs_formats::font::{read_font, Letter};
use hogs_formats::packed::unpack;
use hogs_formats::texture::Texture;
use hogs_formats::Files;

use super::buttons::Button;
use super::hard;
use super::key_caps::{self, Cap};
use super::redrawn::{self, Joined};
use super::list::{Colour, Corner, Layer, Mirror, Quad, Rect};

/// A picture by where it comes from and its number there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Picture {
    /// Clock, strength of a shot, angle of a gun, frames.
    Dash(u8),
    /// The panel of the weapon menu, and the marks around the middle of the view from above.
    Panel(u8),
    /// The box the messages come in.
    Box(u8),
    /// Signs on the small map.
    Sign(u8),
    /// Marks a pig in the view from above.
    Cross,
    /// A weapon, by its number; the one behind the last is the frame around the chosen one.
    Weapon(u8),
    /// Lies over weapons that cannot be used.
    Shade,
    /// How many there are.
    Count(u8),
    /// The ground of the small map, filled when a battle begins.
    Ground,
    /// White.
    Plain,
    Letter(Face, u8),
    /// A button of a pad, by its place in [`Button::ALL`].
    Button(u8),
    /// A picture of a page between two battles, by its place in the row that [`Art::of_page`] was given.
    Page(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Small,
    Big,
    /// The big letters without a shadow, for the box with messages.
    Message,
}

/// No sheet is longer than this on any side. A card that takes less cannot show the game.
pub const LONGEST_SHEET: u32 = 8192;
/// The number of the frame among the weapons.
pub const FRAME: u8 = 67;
/// Side of the small map's ground.
pub const GROUND_SIDE: usize = 64;

/// Red, green, blue, and how solid it is; row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Image {
    pub(super) size: [usize; 2],
    pub(super) pixels: Vec<[u8; 4]>,
}

#[derive(Debug, Clone)]
pub struct Art {
    /// The sheet: its sides, and four bytes for each pixel.
    pub size: [usize; 2],
    pub pixels: Vec<u8>,
    places: HashMap<Picture, [usize; 4]>,
    /// The letters once more in hard points, each [`hard::TIMES`] as large.
    hard: HashMap<Picture, Hard>,
    /// Pictures once more: painted ones drawn anew, [`redrawn::TIMES`] as large, and those of [`is_in_points`] in hard points,
    /// [`hard::TIMES`] as large. Nothing if they were not wanted when the sheet was made.
    redrawn: HashMap<Picture, [usize; 4]>,
    /// Both fonts of the battle: the picture of `!` comes first.
    letters: [Vec<Letter>; 2],
    /// The same for the letters in hard points, of which those with an accent are wider.
    hard_letters: [Vec<Letter>; 2],
    /// Letters are a little stretched and soft, as the shipped game draws them; otherwise sharp.
    pub has_soft_letters: bool,
    /// The same for these pictures of a page.
    pub soft_pictures: Vec<u16>,
    /// Of a [`Source::Board`]: where the keys are painted.
    pub caps: Vec<Cap>,
}

/// Where a letter in hard points lies on the sheet, and how many of its rows stand above the place of the letter.
#[derive(Debug, Clone, Copy)]
struct Hard {
    place: [usize; 4],
    above: usize,
}

/// Of all sheets, so that no page can be left out and a change counts at once.
static HAS_HARD_LETTERS: AtomicBool = AtomicBool::new(false);

/// Letters in hard points of one colour, or with the shades of the shipped game.
pub fn set_hard_letters(on: bool) {
    HAS_HARD_LETTERS.store(on, Ordering::Relaxed);
}

/// The same for painted pictures. Sheets that are made while this is off have none.
static HAS_REDRAWN: AtomicBool = AtomicBool::new(false);

/// Painted pictures drawn anew with clean edges and the instruments of a battle in hard points, or all as they are.
pub fn set_redrawn_pictures(on: bool) {
    HAS_REDRAWN.store(on, Ordering::Relaxed);
}

/// The instruments of a battle that are made of several pictures: the clock, the strength of a shot, the angle of a gun.
const INSTRUMENTS: [Joined; 3] = [
    &[(8, [0, 0]), (9, [64, 0]), (10, [0, 28]), (11, [64, 28])],
    &[(0, [0, 20]), (1, [64, 20]), (2, [128, 20]), (3, [192, 20]), (4, [256, 20]), (5, [0, 0]), (6, [64, 0])],
    &[(36, [0, 0]), (37, [64, 22]), (38, [0, 64]), (39, [64, 64]), (40, [128, 30])],
];
/// The panel of the weapons, five by four.
const WEAPON_PANEL: Joined = &{
    let mut pieces = [(0, [0; 2]); 20];
    let mut i = 0;
    while i < 20 {
        pieces[i] = (5 + i, [i % 5 * 64, i / 5 * 64]);
        i += 1;
    }
    pieces
};
/// The large and the small box of the messages: a middle that has others at both sides, and an end. That lies over the middle here, as at the
/// left on the screen, so that nothing of it is lost.
const MESSAGE_BOXES: [Joined; 2] = [&[(1, [64, 0]), (1, [0, 0]), (1, [128, 0]), (1, [192, 0]), (0, [242, 0])], &[(3, [48, 11]), (3, [0, 11]), (3, [96, 11]), (3, [144, 11]), (2, [206, 0])]];

/// Whether all pictures of a battle keep the points of the disc, and not only those of [`is_in_points`] by name.
const WHOLE_DISPLAY_IN_POINTS: bool = true;

/// Pictures of the instruments that are made point by point, with few colours and hard steps. Drawn anew they would only lose that, so
/// they keep the points of the disc: the cross of a gun's sight, the target of the view from above with its ring, its point and its
/// fins, the cross on a pig there, and all signs of the small map.
fn is_in_points(picture: Picture) -> bool {
    match picture {
        Picture::Dash(24) | Picture::Panel(1..=3) | Picture::Cross | Picture::Sign(_) => true,
        Picture::Dash(_) | Picture::Panel(_) | Picture::Box(_) | Picture::Weapon(_) => WHOLE_DISPLAY_IN_POINTS,
        _ => false,
    }
}

/// Those that touch no other picture. They can begin at a whole pixel of the window without a gap beside them.
fn stands_alone(picture: Picture) -> bool {
    matches!(picture, Picture::Dash(24) | Picture::Panel(1) | Picture::Cross | Picture::Sign(_))
}

/// All pictures of a row of the instruments, larger: drawn anew, or in hard points.
fn instruments_redrawn(row: &[Image], joined: &[Joined], picture: impl Fn(u8) -> Picture) -> Vec<Image> {
    let keeps = |number: usize| u8::try_from(number).is_ok_and(|number| is_in_points(picture(number)));
    let nothing = || Image { size: [0; 2], pixels: Vec::new() };
    let work: Vec<Image> = row.iter().enumerate().map(|(number, image)| if keeps(number) { nothing() } else { image.clone() }).collect();
    let joined: Vec<Joined> = joined.iter().copied().filter(|group| !group.iter().any(|&(number, _)| keeps(number))).collect();
    let made = redrawn::all_joined(&work, &joined).into_iter().zip(row).enumerate();
    made.map(|(number, (made, image))| if keeps(number) { with_soft_edges(&hard::enlarged(image)) } else { made }).collect()
}

/// Pictures of the menus that are no drawings: what lies behind the pages and behind the faces.
const PAINTED: [usize; 4] = [0, 186, 187, 188];

/// Pictures of the menus by their numbers, drawn anew. What was made once is kept: the pages come again and again.
fn menu_pictures_redrawn(numbers: &[usize], images: &[Image]) -> Vec<Option<Arc<Image>>> {
    static MADE: Mutex<BTreeMap<usize, Arc<Image>>> = Mutex::new(BTreeMap::new());
    let mut made = MADE.lock().unwrap_or_else(|broken| broken.into_inner());
    let (new, work): (Vec<usize>, Vec<Image>) = numbers.iter().zip(images).filter(|(number, _)| !PAINTED.contains(number) && !made.contains_key(number)).map(|(&number, image)| (number, image.clone())).unzip();
    made.extend(new.into_iter().zip(redrawn::all(&work).into_iter().map(Arc::new)));
    numbers.iter().map(|number| made.get(number).cloned()).collect()
}

/// The background of the menus, for whoever needs it beside a page: its size and its colours.
pub fn backdrop(files: &dyn Files) -> Result<([usize; 2], Vec<[u8; 3]>), String> {
    let image = menu_pictures(files, &[0])?.swap_remove(0);
    let darker = |part: u8| (u32::from(part) * u32::from(crate::pages::SIDES_ARE) / 255) as u8;
    Ok((image.size, image.pixels.iter().map(|&[red, green, blue, _]| [red, green, blue].map(darker)).collect()))
}

/// A page drawn anew, [`redrawn::TIMES`] as large. `has_grain`: it is painted as finely as a photo and keeps most of that.
pub fn redrawn_page(size: [usize; 2], pixels: &[[u8; 3]], has_grain: bool) -> ([usize; 2], Vec<[u8; 3]>) {
    let image = Image { size, pixels: pixels.iter().map(|&[red, green, blue]| [red, green, blue, 255]).collect() };
    let made = if has_grain { redrawn::relief(&image) } else { redrawn::all(&[image]).swap_remove(0) };
    (made.size, made.pixels.iter().map(|&[red, green, blue, _]| [red, green, blue]).collect())
}

/// The game knows no letter before this one.
pub const FIRST_LETTER: u8 = b'!';

impl Art {
    /// Whether it has the pictures that are wanted now.
    pub fn is_current(&self) -> bool {
        self.redrawn.is_empty() != HAS_REDRAWN.load(Ordering::Relaxed)
    }

    pub fn load(files: &dyn Files) -> Result<Art, String> {
        let mut images = vec![(Picture::Plain, plain()), (Picture::Ground, Image { size: [GROUND_SIDE; 2], pixels: vec![[0, 0, 0, 255]; GROUND_SIDE * GROUND_SIDE] })];
        type Numbered = fn(u8) -> Picture;
        let archives: [(&str, Numbered); 5] = [
            ("dashtims.mad", Picture::Dash),
            ("facetims.mad", Picture::Panel),
            ("tboxtims.mad", Picture::Box),
            ("mapicons.mtd", Picture::Sign),
            ("flagtims.mad", |_| Picture::Cross),
        ];
        let is_redrawn = HAS_REDRAWN.load(Ordering::Relaxed);
        let mut redrawn = Vec::new();
        for (name, picture) in archives {
            let row = textures(files, name)?;
            if is_redrawn {
                let joined: &[Joined] = match picture(0) {
                    Picture::Dash(_) => &INSTRUMENTS,
                    Picture::Panel(_) => &[WEAPON_PANEL],
                    Picture::Box(_) => &MESSAGE_BOXES,
                    _ => &[],
                };
                redrawn.extend(instruments_redrawn(&row, joined, picture).into_iter().zip(0..).map(|(image, number)| (picture(number), Arc::new(image))));
            }
            images.extend(row.into_iter().zip(0..).map(|(image, number)| (picture(number), image)));
        }
        let weapons = weapons(files)?;
        if is_redrawn {
            let (names, row): (Vec<Picture>, Vec<Image>) = weapons.iter().cloned().unzip();
            let made = instruments_redrawn(&row, &[], |number| names[usize::from(number)]);
            redrawn.extend(names.iter().copied().zip(made.into_iter().map(Arc::new)));
        }
        images.extend(weapons);
        let mut signs = vec![(Picture::Shade, keyed(&bitmap(files, "language/tims/smlhalft.bmp")?))];
        signs.extend(counts(&bitmap(files, "language/tims/smlfont.bmp")?));
        images.extend(signs.iter().cloned());
        let mut fonts = textures(files, "fonttims.mad")?.into_iter();
        let mut font = |name: &str| -> Result<(Vec<Letter>, Image), String> {
            let letters = read_font(&files.read(name)?).map_err(|e| format!("{name}: {e}"))?;
            Ok((letters, fonts.next().ok_or("a font has no picture")?))
        };
        let (small, small_picture) = font("fetext/small.tab")?;
        let (big, big_picture) = font("fetext/big.tab")?;
        let small_letters = cells(Face::Small, &small, &small_picture, 0);
        let buttons: Vec<(Picture, Image)> = buttons(&small_letters)?.into_iter().zip(0..).map(|(image, number)| (Picture::Button(number), image)).collect();
        let mut hard: Vec<(Picture, hard::Letter)> = buttons.iter().chain(&signs).map(|(picture, image)| (*picture, hard::Letter { image: image.clone(), above: 0 })).collect();
        images.extend(buttons);
        let message = keyed(&bitmap(files, "language/tims/macfont.bmp")?);
        for letters in [small_letters, cells(Face::Big, &big, &big_picture, 0), cells(Face::Message, &big, &message, 1)] {
            hard.extend(hardened(&letters));
            images.extend(letters);
        }
        Ok(sheet(images, hard, redrawn, [small, big]))
    }

    /// Width and height of a picture, nothing for one that is not there.
    pub fn size(&self, picture: Picture) -> [f32; 2] {
        if let Some(Hard { place: [_, _, width, height], above }) = self.hard(picture) {
            return [width / hard::TIMES, height / hard::TIMES - above].map(|side| side as f32);
        }
        self.places.get(&picture).map_or([0.0; 2], |&[_, _, width, height]| [width as f32, height as f32])
    }

    fn hard(&self, picture: Picture) -> Option<Hard> {
        self.hard.get(&picture).copied().filter(|_| HAS_HARD_LETTERS.load(Ordering::Relaxed))
    }

    /// Whether it is drawn in hard points now, though it is no letter, and may be moved to a whole pixel of the window.
    pub(super) fn begins_at_a_pixel(&self, picture: Picture) -> bool {
        stands_alone(picture) && HAS_REDRAWN.load(Ordering::Relaxed) && self.redrawn.contains_key(&picture)
    }

    /// Where a picture lies on the sheet: left, top, width, height.
    pub fn place(&self, picture: Picture) -> Option<[usize; 4]> {
        self.places.get(&picture).copied()
    }

    /// Widths and heights of a font. Both kinds of big letters have the same.
    pub fn letters(&self, face: Face) -> &[Letter] {
        let letters = if HAS_HARD_LETTERS.load(Ordering::Relaxed) { &self.hard_letters } else { &self.letters };
        &letters[usize::from(face != Face::Small)]
    }

    pub fn quad(&self, picture: Picture, place: Rect, colour: Colour, layer: Layer, mirror: Mirror) -> Option<Quad> {
        let [width, height] = self.size(picture);
        // The middle of a plain colour, so that nothing beside it is seen.
        let part = if picture == Picture::Plain { [width / 2.0, height / 2.0, width / 2.0, height / 2.0] } else { [0.0, 0.0, width, height] };
        self.part(picture, part, place, colour, layer, mirror)
    }

    /// A part of a picture, given by its left, top, right and bottom in pixels of the picture.
    pub fn part(&self, picture: Picture, part: [f32; 4], place: Rect, colour: Colour, layer: Layer, mirror: Mirror) -> Option<Quad> {
        let [mut left, mut top, mut right, mut bottom] = part;
        if matches!(picture, Picture::Page(number) if self.soft_pictures.contains(&number)) {
            ([left, right], [top, bottom]) = (softened([left, right], [0.5, 0.5], place[2]), softened([top, bottom], [0.5, 0.5], place[3]));
        }
        if mirror.sideways {
            (left, right) = (right, left);
        }
        if mirror.upside_down {
            (top, bottom) = (bottom, top);
        }
        let [x, mut y, width, mut height] = place;
        let hard = self.hard(picture);
        let redrawn = self.redrawn.get(&picture).copied().filter(|_| HAS_REDRAWN.load(Ordering::Relaxed)).map(|place| (place, place[2] / self.places[&picture][2].max(1)));
        let finer = hard.map(|hard| (hard.place, hard::TIMES)).or(redrawn);
        let (place, times) = finer.or_else(|| Some((self.place(picture)?, 1)))?;
        let ([sheet_x, mut sheet_y, ..], times) = (place.map(|number| number as f32), times as f32);
        // An accent stands on top of what is asked for. The battle leaves out the first row of its letters.
        if let Some(above) = hard.map(|hard| hard.above as f32).filter(|&above| above > 0.0) {
            sheet_y += above * times;
            if !mirror.upside_down && top <= 1.0 && bottom > top {
                let higher = (above + top) * height / (bottom - top);
                (y, height, top) = (y - higher, height + higher, -above);
            }
        }
        let corner = |at: [f32; 2], from: [f32; 2]| Corner { at, from: [sheet_x + from[0] * times, sheet_y + from[1] * times], colour };
        Some(Quad {
            corners: [
                corner([x, y], [left, top]),
                corner([x + width, y], [right, top]),
                corner([x + width, y + height], [right, bottom]),
                corner([x, y + height], [left, bottom]),
            ],
            layer,
        })
    }

    /// A sheet with empty pictures of these sizes.
    #[cfg(test)]
    pub fn for_tests(sizes: &[(Picture, usize, usize)]) -> Art {
        let empty = |&(picture, width, height): &(Picture, usize, usize)| (picture, Image { size: [width, height], pixels: vec![[255; 4]; width * height] });
        let letters = (0..100).map(|_| Letter { column: 0, row: 0, width: 8, height: 12 }).collect::<Vec<_>>();
        sheet(sizes.iter().map(empty).collect(), Vec::new(), Vec::new(), [letters.clone(), letters])
    }
}

/// The shipped game leaves out a part of a pixel at the ends of a picture and stretches the rest over the whole place, which makes it
/// soft. `from` and `to` in the picture for a place this long; each pixel of the screen is taken from its middle.
pub(super) fn softened([from, to]: [f32; 2], left_out: [f32; 2], long: f32) -> [f32; 2] {
    if long <= 0.0 {
        return [from, to];
    }
    let [first, last] = [from + left_out[0], to - left_out[1]];
    let half = (last - first) / long / 2.0;
    [first - half, last - half]
}

/// Where pictures of a page come from.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// A bitmap of which everything is drawn.
    Whole(&'a str),
    /// A bitmap whose upper left corner has the colour that is not drawn.
    Keyed(&'a str),
    /// All pictures of an archive of textures, in its order.
    Textures(&'a str),
    /// Pictures of the menus by their numbers. Magenta is not drawn there.
    Menu(&'a [usize]),
    /// Pictures of an archive that are parts of the same map, each at its place there.
    Lands(&'a str, &'a [[i32; 2]]),
    /// Those of an archive that are light: black is nothing.
    Light(&'a str),
    /// Those of an archive that are painted as finely as photos.
    Relief(&'a str),
    /// A newspaper with its article and its photo, each with the place where it is laid on the page.
    Paper(&'a str, [(&'a str, [usize; 2]); 2]),
    /// A page of a battle's end, which has [`KEYS`] keys painted into it, and behind it for each of them the plate without it.
    Board(&'a str),
    /// The same where only the first key does something. What is painted for the other one is taken away.
    BoardOfOne(&'a str),
    /// All of [`Button::ALL`], made from those in the small font of the battle.
    Buttons,
    /// All letters of a font of the menus: the name of its table, and that of its picture.
    Letters(&'a str, &'a str),
}

/// So many keys are painted into the pages after a battle.
pub const KEYS: usize = 2;

/// Where the pictures of the pages after a battle and of the map of the war are, which are drawings like those of the menus.
const AFTER_BATTLE: &str = "language/tims/debrief/";
const MAP_OF_WAR: &str = "language/tims/pigmap/";

impl Art {
    /// The sheet of a page: the fonts of the battle, and the pictures of all sources one after the other as [`Picture::Page`].
    pub fn of_page(files: &dyn Files, sources: &[Source]) -> Result<Art, String> {
        let (mut pages, mut hard, mut redrawn) = (Vec::new(), Vec::new(), Vec::new());
        // Those of the pages that are drawn anew all at once.
        let mut drawings: Vec<usize> = Vec::new();
        let is_redrawn = HAS_REDRAWN.load(Ordering::Relaxed);
        let page = |number: usize| Picture::Page(number as u16);
        let mut caps = Vec::new();
        for source in sources {
            match *source {
                Source::Whole(name) => {
                    if is_redrawn && name.starts_with(MAP_OF_WAR) {
                        drawings.push(pages.len());
                    }
                    pages.push(bitmap(files, name)?);
                }
                Source::Lands(name, at) => {
                    let row = textures_of(files, name)?;
                    if is_redrawn {
                        let at: Vec<[usize; 2]> = at.iter().map(|place| place.map(|side| side.max(0) as usize)).collect();
                        redrawn.extend((pages.len()..).map(page).zip(redrawn::lands(&row, &at).into_iter().map(Arc::new)));
                    }
                    pages.extend(row);
                }
                Source::Light(name) => {
                    let row = textures_of(files, name)?;
                    if is_redrawn {
                        let black = |pixel: &[u8; 4]| if pixel[3] == 0 { [0, 0, 0, 255] } else { *pixel };
                        let whole: Vec<Image> = row.iter().map(|image| Image { size: image.size, pixels: image.pixels.iter().map(black).collect() }).collect();
                        redrawn.extend((pages.len()..).map(page).zip(redrawn::all(&whole).into_iter().map(Arc::new)));
                    }
                    pages.extend(row);
                }
                Source::Relief(name) => {
                    let row = textures_of(files, name)?;
                    if is_redrawn {
                        redrawn.extend((pages.len()..).map(page).zip(row.iter().map(|image| Arc::new(redrawn::relief(image)))));
                    }
                    pages.extend(row);
                }
                Source::Paper(name, parts) => {
                    let paper = bitmap(files, name)?;
                    let [article, photo] = parts.map(|(name, at)| Ok::<_, String>((keyed(&bitmap(files, name)?), at)));
                    let (article, photo) = (article?, photo?);
                    if is_redrawn {
                        // All of it is on the page then, and nothing is left to be laid there.
                        let made = redrawn::paper(&paper, &article, &photo);
                        let nothing = [&article, &photo].map(|(image, _)| Image { size: image.size.map(|side| side * redrawn::TIMES), pixels: vec![[0; 4]; image.pixels.len() * redrawn::TIMES * redrawn::TIMES] });
                        redrawn.extend((pages.len()..).map(page).zip([made].into_iter().chain(nothing).map(Arc::new)));
                    }
                    pages.extend([paper, article.0, photo.0]);
                }
                Source::Keyed(name) => {
                    if is_redrawn && name.starts_with(AFTER_BATTLE) {
                        drawings.push(pages.len());
                    }
                    pages.push(keyed(&bitmap(files, name)?));
                }
                Source::Board(name) | Source::BoardOfOne(name) => {
                    let mut board = bitmap(files, name)?;
                    caps = key_caps::caps(&board);
                    let is_of_one = matches!(source, Source::BoardOfOne(_));
                    if caps.len() != KEYS && !(is_of_one && caps.len() == 1) {
                        return Err(format!("{name}: {} keys are painted there, not {KEYS}", caps.len()));
                    }
                    if is_of_one {
                        caps.drain(1..).for_each(|cap| key_caps::empty_plate(&mut board, cap));
                    }
                    let empty = key_caps::without(&board, &caps);
                    let plates = |of: &Image, times: usize| -> Vec<Image> {
                        // There are always as many, so that the pictures behind them keep their numbers.
                        caps.iter().cycle().take(KEYS).map(|&[left, top, right, bottom]| of.part([left * times, top * times], [(right - left) * times, (bottom - top) * times])).collect()
                    };
                    if is_redrawn {
                        let made = redrawn::all(&[board.clone(), empty.clone()]);
                        let plates = plates(&made[1], redrawn::TIMES);
                        redrawn.extend((pages.len()..).map(page).zip(made.into_iter().take(1).chain(plates).map(Arc::new)));
                    }
                    let plates = plates(&empty, 1);
                    pages.push(board);
                    pages.extend(plates);
                }
                Source::Textures(name) => {
                    let row = textures_of(files, name)?;
                    if is_redrawn && [AFTER_BATTLE, MAP_OF_WAR].iter().any(|folder| name.starts_with(folder)) {
                        drawings.extend(pages.len()..pages.len() + row.len());
                    }
                    if is_redrawn && name.ends_with("dashtims.mad") {
                        redrawn.extend((pages.len()..).map(page).zip(instruments_redrawn(&row, &INSTRUMENTS, Picture::Dash).into_iter().map(Arc::new)));
                    }
                    pages.extend(row);
                }
                Source::Buttons => {
                    const TABLE: &str = "fetext/small.tab";
                    let letters = read_font(&files.read(TABLE)?).map_err(|e| format!("{TABLE}: {e}"))?;
                    let picture = textures(files, "fonttims.mad")?.into_iter().next().ok_or("the small font has no picture")?;
                    let buttons = buttons(&cells(Face::Small, &letters, &picture, 0))?;
                    hard.extend((pages.len()..).map(page).zip(buttons.iter().map(|image| hard::Letter { image: image.clone(), above: 0 })));
                    pages.extend(buttons);
                }
                Source::Menu(numbers) => {
                    let row = menu_pictures(files, numbers)?;
                    if is_redrawn {
                        let made = (pages.len()..).map(page).zip(menu_pictures_redrawn(numbers, &row));
                        redrawn.extend(made.filter_map(|(picture, image)| Some((picture, image?))));
                    }
                    pages.extend(row);
                }
                Source::Letters(table, picture) => {
                    let letters = read_font(&files.read(table)?).map_err(|e| format!("{table}: {e}"))?;
                    let images = |name: &str| -> Result<Vec<Image>, String> {
                        let picture = keyed(&bitmap(files, name)?);
                        Ok(cells(Face::Small, &letters, &picture, 0).into_iter().map(|(_, image)| image).collect())
                    };
                    // The plain colour of a font has the name of its table.
                    let shapes = images(&table.replace(".tab", ".bmp"))?;
                    let letters = images(picture)?;
                    hard.extend((pages.len()..).map(page).zip(hard::hard(&letters, &shapes)));
                    pages.extend(letters);
                }
            }
        }
        let work: Vec<Image> = drawings.iter().map(|&number| pages[number].clone()).collect();
        redrawn.extend(drawings.into_iter().map(page).zip(redrawn::all(&work).into_iter().map(Arc::new)));
        let mut fonts = textures(files, "fonttims.mad")?.into_iter();
        let mut font = |name: &str| -> Result<(Vec<Letter>, Image), String> {
            let letters = read_font(&files.read(name)?).map_err(|e| format!("{name}: {e}"))?;
            Ok((letters, fonts.next().ok_or("a font has no picture")?))
        };
        let ((small, small_picture), (big, big_picture)) = (font("fetext/small.tab")?, font("fetext/big.tab")?);
        let mut images = vec![(Picture::Plain, plain())];
        images.extend(pages.into_iter().zip(0..).map(|(image, number)| (Picture::Page(number), image)));
        for letters in [cells(Face::Small, &small, &small_picture, 0), cells(Face::Big, &big, &big_picture, 0)] {
            hard.extend(hardened(&letters));
            images.extend(letters);
        }
        Ok(Art { caps, ..sheet(images, hard, redrawn, [small, big]) })
    }
}

/// The letters of a font in hard points.
fn hardened(letters: &[(Picture, Image)]) -> Vec<(Picture, hard::Letter)> {
    let images: Vec<Image> = letters.iter().map(|(_, image)| image.clone()).collect();
    letters.iter().map(|(picture, _)| *picture).zip(hard::hard(&images, &images)).collect()
}

/// All of [`Button::ALL`], made from those in the small font of the battle.
fn buttons(letters: &[(Picture, Image)]) -> Result<Vec<Image>, String> {
    let letter = |number| letters.iter().find(|(picture, _)| *picture == Picture::Letter(Face::Small, number)).map(|(_, image)| image.clone());
    Button::ALL.iter().map(|button| button.image(&letter).ok_or_else(|| "the small font has no buttons".to_string())).collect()
}

/// As [`textures`], for an archive in any folder.
fn textures_of(files: &dyn Files, name: &str) -> Result<Vec<Image>, String> {
    let bytes = files.read(name)?;
    let archive = Archive::read(&bytes).map_err(|e| format!("{name}: {e}"))?;
    archive.files.iter().map(|file| Texture::read(file.bytes).map(|t| from_texture(&t)).map_err(|e| format!("{name}, {}: {e}", file.name))).collect()
}

fn menu_pictures(files: &dyn Files, numbers: &[usize]) -> Result<Vec<Image>, String> {
    const NAME: &str = "febmps/febmp.mad";
    let bytes = files.read(NAME)?;
    let archive = Archive::read(&bytes).map_err(|e| format!("{NAME}: {e}"))?;
    numbers.iter().map(|&number| {
        let file = archive.files.get(number).ok_or_else(|| format!("{NAME} has no picture {number}"))?;
        let image = unpack(file.bytes).and_then(|bytes| from_bitmap(&bytes)).map_err(|e| format!("{NAME}, {}: {e}", file.name))?;
        Ok(without_magenta(&image))
    }).collect()
}

/// Colours count as the same if they are on a screen of 16 bits.
fn without_magenta(image: &Image) -> Image {
    let is_magenta = |[red, green, blue, _]: [u8; 4]| (red >> 3, green >> 2, blue >> 3) == (31, 0, 31);
    let pixels = image.pixels.iter().map(|&pixel| if is_magenta(pixel) { [0; 4] } else { pixel }).collect();
    Image { pixels, ..*image }
}

fn plain() -> Image {
    Image { size: [4, 4], pixels: vec![[255; 4]; 16] }
}

/// Five bits to eight.
fn wide(five: u16) -> u8 {
    (u32::from(five & 31) * 255 / 31) as u8
}

fn from_texture(texture: &Texture) -> Image {
    // Only the colour 0 is not drawn. The bit for half transparent means nothing on the PC.
    let colour = |&index: &u8| match texture.colours.get(usize::from(index)).copied().unwrap_or(0) {
        0 => [0; 4],
        colour => [wide(colour), wide(colour >> 5), wide(colour >> 10), 255],
    };
    Image { size: [texture.width, texture.height], pixels: texture.pixels.iter().map(colour).collect() }
}

fn textures(files: &dyn Files, name: &str) -> Result<Vec<Image>, String> {
    textures_of(files, &format!("language/tims/{name}"))
}

fn bitmap(files: &dyn Files, name: &str) -> Result<Image, String> {
    from_bitmap(&files.read(name)?).map_err(|e| format!("{name}: {e}"))
}

fn from_bitmap(bytes: &[u8]) -> hogs_formats::Result<Image> {
    let Bitmap { width, height, pixels } = Bitmap::read(bytes)?;
    let solid = |[red, green, blue]: [u8; 3]| [red, green, blue, 255];
    let pixels = match pixels {
        Pixels::Indexed { indices, colours } => indices.iter().map(|&i| solid(colours.get(usize::from(i)).copied().unwrap_or_default())).collect(),
        Pixels::Direct(colours) => colours.into_iter().map(solid).collect(),
    };
    Ok(Image { size: [width, height], pixels })
}

/// The colour in the upper left corner is not drawn, wherever it is. Colours count as the same if they are on a screen of 16
/// bits.
fn keyed(image: &Image) -> Image {
    let on_screen = |[red, green, blue, _]: [u8; 4]| [red >> 3, green >> 2, blue >> 3];
    let key = image.pixels.first().copied().map(on_screen);
    let pixels = image.pixels.iter().map(|&pixel| if Some(on_screen(pixel)) == key { [0; 4] } else { pixel }).collect();
    Image { pixels, ..*image }
}

/// The first file is an old picture of the whole menu.
fn weapons(files: &dyn Files) -> Result<Vec<(Picture, Image)>, String> {
    const NAME: &str = "language/tims/menutims.mad";
    let bytes = files.read(NAME)?;
    let archive = Archive::read(&bytes).map_err(|e| format!("{NAME}: {e}"))?;
    let weapon = |(file, number): (&hogs_formats::archive::File, u8)| -> Result<(Picture, Image), String> {
        let image = from_bitmap(file.bytes).map_err(|e| format!("{NAME}, {}: {e}", file.name))?;
        Ok((Picture::Weapon(number), keyed(&image)))
    };
    archive.files.iter().zip(0..=FRAME).skip(1).map(weapon).collect()
}

/// The digits stand in a row, on black.
fn counts(row: &Image) -> Vec<(Picture, Image)> {
    const WIDTH: usize = 6;
    const HEIGHT: usize = 10;
    (0..10u8).map(|digit| (Picture::Count(digit), cut(row, [usize::from(digit) * WIDTH, 0], [WIDTH, HEIGHT]))).collect()
}

/// Each letter by itself. The rows are counted from one that lies `above` over the picture's first.
fn cells(face: Face, letters: &[Letter], picture: &Image, above: usize) -> Vec<(Picture, Image)> {
    let Some(&first) = letters.first() else { return Vec::new() };
    let cell = |(letter, number): (&Letter, u8)| {
        let column = usize::try_from(letter.column - first.column).ok()?;
        let row = usize::try_from(letter.row - first.row).ok()? + above;
        let size = [usize::try_from(letter.width).ok()?, usize::try_from(letter.height).ok()?];
        Some((Picture::Letter(face, number), cut(picture, [column, row], size)))
    };
    letters.iter().zip(0..=u8::MAX).filter_map(cell).collect()
}

/// A part of a picture; what lies outside is empty.
fn cut(image: &Image, [left, top]: [usize; 2], size: [usize; 2]) -> Image {
    let [width, height] = size;
    let pixel = |i: usize| {
        let (x, y) = (left + i % width, top + i / width);
        if x < image.size[0] && y < image.size[1] { image.pixels[y * image.size[0] + x] } else { [0; 4] }
    };
    Image { size, pixels: (0..width * height).map(pixel).collect() }
}

/// Lays all pictures side by side. Each has its own edge around it once more, so that a picture that is drawn larger shows
/// nothing of its neighbours. `hard` are letters in hard points, not enlarged yet.
fn sheet(images: Vec<(Picture, Image)>, hard: Vec<(Picture, hard::Letter)>, mut redrawn: Vec<(Picture, Arc<Image>)>, letters: [Vec<Letter>; 2]) -> Art {
    let sheet_width = if redrawn.is_empty() { 1024 } else { 4096 };
    // The highest first: of a row with pictures of all heights most would stay empty, and older cards take no sheet higher than
    // [`LONGEST_SHEET`].
    redrawn.sort_by_key(|(_, image)| std::cmp::Reverse(image.size[1]));
    // Letters with an accent may be wider in hard points.
    let widths: HashMap<Picture, usize> = hard.iter().map(|(picture, letter)| (*picture, letter.image.size[0])).collect();
    let wider = |(face, letters): (Face, &Vec<Letter>)| {
        let letter = |(letter, number): (&Letter, u8)| {
            let width = widths.get(&Picture::Letter(face, number)).and_then(|&width| width.try_into().ok());
            Letter { width: width.unwrap_or(letter.width), ..*letter }
        };
        letters.iter().zip(0..=u8::MAX).map(letter).collect()
    };
    let hard_letters = [(Face::Small, &letters[0]), (Face::Big, &letters[1])].map(wider);
    let above: Vec<usize> = hard.iter().map(|(_, letter)| letter.above).collect();
    let hard: Vec<(Picture, Image)> = hard.iter().map(|(picture, letter)| (*picture, hard::enlarged(&letter.image))).collect();
    let (mut left, mut top, mut row_height) = (0, 0, 0);
    let mut lay = |picture: Picture, size: [usize; 2]| {
        let [width, height] = size.map(|side| side + 2);
        if left + width > sheet_width {
            (left, top, row_height) = (0, top + row_height, 0);
        }
        let place = [left + 1, top + 1, size[0], size[1]];
        left += width;
        row_height = row_height.max(height);
        (picture, place)
    };
    let places: Vec<(Picture, [usize; 4])> = images.iter().map(|(picture, image)| lay(*picture, image.size)).collect();
    let hard_places: Vec<(Picture, [usize; 4])> = hard.iter().map(|(picture, image)| lay(*picture, image.size)).collect();
    let redrawn_places: Vec<(Picture, [usize; 4])> = redrawn.iter().map(|(picture, image)| lay(*picture, image.size)).collect();
    let size = [sheet_width, if redrawn.is_empty() { (top + row_height).next_power_of_two() } else { top + row_height }];
    let mut pixels = vec![0; size[0] * size[1] * 4];
    for ((_, image), &(_, [left, top, width, height])) in images.iter().chain(&hard).zip(places.iter().chain(&hard_places)) {
        if width == 0 || height == 0 {
            continue;
        }
        let image = with_soft_edges(image);
        for y in 0..height + 2 {
            for x in 0..width + 2 {
                let inside = |at: usize, side: usize| at.saturating_sub(1).min(side - 1);
                let pixel = image.pixels[inside(y, height) * width + inside(x, width)];
                let at = ((top - 1 + y) * size[0] + left - 1 + x) * 4;
                pixels[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    // These have the right colours beside their edges already.
    for ((_, image), &(_, [left, top, width, height])) in redrawn.iter().zip(&redrawn_places) {
        for y in 0..if width == 0 { 0 } else { height + 2 } {
            let from = &image.pixels[y.saturating_sub(1).min(height - 1) * width..][..width];
            let to = &mut pixels[((top - 1 + y) * size[0] + left - 1) * 4..][..(width + 2) * 4];
            to[..4].copy_from_slice(&from[0]);
            to[4..4 + width * 4].copy_from_slice(from.as_flattened());
            to[4 + width * 4..].copy_from_slice(&from[width - 1]);
        }
    }
    let redrawn = redrawn_places.into_iter().collect();
    let (places, hard) = (places.into_iter().collect(), hard_places.into_iter().zip(above).map(|((picture, place), above)| (picture, Hard { place, above })).collect());
    Art { size, pixels, places, hard, redrawn, letters, hard_letters, has_soft_letters: false, soft_pictures: Vec::new(), caps: Vec::new() }
}

/// Pixels that are not drawn take the colour of those beside them, so that no dark rim appears where a picture is drawn larger.
fn with_soft_edges(image: &Image) -> Image {
    let [width, height] = image.size;
    let colour = |i: usize| {
        let pixel = image.pixels[i];
        if pixel[3] != 0 {
            return pixel;
        }
        let (x, y) = (i % width, i / width);
        let around = (y.saturating_sub(1)..(y + 2).min(height)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(width)).map(move |x| y * width + x));
        let solid: Vec<[u8; 4]> = around.map(|i| image.pixels[i]).filter(|pixel| pixel[3] != 0).collect();
        let count = solid.len().max(1) as u32;
        let mean = |channel: usize| (solid.iter().map(|pixel| u32::from(pixel[channel])).sum::<u32>() / count) as u8;
        [mean(0), mean(1), mean(2), 0]
    };
    Image { size: image.size, pixels: (0..width * height).map(colour).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(size: [usize; 2], colour: [u8; 4]) -> Image {
        Image { size, pixels: vec![colour; size[0] * size[1]] }
    }

    #[test]
    fn pictures_get_an_edge_of_their_own() {
        let art = sheet(vec![(Picture::Dash(0), image([1000, 3], [9, 8, 7, 255])), (Picture::Dash(1), image([40, 2], [1, 2, 3, 255]))], Vec::new(), Vec::new(), [Vec::new(), Vec::new()]);
        assert_eq!(art.place(Picture::Dash(0)), Some([1, 1, 1000, 3]));
        assert_eq!(art.place(Picture::Dash(1)), Some([1, 6, 40, 2]), "does not fit beside the first");
        let pixel = |x: usize, y: usize| &art.pixels[(y * art.size[0] + x) * 4..][..4];
        assert_eq!((pixel(0, 0), pixel(1001, 4), pixel(41, 8)), (&[9, 8, 7, 255][..], &[9, 8, 7, 255][..], &[1, 2, 3, 255][..]));
        assert_eq!(art.size(Picture::Cross), [0.0, 0.0]);
    }

    #[test]
    fn the_corner_says_what_is_not_drawn() {
        let mut picture = image([2, 1], [0, 3, 7, 255]);
        picture.pixels[1] = [8, 0, 0, 255];
        assert_eq!(keyed(&picture).pixels, [[0; 4], [8, 0, 0, 255]]);
        assert_eq!(with_soft_edges(&keyed(&picture)).pixels, [[8, 0, 0, 0], [8, 0, 0, 255]]);
    }

    #[test]
    fn what_is_made_of_points_keeps_them() {
        let mut sight = image([4, 3], [0; 4]);
        (sight.pixels[5], sight.pixels[6]) = ([255, 0, 0, 255], [0, 9, 0, 255]);
        let row: Vec<Image> = (0..26).map(|_| sight.clone()).collect();
        const PAIRS: [Joined; 2] = [&[(0, [0, 0]), (1, [4, 0])], &[(23, [0, 0]), (24, [4, 0])]];
        let sizes = |keeps: fn(u8) -> Picture| instruments_redrawn(&row, &PAIRS, keeps).iter().map(|image| image.size).collect::<Vec<_>>();
        assert!(sizes(|_| Picture::Cross).iter().all(|&size| size == [24, 18]), "all of them in points, those that lie side by side with them");
        assert!(sizes(|_| Picture::Shade).iter().all(|&size| size == [12, 9]));
        let some = instruments_redrawn(&row, &PAIRS, |number| if number == 24 { Picture::Cross } else { Picture::Shade });
        assert_eq!((some[23].size, some[24].size, some[25].size), ([12, 9], [24, 18], [12, 9]));
        for (i, pixel) in some[24].pixels.iter().enumerate() {
            let own = sight.pixels[i / 24 / hard::TIMES * 4 + i % 24 / hard::TIMES];
            assert!(if own[3] == 0 { pixel[3] == 0 } else { *pixel == own }, "{i}: {pixel:?}");
        }
        let named = [Picture::Dash(24), Picture::Panel(1), Picture::Panel(2), Picture::Panel(3), Picture::Cross];
        assert!(named.into_iter().chain((0..8).map(Picture::Sign)).all(is_in_points));
    }

    #[test]
    fn soft_pictures_lose_a_pixel_on_their_way() {
        let [from, to] = softened([0.0, 250.0], [0.5, 0.5], 250.0);
        let at = |pixel: f32| from + (pixel + 0.5) / 250.0 * (to - from);
        assert!((at(0.0) - 0.5).abs() < 1e-4 && (at(249.0) - 248.504).abs() < 1e-3, "{} {}", at(0.0), at(249.0));
    }

    #[test]
    fn magenta_is_not_drawn_in_menus() {
        let mut picture = image([2, 1], [123, 107, 66, 255]);
        picture.pixels[1] = [248, 0, 248, 255];
        assert_eq!(without_magenta(&picture).pixels, [[123, 107, 66, 255], [0; 4]]);
    }

    #[test]
    fn a_mirrored_picture_keeps_its_place() {
        let art = Art::for_tests(&[(Picture::Cross, 8, 4)]);
        let quad = art.quad(Picture::Cross, [10.0, 20.0, 16.0, 4.0], [255; 4], Layer::Front, Mirror::SIDEWAYS).unwrap();
        assert_eq!((quad.corners[0].at, quad.corners[0].from), ([10.0, 20.0], [9.0, 1.0]));
        assert_eq!((quad.corners[2].at, quad.corners[2].from), ([26.0, 24.0], [1.0, 5.0]));
    }
}
