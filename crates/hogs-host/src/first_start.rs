//! Where the files of the game come from. They belong to whoever has bought it, so the first start asks for them: the program
//! from GOG that installs the game, or the folder in which it is installed. It is checked and copied, and nothing is sent anywhere.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use hogs_importer::{Error, Installation};
use hogs_render::Screen;
use hogs_sim::stage::keys;

use crate::app::write_ppm;
use crate::choices::Language;
use crate::journal;
use crate::mouse::Mouse;
use crate::pad::{self, Bindings};
use crate::pads::Pads;
use crate::script::Script;
use crate::plain_art::{height, Easel, BLUE, BRASS, DARK, GREEN, GREY, SCREEN, WHITE};
use crate::picture_rate::{Limiter, PictureRate};
use crate::window::Window;

/// German and English.
type Words = [&'static str; 2];

const INSTALLER: Words = ["Programm", "Program"];
const FOLDER: Words = ["Ordner", "Folder"];
const LEAVE: Words = ["Beenden", "Quit"];
const BACK: Words = ["Zurück", "Back"];

/// What stands on the board, the first line larger.
const ASKS: [Words; 5] = [
    ["Wo ist dein Spiel?", "Where is your game?"],
    ["Wähle das Programm setup_hogs_of_war", "Choose the program setup_hogs_of_war"],
    ["von GOG oder den Ordner des Spiels.", "from GOG or the folder of the game."],
    ["Die Dateien werden einmal kopiert,", "The files are copied once,"],
    ["nichts wird verschickt.", "nothing is sent anywhere."],
];
const WORKS: [Words; 3] = [
    ["Einen Moment ...", "One moment ..."],
    ["Die Dateien werden geprüft und kopiert.", "The files are checked and copied."],
    ["", ""],
];

/// What went wrong, in words for a player. The rest stands in the console.
fn trouble(error: &Error) -> [Words; 3] {
    match error {
        Error::Missing(_) => [
            ["Das ist er nicht", "This is not it"],
            ["In diesem Ordner ist kein Frontschweine.", "Hogs of War is not in this folder."],
            ["Suche den mit der Datei warhogs_.exe.", "Look for the one with warhogs_.exe."],
        ],
        Error::Changed { .. } | Error::MixedLanguages | Error::SameName(_) => [
            ["Dieses Spiel wurde verändert", "This game was changed"],
            ["Vielleicht durch HogsFix. Nimm stattdessen", "Perhaps by HogsFix. Take the program"],
            ["das Programm setup_hogs_of_war von GOG.", "setup_hogs_of_war from GOG instead."],
        ],
        Error::OtherLanguage => [
            ["Eine andere Sprache", "Another language"],
            ["Noch geht nur das Spiel auf deutsch", "So far only the game in German"],
            ["oder englisch, unverändert.", "or English works, unchanged."],
        ],
        Error::UnknownInstaller => [
            ["Dieses Programm ist unbekannt", "This program is not known"],
            ["Bekannt ist setup_hogs_of_war 2.0.0.6,", "Known is setup_hogs_of_war 2.0.0.6,"],
            ["deutsch und englisch, von GOG.", "German and English, from GOG."],
        ],
        Error::NoInstaller => [
            ["Das ist es nicht", "This is not it"],
            ["Es muss setup_hogs_of_war von GOG sein,", "It must be setup_hogs_of_war from GOG,"],
            ["auf deutsch oder englisch.", "German or English."],
        ],
        Error::File(..) | Error::TargetExists(_) => [
            ["Das ging nicht", "That did not work"],
            ["Lesen oder Schreiben ist gescheitert.", "Reading or writing has failed."],
            ["Ist genug Platz? Es braucht 400 MB.", "Is there room? It takes 400 MB."],
        ],
    }
}

enum State {
    Asks,
    /// The question for the folder is open.
    Waits(Receiver<Option<PathBuf>>),
    Works(Receiver<Result<(), Error>>),
    Failed([Words; 3]),
}

/// Checks the game in a folder, in one below it or in the program that installs it, and copies it to `target`, in place of what was there. That is
/// deleted only if the program has made it, else it gets another name.
fn bring(from: &Path, target: &Path, is_ours: bool) -> Result<(), Error> {
    let new = target.with_extension("new");
    let failed = |path: &Path| { let path = path.to_path_buf(); move |e| Error::File(path, e) };
    if new.exists() {
        std::fs::remove_dir_all(&new).map_err(failed(&new))?;
    }
    if let Some(above) = target.parent() {
        std::fs::create_dir_all(above).map_err(failed(above))?;
    }
    if from.is_file() {
        hogs_importer::unpack(from, &new)?;
    } else {
        let folder = hogs_importer::find(from).unwrap_or_else(|| from.to_path_buf());
        Installation::check(&folder)?.copy_to(&new)?;
    }
    if !target.exists() {
        return std::fs::rename(&new, target).map_err(failed(target));
    }
    let old = if is_ours {
        let aside = aside(target);
        if aside.exists() {
            std::fs::remove_dir_all(&aside).map_err(failed(&aside))?;
        }
        aside
    } else {
        (1..).map(|n| target.with_extension(format!("old{n}"))).find(|old| old.symlink_metadata().is_err()).expect("there are enough numbers")
    };
    // The old ones go only after the new ones are in place: at any moment one of both is whole.
    std::fs::rename(target, &old).map_err(failed(target))?;
    if let Err(e) = std::fs::rename(&new, target) {
        let _ = std::fs::rename(&old, target);
        return Err(failed(target)(e));
    }
    if is_ours {
        std::fs::remove_dir_all(&old).unwrap_or_else(|e| journal::note(&format!("{} stays: {e}", old.display())));
    }
    Ok(())
}

/// Where the old files wait while new ones take their place.
fn aside(target: &Path) -> PathBuf {
    target.with_extension("before")
}

/// If the program was stopped between the two, the old files come back.
pub fn take_back(target: &Path) {
    let aside = aside(target);
    if !target.exists() && aside.exists() {
        std::fs::rename(&aside, target).unwrap_or_else(|e| journal::note(&format!("{}: {e}", aside.display())));
    }
}

/// How it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The files are there now.
    Brought,
    /// The player wants to leave, or went back.
    Left,
    /// The window was closed.
    Closed,
}

/// What the question needs of the program, which has nothing else yet.
pub struct Before<'a> {
    pub window: &'a mut Window,
    pub screen: &'a mut Screen,
    pub pads: &'a mut Pads,
    pub script: Option<&'a mut Script>,
}

/// `target`: where they go, and whether the program has made what lies there. `has_game`: files are there already, and others may take their place.
pub fn ask_for_game(before: Before, (target, is_ours): (&Path, bool), language: Language, has_game: bool) -> Result<End, String> {
    let Before { window, screen, pads, mut script } = before;
    let mut state = State::Asks;
    let mut limiter = Limiter::new(PictureRate::PerSecond(60));
    // What is held now was meant for whatever was there before.
    let (mut held, mut line, mut shown) = (u32::MAX, 0, None);
    let mut mouse_at = [0.0; 2];
    journal::page("question for the files of the game");
    loop {
        journal::step("asks what has happened");
        let events = window.events();
        if events.close {
            return Ok(End::Closed);
        }
        if events.resized {
            screen.resize(window.size());
        }
        let shot = script.as_mut().and_then(|script| {
            let shot = script.act();
            script.treat(window, screen);
            shot
        });
        pads.poll();
        let now = pad::read(&pads.take(window.is_active()), &Bindings::CONSOLE.with_no(), false).0;
        let pressed = now & !std::mem::replace(&mut held, now);
        let mouse = script.as_mut().map(|script| script.take_mouse()).filter(Mouse::is_used).unwrap_or(events.mouse);
        if mouse.has_moved {
            mouse_at = screen.in_picture(mouse.at);
        }
        if mouse.is_used() {
            window.show_pointer(true);
        }
        let mut chosen = events.dropped.or_else(|| script.as_mut().and_then(|script| script.take_dropped()));
        state = match state {
            // Whoever comes back to the page without an answer is not kept waiting: some systems never give one.
            State::Waits(_) if mouse.chose || pressed != 0 => State::Asks,
            State::Waits(answer) => match answer.try_recv() {
                Ok(folder) => {
                    journal::note(if folder.is_some() { "something was chosen" } else { "nothing was chosen" });
                    chosen = folder.or(chosen);
                    State::Asks
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => State::Asks,
                Err(_) => State::Waits(answer),
            },
            State::Works(done) => match done.try_recv() {
                Ok(Ok(())) => return Ok(End::Brought),
                Ok(Err(e)) => {
                    journal::note(&e.to_string());
                    State::Failed(trouble(&e))
                }
                Err(_) => State::Works(done),
            },
            other => other,
        };
        let is_free = matches!(state, State::Asks | State::Failed(_));
        if let Some(folder) = chosen.filter(|_| is_free) {
            let ((tell, done), target) = (channel(), target.to_path_buf());
            std::thread::spawn(move || tell.send(bring(&folder, &target, is_ours)));
            state = State::Works(done);
        } else if is_free {
            if pressed & (keys::LEFT | keys::RIGHT) != 0 {
                let step = if pressed & keys::LEFT != 0 { 2 } else { 1 };
                line = (line + step) % 3;
            }
            let button = button_at(Easel::on_screen(screen.size(), mouse_at));
            if let Some(button) = button.filter(|_| mouse.has_moved) {
                line = button;
            }
            let accepts = pressed & keys::ACTION != 0 || mouse.chose && button.is_some();
            if pressed & keys::PUT_AWAY != 0 || mouse.refused || accepts && line == 2 {
                return Ok(End::Left);
            }
            if accepts {
                journal::note(if line == 0 { "asks for a program" } else { "asks for a folder" });
                state = State::Waits(if line == 0 { window.ask_for_program() } else { window.ask_for_folder() });
            }
        }
        let words: Vec<Words> = match &state {
            State::Asks | State::Waits(_) => ASKS.to_vec(),
            State::Works(_) => WORKS.to_vec(),
            State::Failed(words) => words.to_vec(),
        };
        let buttons = if matches!(state, State::Works(_)) { None } else { Some([INSTALLER, FOLDER, if has_game { BACK } else { LEAVE }]) };
        let look = (screen.size(), words, buttons, line);
        if shown.as_ref() != Some(&look) {
            let picture = draw(&look.1, look.2, line, language, look.0);
            screen.set_still((picture.size.0 as u32, picture.size.1 as u32), &picture.pixels)?;
            shown = Some(look);
        }
        screen.draw_still();
        limiter.wait();
        journal::step("shows the picture");
        let image = screen.show(shot.is_some())?;
        journal::picture();
        if let Some((file, image)) = shot.zip(image) {
            write_ppm(&file, &image)?;
        }
    }
}

fn button_place(button: usize) -> [f32; 4] {
    [180.0 + 375.0 * button as f32, 760.0, 330.0, 96.0]
}

fn button_at([x, y]: [f32; 2]) -> Option<usize> {
    (0..3).find(|&button| {
        let [left, top, width, height] = button_place(button);
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    })
}

fn draw(words: &[Words], buttons: Option<[Words; 3]>, line: usize, language: Language, window: (u32, u32)) -> crate::pictures::Picture {
    const MIDDLE: f32 = SCREEN[0] / 2.0;
    let mut easel = Easel::new(window);
    for x in [430.0, 980.0] {
        easel.board([x, -20.0, 34.0, 140.0], 4.0, GREEN);
    }
    easel.board([330.0, 100.0, 780.0, 130.0], 20.0, BRASS);
    easel.board([356.0, 122.0, 728.0, 86.0], 10.0, BLUE);
    easel.write("reSaustralasia", [MIDDLE, 138.0], 5.2, WHITE);
    easel.board([110.0, 290.0, 1220.0, 650.0], 30.0, GREEN);
    easel.board([145.0, 325.0, 1150.0, 580.0], 20.0, BRASS);
    easel.board([180.0, 360.0, 1080.0, 350.0], 8.0, DARK);
    for (x, y) in [(130.0, 310.0), (1310.0, 310.0), (130.0, 920.0), (1310.0, 920.0)] {
        easel.screw([x, y]);
    }
    let mut y = 392.0;
    for (i, words) in words.iter().enumerate() {
        let (square, colour) = if i == 0 { (5.0, WHITE) } else { (3.7, GREY) };
        easel.write(words[language as usize], [MIDDLE, y], square, colour);
        // The hint about the files stands a little apart.
        y += height(square) + if i == 0 { 28.0 } else if i == 2 { 26.0 } else { 14.0 };
    }
    for (i, button) in buttons.into_iter().flatten().enumerate() {
        let [x, y, width, height] = button_place(i);
        easel.board([x, y, width, height], 22.0, [128, 82, 4]);
        easel.board([x + 18.0, 780.0, 240.0, 56.0], 14.0, DARK);
        easel.write(button[language as usize], [x + 138.0, 790.0], 3.4, if i == line { WHITE } else { GREY });
        easel.disc([x + 294.0, 808.0], 22.0, if i == line { [60, 235, 30] } else { [22, 110, 14] });
    }
    easel.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plain_art::width;

    #[test]
    fn all_words_fit_on_the_board() {
        let troubles = [Error::Missing("maps"), Error::NoInstaller, Error::MixedLanguages, Error::UnknownInstaller, Error::OtherLanguage, Error::TargetExists(PathBuf::new())];
        let boards = [ASKS.to_vec(), WORKS.to_vec()].into_iter().chain(troubles.iter().map(|error| trouble(error).to_vec()));
        for (i, words) in boards.flat_map(|board| board.into_iter().enumerate()) {
            assert!(words.iter().all(|words| width(words, if i == 0 { 5.0 } else { 3.7 }) < 1050.0), "{words:?}");
        }
        assert!([INSTALLER, FOLDER, LEAVE, BACK].iter().flatten().all(|words| width(words, 3.4) < 225.0));
    }

    #[test]
    fn a_folder_without_the_game_changes_nothing() {
        let place = std::env::temp_dir().join(format!("hogs-first-start-{}", std::process::id()));
        std::fs::create_dir_all(place.join("data")).unwrap();
        std::fs::create_dir_all(place.join("empty")).unwrap();
        assert!(matches!(bring(&place.join("empty"), &place.join("data"), true), Err(Error::Missing(_))));
        assert!(place.join("data").exists() && !place.join("data.new").exists());
        // Stopped after the old files were put aside.
        std::fs::rename(place.join("data"), place.join("data.before")).unwrap();
        take_back(&place.join("data"));
        assert!(place.join("data").exists() && !place.join("data.before").exists());
        std::fs::remove_dir_all(place).unwrap();
    }
}
