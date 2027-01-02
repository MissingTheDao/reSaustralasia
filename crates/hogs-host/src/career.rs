//! The campaign: the page of the squad, the map, a battle, how it went, the newspaper, and the page of the squad again.

use std::io::Write;
use std::time::Instant;
use std::path::Path;

use hogs_render::hud::Hud;
use hogs_render::pages::medals::Medals;
use hogs_render::pages::menu::board::Naming;
use hogs_render::pages::menu::levels::LevelsPage;
use hogs_render::pages::menu::question::About;
use hogs_render::pages::menu::{Wanted, ACCEPT, BACK, ESCAPE};
use hogs_render::pages::motion::Motion;
use hogs_render::pages::paper::{PaperPage, LASTS};
use hogs_render::pages::result::ResultPage;
use hogs_render::pages::runner::{Runner, Way};
use hogs_render::pages::squad::{self, Cursor, Open, Place, SquadPage};
use hogs_render::pages::stand::Company;
use hogs_render::pages::war_map::WarMap;
use hogs_render::pages::{on_page, spot_at, Canvas, Drawing};
use hogs_render::Screen;
use hogs_settings::Setting;
use hogs_sim::campaign::CAMPAIGN;
use crate::films;
use hogs_sim::random::Random;
use hogs_sim::chance::Features;
use hogs_sim::several::PartyRules;
use hogs_sim::stage::{keys, State};
use hogs_sim::war::{Secret, SIDE_NAMES, After, Secrets, Next, Paper, Report, War, RECRUIT};

use crate::app::App;
use crate::journal;
use crate::recording::Beginning;

/// Sounds of the menus: number and volume.
pub mod click {
    pub const MOVES: (i32, i16) = (13, 10);
    pub const TURNS: (i32, i16) = (10, 20);
    pub const REFUSED: (i32, i16) = (21, 100);
    pub const PROMOTED: (i32, i16) = (20, 80);
}


/// How a campaign was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    ToStart,
    WindowClosed,
}

/// What comes after a mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goes {
    /// The same mission once more.
    Again,
    /// To the page of the squad.
    On,
    NoFurther,
    /// The campaign is over, and the choice of levels for several players comes, as in the shipped game.
    Astray,
}

/// To the side and down, from the keys that went down.
pub fn direction(pressed: u32) -> [i32; 2] {
    let by = |less: u32, more: u32| i32::from(pressed & more != 0) - i32::from(pressed & less != 0);
    [by(keys::LEFT, keys::RIGHT), by(keys::FORWARD, keys::BACK)]
}

/// Goes on with a step that has a result only while the window is open.
macro_rules! unless_closed {
    ($step:expr) => {
        match $step? {
            Some(value) => value,
            None => return Ok(Left::WindowClosed),
        }
    };
}

impl App<'_> {
    /// Plays a campaign until the player goes back to the menus.
    pub fn campaign(&mut self, war: War, is_out_of_file: bool, random: &mut Random) -> Result<Left, String> {
        let hud = self.hud()?;
        let mut company = self.company(war.nation_in_battle() as usize, None)?;
        let left = self.campaign_with(war, is_out_of_file, &hud, &mut company, random);
        hud.close(self.screen.parts().1);
        company.pigs.close(self.screen.parts().1);
        left
    }

    fn campaign_with(&mut self, mut war: War, is_out_of_file: bool, hud: &Hud, company: &mut Troop, random: &mut Random) -> Result<Left, String> {
        let mut place = Place::Begin;
        // Behind the files the question is another one, once.
        let mut comes_from_files = is_out_of_file;
        loop {
            let of_menus = |number| hud.texts().of_menus(number);
            let shows_all_films = war.heed_name(&Secrets::read(of_menus), of_menus, random) == Some(Secret::Films);
            war.muster((self.settings.get(Setting::RecruitFaces) == "lost").then(|| of_menus(RECRUIT).len()), random);
            // The second time the war is fought by another nation.
            if war.nation_in_battle() as usize != company.nation {
                let other = self.company(war.nation_in_battle() as usize, None)?;
                std::mem::replace(company, other).pigs.close(self.screen.parts().1);
            }
            let leaves_by = if std::mem::take(&mut comes_from_files) { About::LeavingAtOnce } else { About::Leaving };
            self.paint_ahead(&war.choice(0));
            match unless_closed!(self.squad(&mut war, place, hud, company, random)) {
                Asked::Begin => {}
                Asked::Save => {
                    comes_from_files = true;
                    place = Place::Begin;
                    let wanted = unless_closed!(self.put_away(&war, hud));
                    if wanted == Wanted::AskToLeave && unless_closed!(self.ask(About::LeavingAtOnce, hud)) == Wanted::Yes {
                        return Ok(Left::ToStart);
                    }
                    continue;
                }
                Asked::Rename(pig) => {
                    place = Place::Pig(pig);
                    unless_closed!(self.name(Naming::Pig, &mut war, pig, hud, random));
                    continue;
                }
                Asked::Leave { at_once } => {
                    let about = if at_once { About::LeavingAtOnce } else { leaves_by };
                    if unless_closed!(self.ask(about, hud)) == Wanted::Yes {
                        return Ok(Left::ToStart);
                    }
                    continue;
                }
            }
            if war.place() == 0 {
                match unless_closed!(self.ask(About::Training, hud)) {
                    Wanted::Yes => {}
                    Wanted::No => war.skip_camp(),
                    Wanted::ToMain => return Ok(Left::ToStart),
                    _ => continue,
                }
            }
            if shows_all_films || war.round() > 1 {
                unless_closed!(self.films(&(1..=films::LAST).collect::<Vec<_>>()));
                continue;
            }
            self.keep_picture()?;
            // Whoever comes back finds the first pig chosen, for its promotion.
            place = Place::Pig(0);
            war.begin(random);
            // Without the camp it is another battle than it was on the page of the squad.
            self.paint_ahead(&war.choice(0));
            if war.place() != 0 {
                unless_closed!(self.map(&war, hud, company, random));
            } else {
                unless_closed!(self.run_into_dark(hud, company, random));
            }
            loop {
                match unless_closed!(self.mission(&mut war, hud, company, random)) {
                    Goes::Again => continue,
                    Goes::On => break,
                    Goes::NoFurther => return Ok(Left::ToStart),
                    Goes::Astray => {
                        unless_closed!(self.go_astray(hud));
                        return Ok(Left::ToStart);
                    }
                }
            }
        }
    }

    /// One try at the mission that comes next.
    fn mission(&mut self, war: &mut War, hud: &Hud, company: &Troop, random: &mut Random) -> Result<Option<Goes>, String> {
        let texts = |number| hud.texts().of_menus(number);
        let mut names = war.other_names(texts);
        names.push((SIDE_NAMES, war.squad_name().letters(texts)));
        let beginning = Beginning {
            choice: war.choice(random.draw() as u32),
            computers_walk: self.computers_walk(),
            repairs: self.repairs(),
            has_speech: self.own.sound.has_speech,
            volumes: self.own.sound.percent(),
            names,
        };
        let Some((state, world)) = self.battle(war.place(), &beginning)? else { return Ok(None) };
        if world.faults.stopped_by.is_some() {
            return Ok(Some(Goes::NoFurther));
        }
        let won = state == State::Decided && world.stage.winners[0];
        let After::Result(report) = war.after(&world, won) else {
            return Ok(self.run_to_squad(hud, company, random)?.map(|()| Goes::On));
        };
        let fought = self.company(company.nation, Some(beginning.choice.mission))?;
        let done = self.run_into_dark(hud, &fought, random)?;
        fought.pigs.close(self.screen.parts().1);
        if done.is_none() {
            return Ok(None);
        }
        let Some(goes_on) = self.result(&report, hud)? else { return Ok(None) };
        let next = if goes_on { war.go_on() } else { war.leave_result() };
        let (paper, films, goes) = match next {
            Next::Again => return Ok(Some(Goes::Again)),
            Next::Squad => return Ok(self.run_to_squad(hud, company, random)?.map(|()| Goes::On)),
            Next::Won { paper, films } => (paper, films, Goes::On),
            Next::WonForNothing { paper, films } => (paper, films, match () {
                _ if self.settings.is_on(Setting::LastMissionAgain) => Goes::On,
                _ if self.settings.is_on(Setting::CampaignEnds) => Goes::NoFurther,
                _ => Goes::Astray,
            }),
        };
        if self.newspaper(&paper)?.is_none() || self.films(films)?.is_none() {
            return Ok(None);
        }
        Ok(self.run_to_squad(hud, company, random)?.map(|()| goes))
    }

    /// The choice of levels for several players, of whom there are none. The way back asks and leads to the main menu. Behind a level the shipped
    /// game shows somebody's squad, and crashes when the battle begins.
    fn go_astray(&mut self, hud: &Hud) -> Result<Option<()>, String> {
        let mut levels = LevelsPage::load(self.files, 0, PartyRules::default(), Features::default())?;
        loop {
            let Some(wanted) = self.show(&mut levels, hud)? else { return Ok(None) };
            if matches!(wanted, Wanted::LevelChosen | Wanted::EnterCode) {
                self.keep_picture()?;
                return self.tell_crash(["Hier beginnt ein Kampf ohne Spieler.", "A battle without players begins here.", "Ici commence un combat sans joueurs.", "Aquí empieza un combate sin jugadores."], Setting::CampaignEnds);
            }
            match self.ask(About::Leaving, hud)? {
                None => return Ok(None),
                Some(Wanted::Yes) => return Ok(Some(())),
                Some(_) => {}
            }
        }
    }

    /// The page of the squad, until something is wanted that has a page of its own.
    fn squad(&mut self, war: &mut War, place: Place, hud: &Hud, company: &Troop, random: &mut Random) -> Result<Option<Asked>, String> {
        let company = &company.pigs;
        let mut motion = Motion::new(random);
        // The page goes away before the next one comes.
        let mut answered = None;
        let page = SquadPage::load(self.files)?;
        let canvas = open(&mut self.screen, &page.art)?;
        let mut cursor = Cursor::on(place);
        let (topic, pace) = (self.topic.clone(), self.pace());
        let mut spots = Vec::new();
        journal::page("page of the squad");
        let done = self.on_touch(|screen, sound, touch, milliseconds| {
            let milliseconds = pace.time(milliseconds);
            let mut pressed = if answered.is_some() { 0 } else { touch.pressed };
            if answered.is_none() && touch.mouse.has_moved {
                let (before, number) = (cursor, spot_at(&spots, on_page(screen.size(), touch.mouse.at)));
                let is_there = number.is_some_and(|number| cursor.point_at(number));
                if cursor != before {
                    let (number, volume) = click::MOVES;
                    sound.click(number, volume);
                }
                if touch.mouse.chose {
                    // Beside everything it closes what is open.
                    let is_open = cursor.open != Open::Nothing || cursor.swaps.is_some();
                    pressed |= if is_there { ACCEPT } else if is_open { BACK } else { 0 };
                }
            }
            topic.set(answered.is_none().then(|| cursor.topic()));
            let [aside, down] = direction(pressed);
            let mut click = |(number, volume)| sound.click(number, volume);
            if aside != 0 || down != 0 {
                click(click::MOVES);
                cursor.move_by(aside, down);
            }
            let before = cursor;
            let wanted = match () {
                _ if pressed & ESCAPE != 0 => Some(squad::Wanted::Leave),
                _ if pressed & BACK != 0 => cursor.go_back(),
                _ if pressed & ACCEPT != 0 => cursor.accept(war),
                _ => None,
            };
            match wanted {
                None if cursor != before => click(click::TURNS),
                None => {}
                Some(squad::Wanted::Begin) => answered = Some(Asked::Begin),
                Some(squad::Wanted::Save) => answered = Some(Asked::Save),
                Some(squad::Wanted::Rename(pig)) => answered = Some(Asked::Rename(pig)),
                Some(squad::Wanted::Leave) => answered = Some(Asked::Leave { at_once: pressed & ESCAPE != 0 }),
                Some(squad::Wanted::Promote { pig, way }) => match war.promote(pig, way) {
                    Ok(step) => {
                        click(click::PROMOTED);
                        motion.promoted(pig, step.price, war, random);
                    }
                    Err(_) => click(click::REFUSED),
                },
                Some(squad::Wanted::Swap(one, other)) => {
                    war.swap(one, other);
                    motion.swapped();
                    click(click::TURNS);
                }
                Some(squad::Wanted::Refused) => click(click::REFUSED),
            }
            if answered.is_some() && !motion.is_leaving() {
                click(click::TURNS);
                motion.leave(random);
            }
            motion.go_on(milliseconds, war, &cursor, company, random).into_iter().for_each(&mut click);
            let size = screen.size();
            motion.in_window(size);
            let drawing = page.draw(war, &cursor, &motion, hud.texts(), milliseconds, size);
            let (gpu, renderer) = screen.parts();
            canvas.draw_with(gpu, renderer, &drawing, size, |gpu, renderer| motion.draw_pig(gpu, renderer, company, size));
            spots = drawing.spots;
            if motion.is_over() {
                return Ok(answered);
            }
            Ok(None)
        })?;
        canvas.close(self.screen.parts().1);
        self.keep_picture()?;
        Ok(done)
    }

    /// `fought`: see [`Company::load`].
    fn company(&mut self, nation: usize, fought: Option<i32>) -> Result<Troop, String> {
        Ok(Troop { nation, pigs: self.company_of(&[nation], fought)? })
    }

    /// The pigs of these nations for the pages. Finer ones come as soon as they are dressed.
    pub(crate) fn company_of(&mut self, nations: &[usize], fought: Option<i32>) -> Result<Company, String> {
        let (looks, began) = (self.looks(), Instant::now());
        let (gpu, renderer) = self.screen.parts();
        let (company, order) = Company::load(gpu, renderer, self.files, nations, fought, (looks.has_lamps, looks.pigs))?;
        journal::note(&format!("pigs for the pages in {:.1} s{}", began.elapsed().as_secs_f64(), if order.is_some() { ", better ones will follow" } else { "" }));
        if let Some(order) = order {
            self.brush.dress(order);
        }
        Ok(company)
    }

    /// The pig runs from the still picture into a new one, which `new` draws.
    fn run_over(&mut self, hud: &Hud, company: &Troop, random: &mut Random, mut new: impl FnMut(&mut Screen)) -> Result<Option<()>, String> {
        let mut runner = Runner::new(Way::ToPicture, company.nation, random.below(2) == 0, self.screen.size());
        self.on_page(|screen, _, pressed, milliseconds| {
            if pressed != 0 {
                runner.press(milliseconds);
            }
            let Some(moment) = runner.moment(milliseconds) else { return Ok(Some(())) };
            if moment.is_new {
                new(screen);
            } else {
                screen.draw_still();
            }
            draw_runner(screen, hud, company, &mut runner, milliseconds, moment.dark);
            Ok(None)
        })
    }

    /// The still picture grows darker, then the pig comes from the side and brings the dark.
    pub(crate) fn run_into_dark(&mut self, hud: &Hud, company: &Troop, random: &mut Random) -> Result<Option<()>, String> {
        /// Of 255, in each pass and at most.
        const DARKER: u8 = 4;
        const MOST: u8 = 80;
        const DARKENS: u32 = (MOST / DARKER) as u32 * 1000 / 60;
        let mut runner = Runner::new(Way::ToDark, company.nation, random.below(2) == 0, self.screen.size());
        self.on_page(|screen, _, _, milliseconds| {
            screen.draw_still();
            let dark = (milliseconds * 60 / 1000 * u32::from(DARKER)).min(MOST.into()) as u8;
            let size = screen.size();
            let (gpu, renderer) = screen.parts();
            hud.draw_dark(gpu, renderer, dark, size);
            let Some(milliseconds) = milliseconds.checked_sub(DARKENS) else { return Ok(None) };
            let Some(moment) = runner.moment(milliseconds) else { return Ok(Some(())) };
            draw_runner(screen, hud, company, &mut runner, milliseconds, moment.dark);
            Ok(None)
        })
    }

    /// Back to the page of the squad, whose boards come afterwards.
    fn run_to_squad(&mut self, hud: &Hud, company: &Troop, random: &mut Random) -> Result<Option<()>, String> {
        let page = SquadPage::load(self.files)?;
        let canvas = open(&mut self.screen, &page.art)?;
        let done = self.run_over(hud, company, random, |screen| {
            let drawing = page.draw_empty(screen.size());
            draw(screen, &canvas, &drawing);
        })?;
        canvas.close(self.screen.parts().1);
        Ok(done)
    }

    fn map(&mut self, war: &War, hud: &Hud, company: &Troop, random: &mut Random) -> Result<Option<()>, String> {
        const YES: i32 = 183;
        let is_tidy = self.looks().is_tidy;
        let is_german = is_tidy && hud.texts().get(YES) == b"JA";
        let mut page = WarMap::load(self.files, war.place(), war.holders(), war.nation_in_battle(), is_german, is_tidy)?;
        let canvas = open(&mut self.screen, &page.art)?;
        journal::page("map of the war");
        let ran = self.run_over(hud, company, random, |screen| {
            let drawing = page.draw(0, screen.size());
            draw(screen, &canvas, &drawing);
        })?;
        if ran.is_none() {
            return Ok(None);
        }
        let done = self.on_page(|screen, _, pressed, milliseconds| {
            if page.step(milliseconds) || pressed != 0 && page.press(milliseconds) {
                return Ok(Some(()));
            }
            draw(screen, &canvas, &page.draw(milliseconds, screen.size()));
            Ok(None)
        })?;
        canvas.close(self.screen.parts().1);
        Ok(done)
    }

    /// `true`: the player goes on, `false`: the player leaves the page by the other key.
    fn result(&mut self, report: &Report, hud: &Hud) -> Result<Option<bool>, String> {
        let mut page = ResultPage::load(self.files, report)?;
        page.art.has_soft_letters = !self.looks().is_tidy;
        let canvas = open(&mut self.screen, &page.art)?;
        let (gpu, renderer) = self.screen.parts();
        let medals = Medals::load(gpu, renderer, self.files)?;
        journal::page("result");
        let done = self.on_touch(|screen, _, touch, milliseconds| {
            let size = screen.size();
            let pressed = touch.pressed;
            draw(screen, &canvas, &page.draw(hud.texts(), touch.signs, size));
            let (gpu, renderer) = screen.parts();
            medals.draw(gpu, renderer, &page.medals(), milliseconds as f32, size);
            if let Some(goes_on) = ResultPage::chosen_at(on_page(size, touch.mouse.at)).filter(|_| touch.mouse.chose) {
                return Ok(Some(goes_on));
            }
            // Drawn once more, for whoever runs over it.
            Ok((pressed & (ACCEPT | BACK | ESCAPE) != 0).then_some(pressed & ACCEPT != 0))
        })?;
        self.keep_picture()?;
        canvas.close(self.screen.parts().1);
        medals.close(self.screen.parts().1);
        Ok(done)
    }

    fn newspaper(&mut self, paper: &Paper) -> Result<Option<()>, String> {
        let page = PaperPage::load(self.files, paper)?;
        let canvas = open(&mut self.screen, &page.art)?;
        journal::page("newspaper");
        let done = self.on_page(|screen, _, pressed, milliseconds| {
            draw(screen, &canvas, &page.draw(screen.size()));
            Ok((pressed != 0 || milliseconds >= LASTS).then_some(()))
        })?;
        canvas.close(self.screen.parts().1);
        self.keep_picture()?;
        Ok(done)
    }
}

/// The pigs that run and stand on the pages, all of one nation, by the number the battle gives it.
pub(crate) struct Troop {
    pub nation: usize,
    pub pigs: Company,
}

fn draw_runner(screen: &mut Screen, hud: &Hud, company: &Troop, runner: &mut Runner, milliseconds: u32, dark: u8) {
    runner.step(&company.pigs.movements, milliseconds);
    let size = screen.size();
    let (gpu, renderer) = screen.parts();
    runner.draw(gpu, renderer, &company.pigs, milliseconds, size);
    if dark > 0 {
        hud.draw_dark(gpu, renderer, dark, size);
    }
}

pub(crate) fn open(screen: &mut Screen, art: &hogs_render::hud::art::Art) -> Result<Canvas, String> {
    let (gpu, renderer) = screen.parts();
    Canvas::new(gpu, renderer, art)
}

pub(crate) fn draw(screen: &mut Screen, canvas: &Canvas, drawing: &Drawing) {
    let size = screen.size();
    let (gpu, renderer) = screen.parts();
    canvas.draw(gpu, renderer, drawing, size);
}

/// What the player wants on the page of the squad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// To go to the next mission.
    Begin,
    Save,
    Rename(usize),
    /// Out of the campaign, by the key for that or step by step.
    Leave { at_once: bool },
}

/// Writes the squad beside its file first, so that the old one stays whole if something goes wrong. The one before is kept.
pub fn save(file: &Path, war: &War) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", file.display());
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let new = file.with_extension("new");
    let mut out = std::fs::File::create(&new).map_err(failed)?;
    // It takes the place of the old one only when it is whole on the disk, and there is always one of both.
    out.write_all(&war.write()).and_then(|()| out.sync_all()).map_err(failed)?;
    drop(out);
    if file.exists() {
        std::fs::copy(file, file.with_extension("before")).map_err(failed)?;
    }
    std::fs::rename(&new, file).map_err(failed)
}

pub fn read(file: &Path) -> Result<War, String> {
    let in_file = |e: String| format!("{}: {e}", file.display());
    War::read(&std::fs::read(file).map_err(|e| in_file(e.to_string()))?).map_err(in_file)
}

/// A new squad that begins at any place of the campaign.
pub fn at_place(nation: usize, place: usize, random: &mut Random) -> War {
    let mut war = War::new(nation, random);
    war.jump_to(place.min(CAMPAIGN.len() - 1));
    war
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_squad_is_kept_and_the_one_before() {
        let folder = std::env::temp_dir().join(format!("hogs-save-{}", std::process::id()));
        let file = folder.join("squad.hogswar");
        let [one, other] = [3, 7].map(|place| at_place(2, place, &mut Random(5)));
        assert!(read(&file).is_err());
        save(&file, &one).unwrap();
        save(&file, &other).unwrap();
        assert_eq!((read(&file).unwrap().place(), read(&file.with_extension("before")).unwrap().place()), (7, 3));
        assert!(!file.with_extension("new").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
