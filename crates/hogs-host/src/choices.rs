//! What the page of the settings shows: the settings of [`hogs_settings`] in topics, in the words of the game's language.

use hogs_render::hud::text::{letters, Letters, Texts};
use hogs_render::pages::menu::settings::{Row, Topic};
use hogs_settings::{Preset, Setting, Settings};

/// German, English, French and Spanish, in the order of [`Language`].
pub type Words = [&'static str; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
    French,
    Spanish,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::German, Language::English, Language::French, Language::Spanish];

    /// Of the game, by its own word for "yes".
    pub fn of(texts: &Texts) -> Language {
        const YES: i32 = 183;
        let yes = texts.get(YES);
        let is = |words: &str| yes == letters(words);
        match () {
            _ if is("ja") => Language::German,
            _ if is("oui") => Language::French,
            _ if is("sí") || is("si") => Language::Spanish,
            _ => Language::English,
        }
    }

    /// By the two letters with which systems name it.
    pub fn of_code(code: &[u8]) -> Language {
        match code {
            b"de" => Language::German,
            b"fr" => Language::French,
            b"es" => Language::Spanish,
            _ => Language::English,
        }
    }

    fn word(self, words: Words) -> Letters {
        letters(words[self as usize])
    }
}

pub const TITLE: Words = ["Einstellungen", "Settings", "Réglages", "Ajustes"];

/// A setting by its name, and what its values are called, in the order they have in the table.
struct Choice {
    setting: Setting,
    name: Words,
    values: &'static [Words],
}

const SWITCH: &[Words] = &[["aus", "off", "non", "no"], ["an", "on", "oui", "sí"]];

const fn choice(setting: Setting, name: Words, values: &'static [Words]) -> Choice {
    Choice { setting, name, values }
}

/// The last topic stands by itself and has the presets.
const TOPICS: [(Words, &[Choice]); 5] = [
    (["Bild", "Picture", "Image", "Imagen"], &[
        choice(Setting::Wide, ["Breitbild", "Widescreen", "Écran large", "Panorámica"], SWITCH),
        choice(Setting::PictureRate, ["Bildrate", "Frame rate", "Fluidité", "Fluidez"], &[
            ["25", "25", "25", "25"], ["30", "30", "30", "30"], ["60", "60", "60", "60"], ["120", "120", "120", "120"], ["144", "144", "144", "144"], ["165", "165", "165", "165"], ["240", "240", "240", "240"], ["320", "320", "320", "320"], ["Bildschirm", "screen", "écran", "pantalla"],
            ["unbegrenzt", "unlimited", "illimité", "sin límite"],
        ]),
        choice(Setting::Points, ["Bildpunkte", "Pixels", "Pixels", "Píxeles"], &[["fein", "fine", "fins", "finos"], ["PlayStation", "PlayStation", "PlayStation", "PlayStation"]]),
        choice(Setting::Edges, ["Kanten", "Edges", "Contours", "Bordes"], &[["stufig", "rough", "bruts", "toscos"], ["glatt", "smooth", "lissés", "suaves"]]),
        choice(Setting::Letters, ["Schrift", "Letters", "Lettres", "Letras"], &[["weich", "soft", "douces", "suaves"], ["scharf", "sharp", "nettes", "nítidas"]]),
        choice(Setting::Drawings, ["Zeichnungen", "Drawings", "Dessins", "Dibujos"], &[["weich", "soft", "doux", "suaves"], ["scharf", "sharp", "nets", "nítidos"]]),
        choice(Setting::FineGround, ["Feiner Boden", "Finer ground", "Sol détaillé", "Suelo fino"], &[["aus", "off", "non", "no"], ["fein", "fine", "fin", "fino"], ["gemalt", "painted", "peint", "pintado"]]),
        choice(Setting::FinePigs, ["Feine Schweine", "Finer pigs", "Cochons fins", "Cerdos finos"], &[["aus", "off", "non", "no"], ["leicht", "light", "léger", "ligero"], ["voll", "full", "complet", "completo"], ["auto", "auto", "auto", "auto"]]),
        choice(Setting::Light, ["Licht", "Light", "Lumière", "Luz"], &[["PC", "PC", "PC", "PC"], ["PlayStation", "PlayStation", "PlayStation", "PlayStation"]]),
        choice(Setting::Haze, ["Dunst", "Haze", "Brume", "Bruma"], SWITCH),
    ]),
    (["Ton", "Sound", "Son", "Sonido"], &[
        choice(Setting::MusicUnderSpeech, ["Musik bei Rede", "Music ducking", "Fond musical", "Música y voz"], &[["laut", "off", "forte", "alta"], ["leiser", "on", "basse", "baja"]]),
        choice(Setting::Surround, ["Surround", "Surround", "Surround", "Surround"], &[["wie Stereo", "as stereo", "stéréo", "estéreo"], ["echt", "real", "réel", "real"]]),
        choice(Setting::FilmVolume, ["Filme", "Film volume", "Films", "Películas"], &[["volle Kraft", "full", "à fond", "máximo"], ["wie gewählt", "as set", "réglé", "ajustado"]]),
    ]),
    (["Bedienung", "Controls", "Commandes", "Controles"], &[
        choice(Setting::RightButton, ["Knopf B", "Button B", "Bouton B", "Botón B"], &[["Ja", "yes", "oui", "sí"], ["Zurück", "back", "retour", "atrás"]]),
        choice(Setting::Prompts, ["Tasten in Texten", "Keys in texts", "Voir touches", "Ver teclas"], &[["PC", "PC", "PC", "PC"], ["Pad", "pad", "manette", "mando"]]),
        choice(Setting::Help, ["Hilfe", "Help", "Aide", "Ayuda"], SWITCH),
        choice(Setting::PauseMenu, ["Pause", "Pause", "Pause", "Pausa"], &[["träge", "slow", "lente", "lenta"], ["sofort", "at once", "immédiate", "inmediata"]]),
        choice(Setting::MenuSpeed, ["Menütempo", "Menu speed", "Vitesse menus", "Ritmo menús"], &[["25", "25", "25", "25"], ["50", "50", "50", "50"], ["60", "60", "60", "60"]]),
    ]),
    (["Spiel", "Game", "Jeu", "Juego"], &[
        choice(Setting::ComputersWalk, ["Gegner laufen", "Enemies walk", "Ennemis mobiles", "Enemigos andan"], SWITCH),
        choice(Setting::WindowMode, ["Fenster", "Window", "Fenêtre", "Ventana"], &[["normal", "normal", "normale", "normal"], ["Vollbild", "full screen", "plein écran", "completa"]]),
        choice(Setting::InBackground, ["Im Hintergrund", "Background", "Arrière-plan", "Segundo plano"], &[["weiter", "runs on", "continue", "sigue"], ["Pause", "pauses", "pause", "pausa"]]),
    ]),
    // What was a fault of the shipped game.
    (["Korrekturen", "Fixes", "Corrections", "Arreglos"], &[
        choice(Setting::NearGround, ["Boden vorn", "Near ground", "Sol proche", "Suelo cercano"], &[["aus", "off", "non", "no"], ["an", "on", "oui", "sí"]]),
        choice(Setting::TidyPages, ["Texte", "Texts", "Textes", "Textos"], SWITCH),
        choice(Setting::RecruitFaces, ["Gesichter", "Faces", "Visages", "Caras"], &[["aus", "off", "non", "no"], ["an", "on", "oui", "sí"]]),
        choice(Setting::Music, ["Musik", "Music", "Musique", "Música"], &[["aus", "off", "non", "no"], ["an", "on", "oui", "sí"]]),
        choice(Setting::LastMissionAgain, ["Letzte Mission", "Last mission", "Dernière mission", "Última misión"], SWITCH),
        choice(Setting::CampaignEnds, ["Feldzugende", "Campaign end", "Fin campagne", "Fin de campaña"], SWITCH),
        choice(Setting::CampEnds, ["Lagerende", "Camp end", "Fin du camp", "Fin campamento"], SWITCH),
        choice(Setting::NothingStops, ["Absturzschutz", "Crash guard", "Anti-plantage", "Antifallos"], SWITCH),
    ]),
];

const STYLE: Words = ["Stil", "Style", "Style", "Estilo"];
const PRESETS: [(Preset, Words); 3] = [(Preset::Original, ["Original", "original", "original", "original"]), (Preset::Modern, ["Modern", "modern", "moderne", "moderno"]), (Preset::Custom, ["eigener", "own", "personnel", "propio"])];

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
    const LINES: [Words; 4] = [["Frontschweine", "Hogs of War", "Cochons de guerre", "Marranos"], ["Spielen", "Play", "Jouer", "Jugar"], ["Spieldaten", "Game files", "Fichiers du jeu", "Archivos"], ["Beenden", "Quit", "Quitter", "Salir"]];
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
