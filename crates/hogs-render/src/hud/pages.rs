//! What stands across the picture before, between and after the turns, and the menu of the pause.

use hogs_sim::campaign::CAMPAIGN;
use hogs_sim::pause::Line;
use hogs_sim::stage::{Choice, State};
use hogs_sim::world::World;

use super::art::{Face, Picture};
use super::list::{opaque, Colour, Group, Layer, Mirror, Painter, Rect, Side, DIM, WHITE};
use super::marks::side_colour;
use super::text::{write, write_centred, Letters, Phrase, Texts, Word};

const GREEN: Colour = [0, 255, 0, 255];
const GREY: Colour = [128, 128, 128, 255];
const MIDDLE: f32 = 320.0;

/// Big words in the upper half.
fn title(painter: &mut Painter, words: Letters, y: f32, colour: Colour) {
    write_centred(painter, Face::Big, &vec![(colour, words)], [MIDDLE, y], Layer::Front);
}

fn small(painter: &mut Painter, words: &[u8], [x, y]: [f32; 2], colour: Colour) {
    write_centred(painter, Face::Small, &vec![(colour, words.to_vec())], [x, y], Layer::Front);
}

/// The page that belongs to the state of the battle. `names` are those of the sides.
pub fn draw(painter: &mut Painter, world: &World, texts: &Texts, names: &[Letters]) {
    const LINE: f32 = 140.0;
    const READY: i32 = 168;
    const ENEMY: i32 = 169;
    const PASSES: i32 = 167;
    const SELECT: i32 = 170;
    let stage = &world.stage;
    let is_alone = world.battle.sides == 1;
    let name = names.get(stage.at_play).map(Vec::as_slice).unwrap_or_default();
    painter.side(Side::MIDDLE);
    match stage.state {
        State::Opening => draw_opening(painter, world, texts),
        State::GetReady => draw_mission(painter, world, texts),
        State::Over => title(painter, result(world, texts, names), LINE, WHITE),
        State::NobodyFit => title(painter, texts.filled(PASSES, &[Word::Letters(name)]), LINE, WHITE),
        State::NextPlayer => {
            let words = if is_alone && stage.at_play != 0 { texts.get(ENEMY).to_vec() } else { texts.filled(READY, &[Word::Letters(name)]) };
            let nation = stage.players.get(stage.at_play).and_then(|seat| seat.nation).unwrap_or(-1);
            title(painter, words, LINE, opaque(side_colour(nation)));
        }
        State::SelectPig => title(painter, texts.get(SELECT).to_vec(), LINE, WHITE),
        State::Paused => draw_pause(painter, world, texts),
        _ => {}
    }
}

/// Play this map or make another one: only for maps made by chance.
fn draw_opening(painter: &mut Painter, world: &World, texts: &Texts) {
    const PLAY: i32 = 185;
    const MAKE: i32 = 186;
    painter.side(Side::BOTTOM);
    let [play, make] = if world.stage.choice == Choice::Begin { [WHITE, GREY] } else { [GREY, WHITE] };
    let phrase: Phrase = vec![(play, texts.get(PLAY).to_vec()), (WHITE, b"  / ".to_vec()), (make, texts.get(MAKE).to_vec())];
    write_centred(painter, Face::Small, &phrase, [MIDDLE, 380.0], Layer::Front);
    if let Some(code) = &world.battle.code {
        const WORD: i32 = 242;
        let words = [texts.get(WORD), b" ", code.letters()].concat();
        write_centred(painter, Face::Small, &vec![(opaque([200; 3]), words)], [MIDDLE, 420.0], Layer::Front);
    }
    let more = painter.layout.shift(Side::BOTTOM)[0];
    painter.plain([-more, 365.0, painter.layout.size[0], 95.0], DIM, DIM, Layer::Front);
}

/// Where the battle is.
fn draw_mission(painter: &mut Painter, world: &World, texts: &Texts) {
    const TRAINING: i32 = 159;
    const MISSION: i32 = 158;
    const READY: i32 = 160;
    const PLACE: i32 = 161;
    /// The names of the maps begin here; in battles of several sides they are counted from 1.
    const MAPS: i32 = 11;
    let mission = world.battle.mission;
    if world.battle.sides != 1 {
        title(painter, texts.get(READY).to_vec(), 140.0, WHITE);
        title(painter, texts.filled(PLACE, &[Word::Letters(texts.get(MAPS - 1 + mission))]), 180.0, WHITE);
        return;
    }
    let map = Word::Letters(texts.get(MAPS + mission));
    let words = match CAMPAIGN.iter().position(|&other| other == mission) {
        None | Some(0) => texts.filled(TRAINING, &[map]),
        Some(number) => texts.filled(MISSION, &[Word::Number(number as i32), map]),
    };
    title(painter, words, 160.0, WHITE);
}

/// Who has won.
fn result(world: &World, texts: &Texts, names: &[Letters]) -> Letters {
    const DONE: i32 = 163;
    const FAILED: i32 = 164;
    const VICTORY: i32 = 165;
    const DRAW: i32 = 166;
    let winners = &world.stage.winners;
    if world.battle.sides == 1 {
        return texts.get(if winners[0] { DONE } else { FAILED }).to_vec();
    }
    let sides = usize::try_from(world.battle.sides).unwrap_or(0).min(winners.len());
    let mut won = (0..sides).filter(|&side| winners[side]);
    match (won.next(), won.next()) {
        (Some(side), None) => texts.filled(VICTORY, &[Word::Letters(names.get(side).map(Vec::as_slice).unwrap_or_default())]),
        _ => texts.get(DRAW).to_vec(),
    }
}

fn draw_pause(painter: &mut Painter, world: &World, texts: &Texts) {
    if world.stage.pause.asks { draw_question(painter, world, texts) } else { draw_menu(painter, world, texts) }
}

fn draw_question(painter: &mut Painter, world: &World, texts: &Texts) {
    const SURE: i32 = 182;
    const YES: i32 = 183;
    const NO: i32 = 184;
    const FRAME: Rect = [200.0, 125.0, 240.0, 115.0];
    const LINE: f32 = 190.0;
    small(painter, texts.get(SURE), [MIDDLE, 150.0], GREEN);
    let [yes, no] = if world.stage.pause.is_sure { [WHITE, GREY] } else { [GREY, WHITE] };
    small(painter, texts.get(YES), [290.0, LINE], yes);
    small(painter, texts.get(NO), [362.0, LINE], no);
    small(painter, b"/", [MIDDLE, LINE], WHITE);
    draw_frame(painter, FRAME);
}

fn draw_menu(painter: &mut Painter, world: &World, texts: &Texts) {
    const TITLE: i32 = 173;
    const GO_ON: i32 = 181;
    const ALL: i32 = 238;
    const EFFECTS: i32 = 239;
    const SPEECH: i32 = 175;
    const ON: i32 = 176;
    const OFF: i32 = 177;
    const LEAVE_MISSION: i32 = 179;
    const LEAVE_BATTLE: i32 = 180;
    const FRAME: Rect = [190.0, 90.0, 260.0, 300.0];
    let chosen = world.stage.pause.line;
    let colour = |line: Line| if line == chosen { WHITE } else { GREY };
    small(painter, texts.get(TITLE), [MIDDLE, 120.0], GREEN);
    small(painter, texts.get(GO_ON), [MIDDLE, 175.0], colour(Line::GoOn));
    for (line, text, volume, y) in [(Line::All, ALL, world.stage.volumes[0], 205.0), (Line::Effects, EFFECTS, world.stage.volumes[1], 255.0)] {
        small(painter, texts.get(text), [MIDDLE, y], colour(line));
        draw_volume(painter, volume, y + 25.0, line == chosen);
    }
    let speech = [texts.get(SPEECH), b" ", texts.get(if world.battle.has_speech { ON } else { OFF })].concat();
    small(painter, &speech, [MIDDLE, 315.0], colour(Line::Speech));
    small(painter, texts.get(if world.battle.sides == 1 { LEAVE_MISSION } else { LEAVE_BATTLE }), [MIDDLE, 355.0], colour(Line::Leave));
    draw_frame(painter, FRAME);
}

/// A row of strokes, one for every five parts of a hundred; those that count are red.
fn draw_volume(painter: &mut Painter, volume: i16, y: f32, is_chosen: bool) {
    const LEFT: f32 = 203.0;
    const STROKES: usize = 20;
    const EACH: i16 = 5;
    let red = usize::try_from(volume / EACH).unwrap_or(0).min(STROKES);
    let row = |count: usize| b"I ".repeat(count);
    let light = if is_chosen { 255 } else { 128 };
    let phrase: Phrase = vec![([light, 0x28, 0x28, 255], row(red)), ([light, light, light, 255], row(STROKES - red))];
    write(painter, Face::Small, &phrase, [LEFT, y], Layer::Front);
}

/// Stands where the bar was that showed how much of the battle is loaded.
pub fn draw_press_key(painter: &mut Painter, texts: &Texts) {
    const PRESS_KEY: i32 = 257;
    painter.side(Side::MIDDLE);
    small(painter, texts.get(PRESS_KEY), [MIDDLE, 449.0], WHITE);
}

/// Not a page of the original: a word of ours over the still picture. The first line is a title.
pub fn draw_notice(painter: &mut Painter, texts: &Texts, lines: &[Letters]) {
    const TITLE: f32 = 150.0;
    const FIRST: f32 = 215.0;
    const LINE: f32 = 30.0;
    let [width, height] = painter.window();
    painter.whole_window();
    painter.picture(Group::Copies, Picture::Plain, [0.0, 0.0, width, height], [0, 0, 0, 200], Layer::Between, Mirror::NONE);
    painter.side(Side::MIDDLE);
    for (i, words) in lines.iter().enumerate() {
        match i.checked_sub(1) {
            None => title(painter, words.clone(), TITLE, WHITE),
            Some(i) => small(painter, words, [MIDDLE, FIRST + LINE * i as f32], WHITE),
        }
    }
    draw_press_key(painter, texts);
}

/// Not a page of the original: what one can choose before a battle, as long as there are no menus.
pub fn draw_choice(painter: &mut Painter, lines: &[Letters], chosen: usize) {
    const LINE: f32 = 34.0;
    const WIDTH: f32 = 460.0;
    const BOTTOM: f32 = 440.0;
    let height = LINE * lines.len() as f32 + 16.0;
    painter.side(Side::BOTTOM);
    for (i, words) in lines.iter().enumerate() {
        small(painter, words, [MIDDLE, BOTTOM - height + 8.0 + LINE * i as f32], if i == chosen { WHITE } else { GREY });
    }
    let frame = [MIDDLE - WIDTH / 2.0, BOTTOM - height, WIDTH, height];
    draw_frame(painter, frame);
    // The title behind it is white.
    painter.plain(frame, DIM, DIM, Layer::Front);
}

/// Not a page of the original either: something asked in the middle of another page.
pub fn draw_asked(painter: &mut Painter, words: &[Letters], chosen: usize) {
    const LINE: f32 = 34.0;
    const WIDTH: f32 = 400.0;
    const ASKED: Colour = [255, 200, 80, 255];
    let height = LINE * words.len() as f32 + 16.0;
    let top = 240.0 - height / 2.0;
    painter.side(Side::MIDDLE);
    for (i, words) in words.iter().enumerate() {
        let colour = match i {
            0 => ASKED,
            _ if i == chosen => WHITE,
            _ => GREY,
        };
        small(painter, words, [MIDDLE, top + 8.0 + LINE * i as f32], colour);
    }
    // One look through the glass is not enough above a page full of words.
    let frame = [MIDDLE - WIDTH / 2.0, top, WIDTH, height];
    draw_frame(painter, frame);
    painter.plain(frame, DIM, DIM, Layer::Front);
}

/// Dark glass in a frame of brass.
fn draw_frame(painter: &mut Painter, [left, top, width, height]: Rect) {
    const FIRST: u8 = 28;
    const SIDE: f32 = 16.0;
    painter.plain([left, top, width, height], DIM, DIM, Layer::Front);
    let (right, bottom) = (left + width, top + height);
    let pieces: [(u8, Rect); 8] = [
        (0, [left - 9.0, top - 14.0, SIDE, SIDE]),
        (1, [left - 9.0, top - 14.0, width + 2.0, SIDE]),
        (2, [right - 7.0, top - 14.0, SIDE, SIDE]),
        (4, [right - 7.0, top - 14.0, SIDE, height + 12.0]),
        (7, [right - 7.0, bottom - 2.0, SIDE, SIDE]),
        (6, [left + 5.0, bottom - 2.0, width + 2.0, SIDE]),
        (5, [left - 9.0, bottom - 2.0, SIDE, SIDE]),
        (3, [left - 9.0, top - 14.0, SIDE, height + 12.0]),
    ];
    for (piece, place) in pieces {
        painter.picture(Group::Pictures, Picture::Dash(FIRST + piece), place, WHITE, Layer::Front, Mirror::NONE);
    }
}
