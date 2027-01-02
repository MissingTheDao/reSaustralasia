//! Several players at one PC: who plays, where, with which squads, the battle, and what each has achieved in it.

use hogs_render::hud::text::letters;
use hogs_render::hud::Hud;
use hogs_render::pages::menu::board::Naming;
use hogs_render::pages::menu::levels::{By, LevelsPage};
use hogs_render::pages::menu::party_squad::PartySquadPage;
use hogs_render::pages::menu::players::{Holder, Plain, PlayersPage};
use hogs_render::pages::menu::question::About;
use hogs_render::pages::menu::{Wanted, ACCEPT, BACK, ESCAPE};
use hogs_render::pages::score::{LineUp, ScorePage};
use hogs_render::Around;
use hogs_sim::chance::{Code, Feature, Features, Recipe};
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, Place, Score, Several, AT_FIRST, PLACES};
use hogs_sim::stage::State;
use hogs_sim::war::Secrets;
use hogs_sim::world::World;

use crate::app::App;
use crate::choices::{Language, Words};
use crate::career::{draw, open, Troop};
use crate::hands::Hands;
use crate::journal;
use crate::pictures::Picture;
use crate::recording::Beginning;

/// What stays as it was left while the program runs.
#[derive(Clone, Copy)]
pub(crate) struct Table {
    places: [Place; PLACES],
    /// Everybody has a controller of their own, and which.
    has_own: bool,
    holders: [Option<Holder>; PLACES],
    rules: PartyRules,
    /// Of the levels made by lot.
    features: Features,
}

impl Default for Table {
    fn default() -> Table {
        Table { places: AT_FIRST, has_own: false, holders: [None; PLACES], rules: PartyRules::default(), features: Features::default() }
    }
}

impl Table {
    /// Who holds what, if everybody has a controller of their own. Those who play sit at the first places, in the same order.
    fn hands(&self, has_no: bool) -> Option<Hands> {
        let players = self.places.into_iter().filter(|&place| place != Place::Nobody).map(|place| place == Place::Person).zip(self.holders);
        self.has_own.then(|| Hands::new(players, has_no))
    }

    fn keep(&mut self, hands: &Hands) {
        self.holders.iter_mut().zip(hands.holders()).for_each(|(before, now)| *before = now);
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
        let mut company = Troop { nation: 0, pigs: self.company_of(&ALL, None)? };
        let end = self.party_of(&mut company, table, hud, random);
        company.pigs.close(self.screen.parts().1);
        end
    }

    fn party_of(&mut self, company: &mut Troop, table: &mut Table, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        loop {
            // The plain page, on which nobody has to know how four can play.
            const TURN: Words = ["LINKS ODER RECHTS:", "LEFT OR RIGHT:", "GAUCHE OU DROITE :", "IZDA. O DCHA.:"];
            const ONE: Words = ["EIN CONTROLLER", "ONE CONTROLLER", "UNE SEULE MANETTE", "UN SOLO MANDO"];
            const OWN: Words = ["EIGENE CONTROLLER", "OWN CONTROLLERS", "CHACUN LA SIENNE", "MANDOS PROPIOS"];
            const CHOICE: Words = ["EINER FÜR ALLE ODER JEDER SEINEN", "ONE FOR ALL OR ONE FOR EACH", "UNE POUR TOUS OU CHACUN LA SIENNE", "UNO PARA TODOS O UNO PARA CADA UNO"];
            const TAKE: Words = ["JEDER DRÜCKT EINMAL EINEN KNOPF", "EVERYBODY PRESSES A BUTTON", "CHACUN APPUIE SUR UN BOUTON", "QUE CADA UNO PULSE UN BOTÓN"];
            const NETWORK: Words = ["MIT ANDEREN PCS IM HEIMNETZ", "WITH OTHER PCS AT HOME", "AVEC D'AUTRES PC DU RÉSEAU", "CON OTROS PC DE LA RED"];
            let word = |words: Words| letters(words[Language::of(hud.texts()) as usize]);
            let hint = self.looks().is_tidy.then(|| Plain { turn: word(TURN), ways: [word(ONE), word(OWN)], choice: word(CHOICE), take: word(TAKE), network: Some(word(NETWORK)) });
            let mut players = PlayersPage::load(self.files, table.places, hint)?;
            (players.has_own, players.holders) = (table.has_own && self.looks().is_tidy, table.holders);
            let wanted = unless_closed!(self.show(&mut players, hud));
            (table.places, table.has_own, table.holders) = (*players.places(), players.has_own, players.holders);
            if wanted == Wanted::Network {
                unless_closed!(self.network(table.rules, company, hud, random));
                continue;
            }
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
            // The level is known now. Who fights may still change, but those pigs are soon painted.
            self.paint_ahead(&several.choice(0));
            match unless_closed!(self.squads(several, table, company, hud, random)) {
                Then::Levels => continue,
                Then::ToMain => return Ok(Some(true)),
                Then::Battle => {}
            }
            self.keep_picture()?;
            unless_closed!(self.run_into_dark(hud, company, random));
            while unless_closed!(self.fight_and_count(several, levels.made, table, company, hud, random)) {}
            has_fought = true;
            levels = LevelsPage::load(self.files, several.squads.len(), table.rules, table.features)?;
        }
    }

    /// The page of each player's squad. With controllers of their own only its owner can do something there.
    fn squads(&mut self, several: &mut Several, table: &mut Table, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<Then>, String> {
        self.page_of = table.hands(self.looks().has_no).map(|hands| (hands, None));
        let then = self.squads_of(several, company, hud, random);
        if let Some((hands, _)) = self.page_of.take() {
            table.keep(&hands);
        }
        then
    }

    fn squads_of(&mut self, several: &mut Several, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<Then>, String> {
        let texts = hud.texts();
        let of_menus = |number| texts.of_menus(number);
        let mut player = 0;
        while player < several.squads.len() {
            random.draw();
            if let Some((hands, page_of)) = &mut self.page_of {
                *page_of = Some(player).filter(|&player| hands.is_person(player));
            }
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
    fn fight_and_count(&mut self, several: &mut Several, made: Option<(Group, By)>, table: &mut Table, company: &Troop, hud: &Hud, random: &mut Random) -> Result<Option<bool>, String> {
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
        let mut hands = table.hands(self.looks().has_no);
        let end = self.fight(&beginning, &mut hands);
        // Whoever has got another one on the way keeps it.
        if let Some(hands) = hands {
            table.keep(&hands);
        }
        let (state, world) = unless_closed!(end);
        if world.faults.stopped_by.is_some() {
            return Ok(Some(false));
        }
        // The players have looked at a level made by lot and want another one. After a word that somebody has written it is a new word, too.
        if let (State::Quit, Some((group, by))) = (state, made) {
            let by = if by == By::Wishes { By::Wishes } else { By::Luck };
            several.make_level(group, recipe(by, &table.features, random));
            return Ok(Some(true));
        }
        let nations: Vec<usize> = beginning.choice.squads.iter().map(|squad| squad.nation as usize).collect();
        let company = Troop { nation: company.nation, pigs: self.company_of(&nations, Some(several.mission_of_colours()))? };
        unless_closed!(self.run_into_dark(hud, &company, random));
        let score = several.score(&world, only_winner(&world), state != State::Decided);
        let end = self.count(&score, false, &company, hud, random);
        company.pigs.close(self.screen.parts().1);
        end
    }

    /// What each has achieved in a battle with another PC.
    pub(crate) fn result_of_linked(&mut self, beginning: &Beginning, world: &World, was_left: bool) -> Result<(), String> {
        let Some(several) = Several::played(&beginning.choice, &beginning.names) else { return Ok(()) };
        let (hud, random) = (self.hud()?, &mut Random(beginning.choice.seed));
        let nations: Vec<usize> = beginning.choice.squads.iter().map(|squad| squad.nation as usize).collect();
        let company = Troop { nation: nations[0], pigs: self.company_of(&nations, Some(several.mission_of_colours()))? };
        if self.run_into_dark(&hud, &company, random)?.is_some() {
            journal::page("result of several");
            self.count(&several.score(world, only_winner(world), was_left), true, &company, &hud, random)?;
        }
        company.pigs.close(self.screen.parts().1);
        hud.close(self.screen.parts().1);
        Ok(())
    }

    fn count(&mut self, score: &Score, is_linked: bool, company: &Troop, hud: &Hud, random: &mut Random) -> Result<Option<bool>, String> {
        let mut page = ScorePage::load(self.files, score, is_linked)?;
        page.art.has_soft_letters = !self.looks().is_tidy;
        let canvas = open(&mut self.screen, &page.art)?;
        let mut pigs = LineUp::new(score, random);
        if self.looks().is_tidy {
            pigs.stand_closer();
        }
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
