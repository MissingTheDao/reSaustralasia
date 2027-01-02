//! Older graphics cards take no picture with a side longer than 8192. Every page lays its pictures on one sheet, and a battle does: here all of them are
//! made from the files of an installed game, whose folder `HOGS_DATA` names.

use std::path::PathBuf;
use std::sync::Mutex;

use hogs_formats::Files;
use hogs_host::choices;
use hogs_host::own::Own;
use hogs_render::hud::art::{set_hard_letters, set_redrawn_pictures, Art, LONGEST_SHEET};
use hogs_render::hud::text::Texts;
use hogs_render::pages::help::Help;
use hogs_render::pages::menu::board::{BoardPage, Naming};
use hogs_render::pages::menu::controls::ControlsPage;
use hogs_render::pages::menu::credits::CreditsPage;
use hogs_render::pages::menu::files::{FilesPage, PLACES};
use hogs_render::pages::menu::levels::LevelsPage;
use hogs_render::pages::menu::panel::PanelPage;
use hogs_render::pages::menu::party_squad::PartySquadPage;
use hogs_render::pages::menu::players::PlayersPage;
use hogs_render::pages::menu::question::{About, QuestionPage};
use hogs_render::pages::menu::settings::SettingsPage;
use hogs_render::pages::menu::team::TeamPage;
use hogs_render::pages::paper::PaperPage;
use hogs_render::pages::result::ResultPage;
use hogs_render::pages::score::ScorePage;
use hogs_render::pages::squad::SquadPage;
use hogs_render::pages::stand::Company;
use hogs_render::pages::war_map::WarMap;
use hogs_render::Screen;
use hogs_sim::random::Random;
use hogs_sim::several::{Score, Several, AT_FIRST};
use hogs_sim::war::{Name, Paper, Report};

/// An installed game, in which capital and small letters are mixed.
struct Installed(PathBuf);

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut path = self.0.clone();
        for part in name.split('/') {
            let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            path = entries.flatten().map(|entry| entry.path()).find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part))).ok_or_else(|| format!("{name} is missing"))?;
        }
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn game() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into())
}

/// How pictures are drawn is set for the whole program, so only one of the tests may do so at a time.
static STYLE: Mutex<()> = Mutex::new(());

/// The names of all sheets and how large they are.
fn sheets(files: &dyn Files) -> Vec<(String, [usize; 2])> {
    let texts = Texts::load(files).unwrap();
    let language = choices::Language::of(&texts);
    let settings = hogs_settings::Settings::of(hogs_settings::Preset::Modern).unwrap();
    let mut all: Vec<(String, [usize; 2])> = [
        ("battle", Art::load(files).unwrap().size),
        ("help", Help::load(files).unwrap().art.size),
        ("panel", PanelPage::load(files, Own::default().sound).unwrap().sheet.art.size),
        ("board", BoardPage::load(files, Naming::Squad, Vec::new(), &texts).unwrap().sheet.art.size),
        ("controls", ControlsPage::load(files, Own::default().assignment).unwrap().sheet.art.size),
        ("credits", CreditsPage::load(files).unwrap().sheet.art.size),
        ("files", FilesPage::load(files, true, [const { None }; PLACES]).unwrap().sheet.art.size),
        ("levels", LevelsPage::load(files, 4, Default::default(), Default::default()).unwrap().sheet.art.size),
        ("players", PlayersPage::load(files, AT_FIRST, None).unwrap().sheet.art.size),
        ("question", QuestionPage::load(files, About::Leaving).unwrap().sheet.art.size),
        ("settings", SettingsPage::load(files, choices::title(language), choices::topics(&settings, language)).unwrap().sheet.art.size),
        ("team", TeamPage::load(files).unwrap().sheet.art.size),
        ("squad", SquadPage::load(files).unwrap().art.size),
    ]
    .map(|(name, size)| (name.to_string(), size))
    .to_vec();
    for won in [true, false] {
        let report = Report { won, nation: 0, squad: Name::Text(0), rows: Vec::new(), medals: Vec::new(), all_are_home: false, points: 0 };
        all.push((format!("result, won: {won}"), ResultPage::load(files, &report).unwrap().art.size));
        let score = Score { players: Vec::new(), winner: None, best: None, bonus: None, was_left: false, is_slaughter: won };
        for is_linked in [false, true] {
            all.push((format!("score, slaughter: {won}, linked: {is_linked}"), ScorePage::load(files, &score, is_linked).unwrap().art.size));
        }
    }
    for place in 1..=25 {
        all.push((format!("map of the war {place}"), WarMap::load(files, place, [0; 25], 0, true, true).unwrap().art.size));
    }
    // Every paper with every article and every photo that there is.
    for nation in 0..7 {
        all.push((format!("newspaper {nation}"), PaperPage::load(files, &Paper { nation, picture: 1, article: 1 }).unwrap().art.size));
    }
    for number in 2..=u8::MAX {
        let [article, picture] = [(number, 1), (1, number)].map(|(article, picture)| PaperPage::load(files, &Paper { nation: 0, picture, article }));
        if article.is_err() && picture.is_err() {
            break;
        }
        all.extend(article.into_iter().chain(picture).map(|page| (format!("newspaper with number {number}"), page.art.size)));
    }
    all
}

fn check(all: &[(String, [usize; 2])]) {
    let too_large: Vec<_> = all.iter().filter(|(_, size)| size.iter().any(|&side| side > LONGEST_SHEET as usize)).collect();
    assert!(too_large.is_empty(), "{too_large:?}");
    let mut highest: Vec<_> = all.iter().collect();
    highest.sort_by_key(|(_, size)| std::cmp::Reverse(size[1]));
    println!("{} sheets, the highest: {:?}", all.len(), &highest[..highest.len().min(3)]);
}

#[test]
fn every_card_takes_the_sheets() {
    let _own = STYLE.lock();
    let files = game();
    for is_modern in [false, true] {
        set_hard_letters(is_modern);
        set_redrawn_pictures(is_modern);
        check(&sheets(&files));
    }
}

/// Only by hand, for its pigs need a graphics card: the page on which each of several players has a squad.
#[test]
#[ignore]
fn every_card_takes_the_sheet_of_a_party() {
    let _own = STYLE.lock();
    let files = game();
    let mut screen = Screen::hidden((64, 64)).unwrap();
    let (gpu, renderer) = screen.parts();
    let (company, _) = Company::load(gpu, renderer, &files, &[0, 1], None, (false, None)).unwrap();
    for is_modern in [false, true] {
        set_hard_letters(is_modern);
        set_redrawn_pictures(is_modern);
        let mut several = Several::seat(&AT_FIRST, Default::default(), &mut Random(1)).unwrap();
        let page = PartySquadPage::load(&files, &mut several, 0, &company, Random(1)).unwrap();
        check(&[("party".to_string(), page.sheet.art.size)]);
    }
}
