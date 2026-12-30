//! Several players at one PC: who plays, where, with which squads, the battle, and what each has achieved in it.

use hogs_render::hud::Hud;
use hogs_render::pages::menu::board::Naming;
use hogs_render::pages::menu::levels::{By, LevelsPage};
use hogs_render::pages::menu::party_squad::PartySquadPage;
use hogs_render::pages::menu::players::PlayersPage;
use hogs_render::pages::menu::question::About;
use hogs_render::pages::menu::{Wanted, ACCEPT, BACK, ESCAPE};
use hogs_render::pages::score::{LineUp, ScorePage};
use hogs_render::pages::stand::Company;
use hogs_render::Around;
use hogs_sim::chance::{Code, Feature, Features, Recipe};
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, Place, Score, Several, AT_FIRST, PLACES};
use hogs_sim::stage::State;
use hogs_sim::war::Secrets;
use hogs_sim::world::World;

use crate::app::App;
use crate::career::{draw, open, Troop};
use crate::pictures::Picture;
use crate::recording::Beginning;

/// What stays as it was left while the program runs.
#[derive(Clone, Copy)]
pub(crate) struct Table {
    places: [Place; PLACES],
    rules: PartyRules,
    /// Of the levels made by lot.
    features: Features,
}

impl Default for Table {
    fn default() -> Table {
        Table { places: AT_FIRST, rules: PartyRules::default(), features: Features::default() }
    }
}

macro_rules! unless_closed {
    ($step:expr) => {
        match $step? {
            Some(value) => value,
            None => return Ok(None),
        }
    };
}

/// What follows after the squads were shown.
enum Then {
    Battle,
    Levels,
    ToMain,
}

impl App<'_> {
    /// Until all go back to the main menu. Nothing: the window was closed.
    pub(crate) fn party(&mut self, table: &mut Table, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        /// Every nation of the battle, and the makers' own.
        const ALL: [usize; 7] = [0, 1, 2, 3, 4, 5, 6];
        let has_lamps = self.looks().has_lamps;
        let (gpu, renderer) = self.screen.parts();
        let mut company = Troop { nation: 0, pigs: Company::load(gpu, renderer, self.files, &ALL, None, has_lamps)? };
        let end = self.party_of(&mut company, table, hud, random);
        company.pigs.close(self.screen.parts().1);
        end
    }

    fn party_of(&mut self, company: &mut Troop, table: &mut Table, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        loop {
            let mut players = PlayersPage::load(self.files, table.places)?;
            let wanted = unless_closed!(self.show(&mut players, hud));
            table.places = *players.places();
            if wanted != Wanted::Seated {
                return Ok(Some(()));
            }
            let Some(mut several) = Several::seat(&table.places, table.rules, random) else { continue };
            if unless_closed!(self.levels(&mut several, table, company, hud, random)) {
                return Ok(Some(()));
            }
        }
    }

    /// One battle after the other, until somebody goes back. `true`: to the main menu.
    fn levels(&mut self, several: &mut Several, table: &mut Table, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<bool>, String> {
        let mut levels = LevelsPage::load(self.files, several.squads.len(), table.rules, table.features)?;
        // After a battle the way back leads out of the round.
        let mut has_fought = false;
        loop {
            let wanted = unless_closed!(self.show(&mut levels, hud));
            (table.rules, table.features) = (levels.rules, levels.features);
            several.rules = levels.rules;
            let is_chosen = match (&wanted, levels.made, levels.level()) {
                (Wanted::EnterCode, Some((group, _)), _) => {
                    let Wanted::Named(Some(written)) = unless_closed!(self.letters(Naming::Code, Vec::new(), hud)) else { continue };
                    let Some(code) = Code::of(&written) else { continue };
                    several.make_level(group, Recipe::by_code(code, table.features.value(Feature::Crates)));
                    true
                }
                (Wanted::LevelChosen, Some((group, by)), _) => {
                    several.make_level(group, recipe(by, &table.features, random));
                    true
                }
                (Wanted::LevelChosen, None, Some((group, level))) => {
                    several.choose_level(group, level);
                    true
                }
                _ => false,
            };
            if !is_chosen {
                if !has_fought {
                    return Ok(Some(wanted == Wanted::ToMain));
                }
                if unless_closed!(self.ask(About::Leaving, hud)) == Wanted::Yes {
                    return Ok(Some(true));
                }
                continue;
            };
            match unless_closed!(self.squads(several, company, hud, random)) {
                Then::Levels => continue,
                Then::ToMain => return Ok(Some(true)),
                Then::Battle => {}
            }
            self.keep_picture()?;
            unless_closed!(self.run_into_dark(hud, company, random));
            while unless_closed!(self.fight_and_count(several, levels.made, &table.features, company, hud, random)) {}
            has_fought = true;
            levels = LevelsPage::load(self.files, several.squads.len(), table.rules, table.features)?;
        }
    }

    /// The page of each player's squad.
    fn squads(&mut self, several: &mut Several, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<Then>, String> {
        let texts = hud.texts();
        let of_menus = |number| texts.of_menus(number);
        let mut player = 0;
        while player < several.squads.len() {
            random.draw();
            let mut page = PartySquadPage::load(self.files, several, player, &company.pigs, *random)?;
            let next = loop {
                match unless_closed!(self.show(&mut page, hud)) {
                    Wanted::NextSquad => break Some(player + 1),
                    Wanted::NameSquad => {
                        let old = page.squad_mut().name.letters(of_menus);
                        if let Wanted::Named(Some(name)) = unless_closed!(self.letters(Naming::Squad, old, hud)) {
                            page.squad_mut().rename(name, &Secrets::read(of_menus), random);
                        }
                    }
                    Wanted::NamePig(pig) => {
                        let old = page.squad_mut().members[pig].name.letters(of_menus);
                        if let Wanted::Named(Some(name)) = unless_closed!(self.letters(Naming::Pig, old, hud)) {
                            page.squad_mut().rename_pig(pig, name);
                        }
                    }
                    Wanted::ToMain => return Ok(Some(Then::ToMain)),
                    _ => break player.checked_sub(1),
                }
            };
            company.nation = hogs_sim::war::in_battle(several.squads[player].nation) as usize;
            match next {
                Some(next) => player = next,
                None => return Ok(Some(Then::Levels)),
            }
        }
        Ok(Some(Then::Battle))
    }

    /// `true`: the same once more.
    fn fight_and_count(&mut self, several: &mut Several, made: Option<(Group, By)>, features: &Features, company: &Troop, hud: &Hud, random: &mut Random) -> Result<Option<bool>, String> {
        // It stands there while the battle is made ready.
        self.hang(&Picture::several(self.files)?, Around::Backdrop, true)?;
        self.screen.draw_still();
        self.present(None)?;
        let beginning = Beginning {
            choice: several.choice(random.draw() as u32),
            computers_walk: self.computers_walk(),
            repairs: self.repairs(),
            has_speech: self.own.sound.has_speech,
            volumes: self.own.sound.percent(),
            names: several.names(|number| hud.texts().of_menus(number)),
        };
        let (state, world) = unless_closed!(self.fight(&beginning));
        if world.faults.stopped_by.is_some() {
            return Ok(Some(false));
        }
        // The players have looked at a level made by lot and want another one. After a word that somebody has written it is a new word, too.
        if let (State::Quit, Some((group, by))) = (state, made) {
            let by = if by == By::Wishes { By::Wishes } else { By::Luck };
            several.make_level(group, recipe(by, features, random));
            return Ok(Some(true));
        }
        let nations: Vec<usize> = beginning.choice.squads.iter().map(|squad| squad.nation as usize).collect();
        let has_lamps = self.looks().has_lamps;
        let (gpu, renderer) = self.screen.parts();
        let company = Troop { nation: company.nation, pigs: Company::load(gpu, renderer, self.files, &nations, Some(several.mission_of_colours()), has_lamps)? };
        unless_closed!(self.run_into_dark(hud, &company, random));
        let score = several.score(&world, only_winner(&world), state != State::Decided);
        let end = self.count(&score, &company, hud, random);
        company.pigs.close(self.screen.parts().1);
        end
    }

    fn count(&mut self, score: &Score, company: &Troop, hud: &Hud, random: &mut Random) -> Result<Option<bool>, String> {
        let mut page = ScorePage::load(self.files, score)?;
        page.art.has_soft_letters = !self.looks().is_tidy;
        let canvas = open(&mut self.screen, &page.art)?;
        let mut pigs = LineUp::new(score, random);
        let done = self.on_touch(|screen, _, touch, milliseconds| {
            // This page is pressed anywhere.
            let pressed = touch.pressed | if touch.mouse.chose { ACCEPT } else { 0 };
            let size = screen.size();
            pigs.go_on(milliseconds, &company.pigs.movements);
            draw(screen, &canvas, &page.draw(hud.texts(), touch.signs, size));
            let (gpu, renderer) = screen.parts();
            pigs.draw(gpu, renderer, &company.pigs, size);
            Ok((pressed != 0).then_some(pressed & (ESCAPE | BACK) != 0))
        })?;
        canvas.close(self.screen.parts().1);
        Ok(done)
    }
}

/// A new level by lot.
fn recipe(by: By, features: &Features, random: &mut Random) -> Recipe {
    match by {
        By::Wishes => Recipe::by_features(features, random),
        By::Luck | By::Code => Recipe::by_code(Code::draw(random), features.value(Feature::Crates)),
    }
}

fn only_winner(world: &World) -> Option<usize> {
    let stage = &world.stage;
    let mut winners = (0..stage.players.len()).filter(|&player| stage.winners[player]);
    winners.next().filter(|_| winners.next().is_none())
}
