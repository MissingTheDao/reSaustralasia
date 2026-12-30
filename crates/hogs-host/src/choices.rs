//! What the page of the settings shows: the settings of [`hogs_settings`] in topics, in the words of the game's language.

use hogs_render::hud::text::{letters, Letters, Texts};
use hogs_render::pages::menu::settings::{Row, Topic};
use hogs_settings::{Preset, Setting, Settings};

/// German and English.
type Words = [&'static str; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

impl Language {
    /// Of the game, by its own word for "yes".
    pub fn of(texts: &Texts) -> Language {
        const YES: i32 = 183;
        if texts.get(YES) == b"JA" { Language::German } else { Language::English }
    }

    fn word(self, words: Words) -> Letters {
        letters(words[self as usize])
    }
}

pub const TITLE: Words = ["Einstellungen", "Settings"];

/// A setting by its name, and what its values are called, in the order they have in the table.
struct Choice {
    setting: Setting,
    name: Words,
    values: &'static [Words],
}

const SWITCH: &[Words] = &[["aus", "off"], ["an", "on"]];

const fn choice(setting: Setting, name: Words, values: &'static [Words]) -> Choice {
    Choice { setting, name, values }
}

/// The last topic stands by itself and has the presets.
const TOPICS: [(Words, &[Choice]); 5] = [
    (["Bild", "Picture"], &[
        choice(Setting::WindowMode, ["Fenster", "Window"], &[["normal", "normal"], ["Vollbild", "full screen"]]),
        choice(Setting::Wide, ["Breitbild", "Widescreen"], SWITCH),
        choice(Setting::PictureRate, ["Bildrate", "Frame rate"], &[
            ["25", "25"], ["30", "30"], ["60", "60"], ["120", "120"], ["144", "144"], ["165", "165"], ["240", "240"], ["320", "320"], ["Bildschirm", "screen"],
            ["unbegrenzt", "unlimited"],
        ]),
        choice(Setting::Points, ["Bildpunkte", "Pixels"], &[["fein", "fine"], ["PlayStation", "PlayStation"]]),
        choice(Setting::Edges, ["Kanten", "Edges"], &[["stufig", "rough"], ["glatt", "smooth"]]),
        choice(Setting::Letters, ["Schrift", "Letters"], &[["weich", "soft"], ["scharf", "sharp"]]),
        choice(Setting::Drawings, ["Zeichnungen", "Drawings"], &[["weich", "soft"], ["scharf", "sharp"]]),
        choice(Setting::Light, ["Licht", "Light"], &[["PC", "PC"], ["PlayStation", "PlayStation"]]),
        choice(Setting::Haze, ["Dunst", "Haze"], SWITCH),
    ]),
    (["Ton", "Sound"], &[
        choice(Setting::MusicUnderSpeech, ["Musik bei Rede", "Music ducking"], &[["laut", "off"], ["leiser", "on"]]),
        choice(Setting::Surround, ["Surround", "Surround"], &[["wie Stereo", "as stereo"], ["echt", "real"]]),
        choice(Setting::FilmVolume, ["Filme", "Film volume"], &[["volle Kraft", "full"], ["wie gewählt", "as set"]]),
    ]),
    (["Bedienung", "Controls"], &[
        choice(Setting::RightButton, ["Knopf B", "Button B"], &[["Ja", "yes"], ["Zurück", "back"]]),
        choice(Setting::Prompts, ["Tasten in Texten", "Keys in texts"], &[["PC", "PC"], ["Pad", "pad"]]),
        choice(Setting::Help, ["Hilfe", "Help"], SWITCH),
        choice(Setting::PauseMenu, ["Pause", "Pause"], &[["träge", "slow"], ["sofort", "at once"]]),
        choice(Setting::MenuSpeed, ["Menütempo", "Menu speed"], &[["25", "25"], ["50", "50"], ["60", "60"]]),
    ]),
    (["Spiel", "Game"], &[
        choice(Setting::ComputersWalk, ["Gegner laufen", "Enemies walk"], SWITCH),
        choice(Setting::InBackground, ["Im Hintergrund", "Background"], &[["weiter", "runs on"], ["Pause", "pauses"]]),
    ]),
    // What was a fault of the shipped game.
    (["Korrekturen", "Fixes"], &[
        choice(Setting::NearGround, ["Boden vorn", "Near ground"], &[["aus", "off"], ["an", "on"]]),
        choice(Setting::TidyPages, ["Texte", "Texts"], SWITCH),
        choice(Setting::RecruitFaces, ["Gesichter", "Faces"], &[["aus", "off"], ["an", "on"]]),
        choice(Setting::Music, ["Musik", "Music"], &[["aus", "off"], ["an", "on"]]),
        choice(Setting::LastMissionAgain, ["Letzte Mission", "Last mission"], SWITCH),
        choice(Setting::CampaignEnds, ["Feldzugende", "Campaign end"], SWITCH),
        choice(Setting::CampEnds, ["Lagerende", "Camp end"], SWITCH),
        choice(Setting::NothingStops, ["Absturzschutz", "Crash guard"], SWITCH),
    ]),
];

const STYLE: Words = ["Stil", "Style"];
const PRESETS: [(Preset, Words); 3] = [(Preset::Original, ["Original", "original"]), (Preset::Modern, ["Modern", "modern"]), (Preset::Custom, ["eigener", "own"])];

/// One's own mix is there as soon as it has come about.
fn styles(settings: &Settings) -> &'static [(Preset, Words)] {
    &PRESETS[..if settings.has_own() { 3 } else { 2 }]
}

/// How the page looks with these settings.
pub fn topics(settings: &Settings, language: Language) -> Vec<Topic> {
    let row = |choice: &Choice| {
        let chosen = choice.setting.values().iter().position(|&value| value == settings.get(choice.setting)).expect("one of its values");
        Row { name: language.word(choice.name), values: choice.values.iter().map(|&words| language.word(words)).collect(), chosen }
    };
    let mut topics: Vec<Topic> = TOPICS.iter().map(|(name, rows)| Topic { name: language.word(*name), rows: rows.iter().map(row).collect() }).collect();
    let is = settings.preset();
    let shown = styles(settings);
    let chosen = shown.iter().position(|(preset, _)| *preset == is).expect("it is shown");
    let values = shown.iter().map(|(_, words)| language.word(*words)).collect();
    topics.push(Topic { name: language.word(STYLE), rows: vec![Row { name: language.word(STYLE), values, chosen }] });
    topics
}

/// A value of a row was chosen.
pub fn choose(settings: &mut Settings, topic: usize, row: usize, value: usize) {
    match TOPICS.get(topic) {
        Some((_, rows)) => {
            let setting = rows[row].setting;
            settings.set(setting, setting.values()[value]).expect("one of its values");
        }
        None => settings.choose(PRESETS[value].0),
    }
}

/// Title and lines of the panel before the game.
pub fn launcher(settings: &Settings, language: Language) -> [Letters; 5] {
    const LINES: [Words; 4] = [["Frontschweine", "Hogs of War"], ["Spielen", "Play"], ["Spieldaten", "Game files"], ["Beenden", "Quit"]];
    let [title, play, files, quit] = LINES.map(|words| language.word(words));
    let is = settings.preset();
    let (_, style) = PRESETS.iter().find(|(preset, _)| *preset == is).expect("every preset has its word");
    let [name, style] = [STYLE, *style].map(|words| words[language as usize]);
    [title, play, letters(&format!("{name}: {style}")), files, quit]
}

/// The next style, round and round.
pub fn turn_style(settings: &mut Settings) {
    let (styles, is) = (styles(settings), settings.preset());
    let now = styles.iter().position(|(preset, _)| *preset == is).expect("it is one of them");
    settings.choose(styles[(now + 1) % styles.len()].0);
}

/// What a setting is called on the page.
pub fn name_of(setting: Setting, language: Language) -> &'static str {
    let choice = TOPICS.iter().flat_map(|(_, rows)| rows.iter()).find(|choice| choice.setting == setting).expect("every setting has its row");
    choice.name[language as usize]
}

/// For the line of the options that leads here.
pub fn title(language: Language) -> Letters {
    language.word(TITLE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_render::pages::menu::settings::SettingsPage;

    #[test]
    fn every_setting_has_its_row_and_every_value_its_word() {
        let shown: Vec<Setting> = TOPICS.iter().flat_map(|(_, rows)| rows.iter().map(|choice| choice.setting)).collect();
        for setting in Setting::all() {
            assert_eq!(shown.iter().filter(|&&other| other == setting).count(), 1, "{setting:?}");
        }
        for choice in TOPICS.iter().flat_map(|(_, rows)| rows.iter()) {
            assert_eq!(choice.values.len(), choice.setting.values().len(), "{:?}", choice.setting);
        }
        assert!(TOPICS.len() < SettingsPage::TOPICS && TOPICS.iter().all(|(_, rows)| rows.len() <= SettingsPage::ROWS));
    }

    #[test]
    fn what_is_chosen_comes_back() {
        let mut settings = Settings::of(Preset::Modern).unwrap();
        for (topic, (_, rows)) in TOPICS.iter().enumerate() {
            for (row, choice) in rows.iter().enumerate() {
                for value in 0..choice.values.len() {
                    choose(&mut settings, topic, row, value);
                    assert_eq!(topics(&settings, Language::German)[topic].rows[row].chosen, value);
                }
            }
        }
        let style = |settings: &Settings| topics(settings, Language::English)[TOPICS.len()].rows[0].clone();
        assert_eq!((style(&settings).chosen, style(&settings).values.len()), (2, 3));
        choose(&mut settings, TOPICS.len(), 0, 1);
        assert_eq!((settings.preset(), style(&settings).values.len()), (Preset::Modern, 3));
        turn_style(&mut settings);
        assert_eq!(settings.preset(), Preset::Custom, "the mix comes back");
        turn_style(&mut settings);
        assert_eq!(settings.preset(), Preset::Original);
        let mut settings = Settings::of(Preset::Modern).unwrap();
        turn_style(&mut settings);
        turn_style(&mut settings);
        assert_eq!((settings.preset(), style(&settings).values.len()), (Preset::Modern, 2), "without a mix there are two");
    }
}
