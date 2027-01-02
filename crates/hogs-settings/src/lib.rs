//! The table of all settings. A setting stands here from the moment on when it does something, not before.
//!
//! * [`Preset::Original`] has every switch as the shipped game behaves but those that keep it from standing still, [`Preset::Modern`] every improvement on. Whoever changes
//!   a single setting has [`Preset::Custom`], and that mix is kept while another preset is chosen.
//! * A setting that changes what happens in a battle is a [`Role::Game`]: recordings keep its value, and a replay uses that one.

/// Who a setting belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Changes what happens in the game. Kept in recordings.
    Game,
    /// Changes only what is seen and heard.
    Presentation,
    /// About this PC, not about the game: no preset touches it.
    Machine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Setting {
    Wide,
    PictureRate,
    Points,
    Letters,
    Drawings,
    Edges,
    Haze,
    Light,
    NearGround,
    FineGround,
    FinePigs,
    TidyPages,
    LastMissionAgain,
    CampaignEnds,
    CampEnds,
    NothingStops,
    FilmVolume,
    Music,
    MusicUnderSpeech,
    Surround,
    RecruitFaces,
    RightButton,
    Help,
    Prompts,
    MenuSpeed,
    ComputersWalk,
    InBackground,
    PauseMenu,
    WindowMode,
}

struct Row {
    setting: Setting,
    /// Name in the file of the settings. Never changes once it is published.
    name: &'static str,
    role: Role,
    /// All values, by the names they have in the file.
    values: &'static [&'static str],
    original: &'static str,
    modern: &'static str,
}

const TABLE: &[Row] = &[
    // The shipped game knows only screens of 4 to 3. On a wider one this shows more at the sides; off, they stay black.
    Row { setting: Setting::Wide, name: "wide", role: Role::Presentation, values: &["off", "on"], original: "off", modern: "on" },
    Row {
        setting: Setting::PictureRate,
        name: "picture_rate",
        role: Role::Presentation,
        values: &["25", "30", "60", "120", "144", "165", "240", "320", "screen", "unlimited"],
        original: "25",
        modern: "screen",
    },
    // "playstation": battles in 512 x 256 points and 32 steps of each colour with a pattern over it, and pictures that are not smoothed.
    // Letters and instruments stay sharp. It wins over smooth edges.
    Row { setting: Setting::Points, name: "points", role: Role::Presentation, values: &["fine", "playstation"], original: "fine", modern: "fine" },
    // Letters have shades at their edges, which a large screen smears. "hard": each point is letter or not.
    Row { setting: Setting::Letters, name: "letters", role: Role::Presentation, values: &["soft", "hard"], original: "soft", modern: "hard" },
    // The painted boards of the menus and the instruments of a battle, a third as large as a screen of today shows them. "sharp": the menus
    // are drawn anew with clean edges, the instruments show the points of the files without a blur.
    Row { setting: Setting::Drawings, name: "drawings", role: Role::Presentation, values: &["soft", "sharp"], original: "soft", modern: "sharp" },
    // The edges of the ground and of all things go in steps from point to point in the shipped game.
    Row { setting: Setting::Edges, name: "edges", role: Role::Presentation, values: &["rough", "smooth"], original: "rough", modern: "smooth" },
    // Far hills fade into the colour of the sky. The version for the PC added that; the one for the PlayStation has none.
    Row { setting: Setting::Haze, name: "haze", role: Role::Presentation, values: &["off", "on"], original: "on", modern: "off" },
    // The version for the PlayStation has three coloured lamps and a light everywhere, other ones in every mission: pigs have a bright and
    // a dark side. The one for the PC still has the numbers of them, but lights everything alike and makes all pictures lighter.
    Row { setting: Setting::Light, name: "light", role: Role::Presentation, values: &["pc", "playstation"], original: "pc", modern: "playstation" },
    // Right before the eye the shipped game does not divide the ground by its distance. There it does not fit what stands on it.
    Row { setting: Setting::NearGround, name: "near_ground", role: Role::Presentation, values: &["flat", "true"], original: "flat", modern: "true" },
    // A tile of the ground has 32 x 32 points, which a large screen stretches a lot. On: they are made four times as fine when a battle is loaded, with
    // blades of grass and small stones that the files are too small for. "painted": they are painted anew after the game's own.
    Row { setting: Setting::FineGround, name: "fine_ground", role: Role::Presentation, values: &["off", "on", "painted"], original: "off", modern: "painted" },
    // The pigs are made anew from the files when they are first needed: rounder, and with clothes drawn finer. "light": for weaker PCs. "auto": what suits this one.
    Row { setting: Setting::FinePigs, name: "fine_pigs", role: Role::Presentation, values: &["off", "light", "full", "auto"], original: "off", modern: "auto" },
    // The shipped game stretches the letters of its texts and some pictures on the map of the war by a pixel, which makes them soft, and
    // in the German game a name runs over the edge of that map. Its box for messages leaves out the letters of the languages, and the health
    // of all sides stays in it when a long message was there some time before. Long names of pigs lose a letter at the edge of the screen.
    Row { setting: Setting::TidyPages, name: "tidy_pages", role: Role::Presentation, values: &["off", "on"], original: "off", modern: "on" },
    // If more than two pigs fall in the last mission although it is won, the shipped game goes on to the choice of levels for several players,
    // and the campaign cannot be played any more. With this the page of the squad comes instead, and the last mission can be fought
    // again.
    Row { setting: Setting::LastMissionAgain, name: "last_mission_again", role: Role::Game, values: &["off", "on"], original: "off", modern: "on" },
    // Repairs of what ends or freezes the shipped game. They are on in both styles: nobody wants to lose an evening to them.
    // The first counts only without the one above: the main menu comes when the campaign is over that way, and not the choice of levels for
    // several players, on which only the way back leads anywhere.
    Row { setting: Setting::CampaignEnds, name: "campaign_ends", role: Role::Game, values: &["off", "on"], original: "on", modern: "on" },
    // The training camp has failed when its only pig is dead. The shipped game looks for the next one for ever, but hardly lets that happen: hits,
    // mines and the edge of the map do not kill there.
    Row { setting: Setting::CampEnds, name: "camp_ends", role: Role::Game, values: &["off", "on"], original: "on", modern: "on" },
    // Where the shipped game takes hold of something that is not there, as a gun or a vehicle, it stops with a fault. On: nothing happens there.
    // Off: the battle ends and a message names the place.
    Row { setting: Setting::NothingStops, name: "nothing_stops", role: Role::Game, values: &["off", "on"], original: "on", modern: "on" },
    // The shipped game plays its films as loud as they are, whatever volume the player has chosen for everything.
    Row { setting: Setting::FilmVolume, name: "film_volume", role: Role::Presentation, values: &["full", "chosen"], original: "full", modern: "chosen" },
    // The shipped game turns its music down less than speech when the player chooses a lower volume, does not stop it in a pause, and plays
    // the piece behind the ordered one, too.
    Row { setting: Setting::Music, name: "music", role: Role::Presentation, values: &["shipped", "chosen"], original: "shipped", modern: "chosen" },
    // While somebody speaks the shipped game takes a quarter from the sounds, but nothing from the music.
    Row { setting: Setting::MusicUnderSpeech, name: "music_under_speech", role: Role::Presentation, values: &["as_loud", "softer"], original: "as_loud", modern: "softer" },
    // The menu offers mono, stereo and surround, and the shipped game plays surround like stereo. "real": what comes from a place is heard
    // from there, by all speakers of a device with six or eight channels. With two, what is behind plays on both with one side inverted, as in
    // the version for the PlayStation; a receiver with a decoder for that plays it from behind.
    Row { setting: Setting::Surround, name: "surround", role: Role::Presentation, values: &["as_shipped", "real"], original: "as_shipped", modern: "real" },
    // In the shipped German game the name of a recruit has no room from the tenth on and wipes out its face: they all get the first one.
    Row { setting: Setting::RecruitFaces, name: "recruit_faces", role: Role::Presentation, values: &["lost", "kept"], original: "lost", modern: "kept" },
    // The right one of the four buttons of a pad, B or the circle. It opens the menu of weapons, and on every page the shipped game takes it
    // for a yes. "no": it goes back, closes, and answers questions with no. The battle gets the game's own keys either way.
    Row { setting: Setting::RightButton, name: "right_button", role: Role::Presentation, values: &["yes", "no"], original: "yes", modern: "no" },
    // In the version for the PlayStation a bar in the menus names the button for a help, which says what the buttons do on that page. The one
    // for the PC still has all of it, but nothing ever switches it on.
    Row { setting: Setting::Help, name: "help", role: Role::Presentation, values: &["off", "on"], original: "off", modern: "on" },
    // The texts of the training camp name keys of the keyboard. "pad": buttons of the pad that is plugged in, if there is one.
    Row { setting: Setting::Prompts, name: "prompts", role: Role::Presentation, values: &["keys", "pad"], original: "keys", modern: "pad" },
    // The computer's pigs plan a way before they walk. The shipped game asks the wrong way round whether the end of it is on the map, and so
    // never finds any.
    Row { setting: Setting::ComputersWalk, name: "computers_walk", role: Role::Game, values: &["off", "on"], original: "off", modern: "on" },
    // How fast the boards of the menus swing. The shipped game means 25 steps a second, but takes as many as the PC can. The European version
    // for the PlayStation makes 50. The picture itself always has as many moments in between as the screen shows.
    Row { setting: Setting::MenuSpeed, name: "menu_speed", role: Role::Presentation, values: &["meant", "playstation", "60"], original: "meant", modern: "60" },
    // The menu of the pause gets the keys with the next step of the battle, up to 40 ms later, or with the next picture.
    Row { setting: Setting::PauseMenu, name: "pause_menu", role: Role::Presentation, values: &["in_steps", "at_once"], original: "in_steps", modern: "at_once" },
    // In the shipped game a battle goes on, and the turn runs out, while another window is in front.
    Row { setting: Setting::InBackground, name: "in_background", role: Role::Presentation, values: &["goes_on", "stands_still"], original: "goes_on", modern: "stands_still" },
    Row { setting: Setting::WindowMode, name: "window", role: Role::Machine, values: &["window", "borderless"], original: "window", modern: "window" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Original,
    Modern,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// For each row of the table the number of its value.
    chosen: Vec<usize>,
    /// The last mix that was no preset, to come back to.
    own: Option<Vec<usize>>,
}

/// Before the names of the kept mix in the file.
const OWN: &str = "own.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    UnknownSetting(String),
    UnknownValue { name: String, value: String },
    /// A line that is not `name = value`.
    Line(String),
    Twice(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::UnknownSetting(name) => write!(f, "there is no setting \"{name}\""),
            Error::UnknownValue { name, value } => write!(f, "\"{value}\" is no value for \"{name}\""),
            Error::Line(line) => write!(f, "not understood: \"{line}\""),
            Error::Twice(name) => write!(f, "\"{name}\" is there twice"),
        }
    }
}

impl std::error::Error for Error {}

impl Setting {
    pub fn all() -> impl Iterator<Item = Setting> {
        TABLE.iter().map(|row| row.setting)
    }

    fn place(self) -> usize {
        TABLE.iter().position(|row| row.setting == self).expect("a test makes sure that every setting has its row")
    }

    pub fn name(self) -> &'static str {
        TABLE[self.place()].name
    }

    pub fn role(self) -> Role {
        TABLE[self.place()].role
    }

    pub fn values(self) -> &'static [&'static str] {
        TABLE[self.place()].values
    }
}

fn value_number(row: &Row, value: &str) -> Option<usize> {
    row.values.iter().position(|v| *v == value)
}

fn known(row: &Row, value: &str) -> Result<usize, Error> {
    value_number(row, value).ok_or_else(|| Error::UnknownValue { name: row.name.to_string(), value: value.to_string() })
}

impl Settings {
    /// `None` for [`Preset::Custom`], which has no values of its own.
    pub fn of(preset: Preset) -> Option<Settings> {
        let pick = |row: &Row| match preset {
            Preset::Original => Some(row.original),
            Preset::Modern => Some(row.modern),
            Preset::Custom => None,
        };
        let chosen = TABLE.iter().map(|row| value_number(row, pick(row)?)).collect::<Option<_>>()?;
        Some(Settings { chosen, own: None })
    }

    /// The preset these settings are. What belongs to the PC does not count.
    pub fn preset(&self) -> Preset {
        let is = |preset: Preset| {
            let of = Settings::of(preset).expect("not Custom");
            TABLE.iter().enumerate().all(|(i, row)| row.role == Role::Machine || self.chosen[i] == of.chosen[i])
        };
        [Preset::Original, Preset::Modern].into_iter().find(|p| is(*p)).unwrap_or(Preset::Custom)
    }

    /// Whether there is a mix of one's own to choose.
    pub fn has_own(&self) -> bool {
        self.own.is_some()
    }

    /// Takes over a preset or the kept mix, if there is one, and leaves alone what belongs to the PC.
    pub fn choose(&mut self, preset: Preset) {
        let Some(new) = Settings::of(preset).map(|new| new.chosen).or_else(|| self.own.clone()) else { return };
        for (i, row) in TABLE.iter().enumerate().filter(|(_, row)| row.role != Role::Machine) {
            debug_assert_eq!(row.setting.place(), i);
            self.chosen[i] = new[i];
        }
    }

    pub fn get(&self, setting: Setting) -> &'static str {
        let i = setting.place();
        TABLE[i].values[self.chosen[i]]
    }

    pub fn is_on(&self, setting: Setting) -> bool {
        assert_eq!(setting.values(), ["off", "on"], "{setting:?} is no switch");
        self.get(setting) == "on"
    }

    pub fn set(&mut self, setting: Setting, value: &str) -> Result<(), Error> {
        let i = setting.place();
        self.chosen[i] = known(&TABLE[i], value)?;
        self.keep_own();
        Ok(())
    }

    /// A file that an older program has written does not name the newest settings. If all it names is as in Original, they are, too: whoever plays that
    /// has not asked for anything new. A file with a few lines that somebody has typed says nothing about the rest.
    fn complete(&mut self, is_named: impl Fn(usize) -> bool) {
        let original = Settings::of(Preset::Original).expect("not Custom").chosen;
        let styled: Vec<usize> = (0..TABLE.len()).filter(|&place| TABLE[place].role != Role::Machine).collect();
        let named = || styled.iter().filter(|&&place| is_named(place));
        if named().count() * 2 > styled.len() && named().all(|&place| self.chosen[place] == original[place]) {
            styled.iter().filter(|&&place| !is_named(place)).for_each(|&place| self.chosen[place] = original[place]);
        }
    }

    fn keep_own(&mut self) {
        if self.preset() == Preset::Custom {
            self.own = Some(self.chosen.clone());
        }
    }

    /// As lines `name = value`, then the kept mix if it is not chosen now.
    pub fn write(&self) -> String {
        let lines = |before: &str, values: &[usize], wanted: fn(&Row) -> bool| -> String {
            let rows = TABLE.iter().zip(values).filter(|(row, _)| wanted(row));
            rows.map(|(row, &value)| format!("{before}{} = {}\n", row.name, row.values[value])).collect()
        };
        let own = self.own.as_ref().filter(|_| self.preset() != Preset::Custom);
        lines("", &self.chosen, |_| true) + &own.map(|own| lines(OWN, own, |row| row.role != Role::Machine)).unwrap_or_default()
    }

    /// Changes what the text names and leaves the rest. Empty lines and lines with `#` do not count. What it does not understand, a word
    /// of a newer program or a slip of somebody's hand, changes nothing and comes back: it must not keep anybody from playing.
    #[must_use]
    pub fn read(&mut self, text: &str) -> Vec<Error> {
        let mut new = self.clone();
        let (mut seen, mut left_out) = (Vec::new(), Vec::new());
        let understood = |line: &str| {
            let (name, value) = line.split_once('=').ok_or_else(|| Error::Line(line.to_string()))?;
            let name = name.trim();
            let (is_own, short) = name.strip_prefix(OWN).map_or((false, name), |short| (true, short));
            let place = TABLE.iter().position(|row| row.name == short).ok_or_else(|| Error::UnknownSetting(name.to_string()))?;
            Ok((is_own, place, known(&TABLE[place], value.trim())?))
        };
        // Some editors on Windows put a mark before the first line.
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (is_own, place, value) = match understood(line) {
                Ok(what) => what,
                Err(error) => {
                    left_out.push(error);
                    continue;
                }
            };
            if seen.contains(&(is_own, place)) {
                left_out.push(Error::Twice(TABLE[place].name.to_string()));
                continue;
            }
            seen.push((is_own, place));
            // What the kept mix does not name, as a setting that is newer than the file, is as in Modern.
            let values = if is_own { new.own.get_or_insert_with(|| Settings::of(Preset::Modern).expect("not Custom").chosen) } else { &mut new.chosen };
            values[place] = value;
        }
        new.complete(|place| seen.contains(&(false, place)));
        new.keep_own();
        *self = new;
        left_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original() -> Settings {
        Settings::of(Preset::Original).expect("every value of the preset is a value of its setting")
    }

    fn modern() -> Settings {
        Settings::of(Preset::Modern).expect("every value of the preset is a value of its setting")
    }

    #[test]
    fn the_table_is_whole() {
        // A new setting makes this match incomplete, so that nobody forgets its row.
        let listed = |s: Setting| match s {
            Setting::Wide | Setting::Prompts | Setting::PictureRate | Setting::Haze | Setting::Light | Setting::NearGround | Setting::FineGround | Setting::FinePigs | Setting::TidyPages | Setting::LastMissionAgain | Setting::CampaignEnds | Setting::CampEnds | Setting::NothingStops | Setting::FilmVolume | Setting::Music | Setting::MusicUnderSpeech | Setting::RecruitFaces | Setting::RightButton | Setting::Help | Setting::MenuSpeed | Setting::ComputersWalk | Setting::InBackground | Setting::PauseMenu | Setting::WindowMode | Setting::Points | Setting::Edges | Setting::Surround | Setting::Letters | Setting::Drawings => TABLE.iter().filter(|row| row.setting == s).count(),
        };
        for (i, row) in TABLE.iter().enumerate() {
            assert_eq!(listed(row.setting), 1, "{}", row.name);
            assert_eq!(TABLE.iter().filter(|other| other.name == row.name).count(), 1, "{}", row.name);
            assert_eq!(row.setting.place(), i);
            assert!(row.values.len() > 1);
            assert!(row.role != Role::Machine || row.original == row.modern, "{}: a preset must not touch it", row.name);
        }
        assert_eq!((original().chosen.len(), modern().chosen.len()), (TABLE.len(), TABLE.len()));
    }

    #[test]
    fn presets() {
        assert_eq!((original().preset(), modern().preset()), (Preset::Original, Preset::Modern));
        let mut s = original();
        s.set(Setting::WindowMode, "borderless").unwrap();
        assert_eq!(s.preset(), Preset::Original, "the PC's own settings do not count");
        s.set(Setting::Wide, "on").unwrap();
        assert_eq!(s.preset(), Preset::Custom);
        s.choose(Preset::Modern);
        assert_eq!((s.preset(), s.get(Setting::WindowMode)), (Preset::Modern, "borderless"));
    }

    #[test]
    fn a_mix_is_kept_while_a_preset_is_chosen_and_in_the_file() {
        let mut s = modern();
        s.choose(Preset::Custom);
        assert_eq!((s.has_own(), s.preset()), (false, Preset::Modern), "there is none yet");
        s.set(Setting::Haze, "on").unwrap();
        s.set(Setting::PictureRate, "60").unwrap();
        s.choose(Preset::Original);
        s.set(Setting::WindowMode, "borderless").unwrap();
        s.choose(Preset::Modern);
        let mut read = original();
        assert_eq!(read.read(&s.write()), []);
        for mut s in [s, read] {
            assert_eq!((s.preset(), s.is_on(Setting::Haze)), (Preset::Modern, false));
            s.choose(Preset::Custom);
            assert_eq!((s.preset(), s.is_on(Setting::Haze), s.get(Setting::PictureRate)), (Preset::Custom, true, "60"));
            assert_eq!(s.get(Setting::WindowMode), "borderless", "that is the PC's");
        }
    }

    #[test]
    fn text_and_back() {
        let mut s = original();
        assert_eq!(s.read(&modern().write()), []);
        assert_eq!(s, modern());
        assert_eq!(s.read("\u{feff}# mine\n\n picture_rate=60 \n"), []);
        assert_eq!((s.get(Setting::PictureRate), s.is_on(Setting::Wide)), ("60", true));
    }

    #[test]
    fn what_is_not_understood_is_left_out_and_the_rest_counts() {
        for bad in ["picture_rate = 61", "speed = 3", "own.speed = 3", "picture_rate", "= 3", "=", "\0\u{fffd}", "window = window\nwindow = borderless"] {
            let mut s = modern();
            assert_eq!(s.read(&format!("{bad}\nhaze = on")).len(), 1, "{bad}");
            assert!(s.is_on(Setting::Haze), "{bad}");
            assert_eq!((s.get(Setting::PictureRate), s.get(Setting::WindowMode)), ("screen", "window"), "{bad}");
        }
    }

    #[test]
    fn a_file_older_than_a_setting_keeps_its_style() {
        let without = |settings: &Settings| -> String { settings.write().lines().filter(|line| !line.contains("fine_ground")).map(|line| format!("{line}\n")).collect() };
        for preset in [Preset::Original, Preset::Modern] {
            let mut settings = Settings::of(Preset::Modern).unwrap();
            assert_eq!(settings.read(&without(&Settings::of(preset).unwrap())), []);
            assert_eq!((settings.preset(), settings.get(Setting::FineGround)), (preset, if preset == Preset::Modern { "painted" } else { "off" }));
        }
        // A mix of one's own gets what is new, as before, and a few lines leave the rest alone.
        let mut own = Settings::of(Preset::Original).unwrap();
        own.set(Setting::Wide, "on").unwrap();
        for text in [without(&own), "wide = off\n".to_string()] {
            let mut settings = Settings::of(Preset::Modern).unwrap();
            assert_eq!(settings.read(&text), []);
            assert_eq!((settings.preset(), settings.get(Setting::FineGround)), (Preset::Custom, "painted"));
        }
    }
}
