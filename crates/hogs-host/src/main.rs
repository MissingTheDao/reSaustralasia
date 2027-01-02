//! The program. It reads the settings and the game's files, opens the window and lets one play. Recorded battles can be watched, and
//! single pictures of them be written into files without a window.

// A player's program on Windows opens no console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hogs_formats::ground::Ground;
use hogs_formats::objects::read_objects;
use hogs_formats::Folder;
use hogs_host::background::{memory, memory_of_card, Brush};
use hogs_host::app::{looks, nobody, own_folder, since_1970, write_ppm, App, First};
use hogs_host::first_start::{self, ask_for_game, Before, End};
use hogs_host::journal;
use hogs_host::meeting;
use hogs_host::menus::Leads;
use hogs_host::own::Own;
use hogs_host::pads::Pads;
use hogs_host::picture_rate::{Limiter, PictureRate};
use hogs_host::play::play_back;
use hogs_host::recording::{note, Replay, Stop};
use hogs_host::script::Script;
use hogs_host::shape::Shape;
use hogs_host::show::{Course, Looks, Player, Show};
use hogs_host::window::{show_trouble, language_of_system, Window};
use hogs_render::scene::finer_pigs::{that_suits, PigDetail};
use hogs_render::hud::art::{set_hard_letters, set_redrawn_pictures};
use hogs_render::hud::text::Texts;
use hogs_render::Screen;
use hogs_settings::{Preset, Setting, Settings};
use hogs_sim::campaign::{is_for_several, Party, CAMPAIGN};
use hogs_sound::Output;
use std::fmt::Display;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: resaustralasia [<folder made by hogs-import>] [options]
  Without a folder the game asks for its files at the first start, and a panel comes before it.
  --launcher             that panel, with a folder, too
  --settings <file>
  --plays <folder>       where battles are written down
  --saves <folder>       where a campaign is kept
  --mission <0 to 25>    a single battle at once: 0 is the training camp, 1 the first mission
  --campaign <0 to 25>   a new campaign from this place on
  --several <map> <pc..> a battle of two to four at once: p is a person, c the computer, the map by its number;
                         pp1 or pp2: with so many pigs each
  --host <address:port>  with --several: the first person sits here and the others at another PC of this home, which comes
  --join <address:port>  to this address (for tests)
  --nation <0 to 5>      of your squad
  --mute
  --replay <file>        watch a battle that was written down
  --pictures <folder> <step,step,...> [--size <width>x<height>]
                         with --replay: no window, only these pictures as files
  --script <folder> <text>
                         a pad of its own is pressed as the text says (for tests)
  --check                only read everything; with --replay: play that battle through without a window
                         and say how it ends";

#[derive(Default)]
struct Options {
    /// None: the program's own folder.
    data: Option<PathBuf>,
    has_launcher: bool,
    settings: Option<PathBuf>,
    plays: Option<PathBuf>,
    saves: Option<PathBuf>,
    first: Option<First>,
    /// Where another PC comes to, or where this one goes.
    host: Option<SocketAddr>,
    join: Option<SocketAddr>,
    nation: usize,
    is_mute: bool,
    replay: Option<PathBuf>,
    pictures: Option<(PathBuf, Vec<u32>)>,
    size: Option<(u32, u32)>,
    script: Option<(PathBuf, String)>,
    checks: bool,
}

fn place(text: &str) -> Option<usize> {
    text.parse().ok().filter(|&place| place < CAMPAIGN.len())
}

fn options() -> Option<Options> {
    let mut args = std::env::args().skip(1).peekable();
    let data = args.next_if(|a| !a.starts_with('-')).map(PathBuf::from);
    let mut options = Options { has_launcher: data.is_none(), data, ..Options::default() };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--settings" => options.settings = Some(args.next()?.into()),
            "--plays" => options.plays = Some(args.next()?.into()),
            "--saves" => options.saves = Some(args.next()?.into()),
            "--mission" => options.first = Some(First::Battle(place(&args.next()?)?)),
            "--campaign" => options.first = Some(First::Campaign(place(&args.next()?)?)),
            "--several" => {
                let map = args.next()?.parse().ok().filter(|&map| is_for_several(map))?;
                let who = args.next()?;
                let pigs = who.chars().last().and_then(|last| last.to_digit(10)).map(|pigs| pigs as usize);
                if pigs.is_some_and(|pigs| !(1..=4).contains(&pigs)) {
                    return None;
                }
                let by_computer: Vec<bool> = who.trim_end_matches(|c: char| c.is_ascii_digit()).chars().map(|who| match who {
                    'p' => Some(false),
                    'c' => Some(true),
                    _ => None,
                }).collect::<Option<_>>()?;
                options.first = Some(First::Several(map, Some(by_computer).filter(|all| Party::PLAYERS.contains(&all.len()))?, pigs));
            }
            "--host" => options.host = Some(args.next()?.parse().ok()?),
            "--join" => (options.join, options.first) = (Some(args.next()?.parse().ok()?), Some(First::Joined)),
            "--nation" => options.nation = args.next()?.parse().ok().filter(|&nation: &usize| nation < 6)?,
            "--launcher" => options.has_launcher = true,
            "--mute" => options.is_mute = true,
            "--replay" => options.replay = Some(args.next()?.into()),
            "--pictures" => {
                let folder = args.next()?.into();
                let steps = args.next()?.split(',').map(|step| step.parse().ok()).collect::<Option<_>>()?;
                options.pictures = Some((folder, steps));
            }
            "--size" => {
                let size = args.next()?;
                let (width, height) = size.split_once('x')?;
                options.size = Some((width.parse().ok().filter(|&n| n > 0)?, height.parse().ok().filter(|&n| n > 0)?));
            }
            "--script" => options.script = Some((args.next()?.into(), args.next()?)),
            "--check" => options.checks = true,
            _ => return None,
        }
    }
    let has_battle = options.host.is_none() || matches!(options.first, Some(First::Several(..)));
    let is_one = options.host.is_none() || options.join.is_none();
    ((options.pictures.is_none() || options.replay.is_some()) && has_battle && is_one).then_some(options)
}

fn main() -> ExitCode {
    let Some(options) = options() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    // Tests look at what is written, and nobody is there to close a box.
    let is_seen = options.script.is_none() && options.pictures.is_none() && !options.checks;
    if is_seen {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |fault| {
            usual(fault);
            journal::note(&format!("FAULT: {fault}"));
            show_trouble(&format!("The game has stopped by a fault of its own. The battle is written down up to here, so that the fault can be found.\n\n{fault}"));
        }));
    }
    if options.pictures.is_none() && !options.checks {
        journal::watch();
    }
    let ended = run(&options);
    journal::rest();
    if options.pictures.is_none() && !options.checks {
        journal::note(if ended.is_ok() { "regular end" } else { "ends with an error" });
    }
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            journal::note(&e.to_string());
            if is_seen {
                show_trouble(&format!("The game cannot go on:\n\n{e}"));
            }
            ExitCode::FAILURE
        }
    }
}

fn in_file<E: Display>(path: &Path) -> impl Fn(E) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn run(options: &Options) -> Result<(), String> {
    let saves = options.saves.clone().map_or_else(own_folder, Ok)?;
    if options.pictures.is_none() && !options.checks {
        journal::keep(&saves.join("logs"), since_1970().as_secs());
        journal::note(&format!("reSaustralasia {} on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
    }
    let mut settings = Settings::of(Preset::Modern).expect("a preset with values");
    // Without a file named by somebody it is the one the game has written, if there is one.
    let settings_file = options.settings.clone().unwrap_or_else(|| saves.join("settings.txt"));
    if options.settings.is_some() || settings_file.exists() {
        match std::fs::read(&settings_file) {
            Ok(text) => settings.read(&String::from_utf8_lossy(&text)).iter().for_each(|e| journal::note(&format!("{}: {e}; left out", settings_file.display()))),
            // The one that somebody names has to be there; without its own the game has the usual ones.
            Err(e) if options.settings.is_some() => return Err(in_file(&settings_file)(e)),
            Err(e) => journal::note(&format!("{}: {e}; the usual settings then", settings_file.display())),
        }
    }
    let data = options.data.clone().map_or_else(|| own_folder().map(|own| own.join("game")), Ok)?;
    if options.checks {
        let (maps, objects) = check_maps(&data.join("maps"))?;
        println!("{maps} maps with {objects} objects, preset {:?}", settings.preset());
        if let Some(file) = &options.replay {
            let recording = std::fs::read(file).map_err(in_file(file))?;
            let (world, steps, stop) = play_back(&Folder(data), &recording, |_, _| {})?;
            println!("{}: {steps} steps, {stop:?}, state {:08x}", file.display(), note(&world));
            return if stop == Stop::End { Ok(()) } else { Err("it has gone another way".into()) };
        }
        return Ok(());
    }
    if options.data.is_none() {
        first_start::take_back(&data);
    }
    let has_game = || data.join("maps").is_dir();
    if !has_game() && (options.data.is_some() || options.pictures.is_some()) {
        return Err(format!("The files of the game are not in {}. hogs-import makes that folder from an installed game.", data.display()));
    }
    let files = Folder(data.clone());
    let recording = options.replay.as_ref().map(|file| std::fs::read(file).map_err(in_file(file))).transpose()?;
    if let (Some(recording), Some((folder, steps))) = (&recording, &options.pictures) {
        return write_pictures(&files, recording, folder, steps, options.size.unwrap_or((1280, 960)), looks(&settings, Some(PigDetail::Full)), &settings);
    }
    let line = match (options.host, options.join) {
        (Some(address), _) => Some(meeting::host(address)?),
        (None, Some(address)) => Some(meeting::join(address)?),
        (None, None) => None,
    };
    let rate = PictureRate::of(&settings);
    // Whoever says a size wants that one, and only now.
    let (shape_file, asked) = (saves.join("window.txt"), settings.get(Setting::WindowMode));
    let shape = match options.size {
        Some(size) => Shape { size, is_borderless: asked == "borderless", is_maximised: false },
        None => Shape::load(&shape_file, asked),
    };
    let mut window = Window::open(shape)?;
    // SAFETY: no other thread runs yet, and the app drops the screen before the window.
    let mut screen = unsafe { Screen::open(window.handles()?, window.size(), rate == PictureRate::Screen)? };
    journal::note(&format!("{}, {} x {}", screen.card(), window.size().0, window.size().1));
    screen.passed_over.iter().for_each(|why| journal::note(&format!("not used: {why}")));
    let mut pads = Pads::open()?;
    let mut script = options.script.as_ref().map(|(folder, text)| Script::new(text, folder)).transpose()?;
    journal::note(&format!("preset {:?}", settings.preset()));
    if !has_game() {
        let language = language_of_system();
        let before = Before { window: &mut window, screen: &mut screen, pads: &mut pads, script: script.as_mut() };
        if ask_for_game(before, (&data, true), language, false)? != End::Brought {
            return Ok(());
        }
    }
    let suits = {
        let (has_own, kind) = screen.kind_of_card();
        let (own, all) = (memory_of_card(kind), memory());
        let suits = that_suits(has_own, own, all);
        let in_mb = |bytes: Option<u64>| bytes.map_or_else(|| "unknown".into(), |bytes| format!("{} MB", bytes >> 20));
        journal::note(&format!("memory {}, the card {} {}: pigs that suit it: {suits:?}", in_mb(all), if has_own { "has its own," } else { "shares it," }, in_mb(own)));
        suits
    };
    let mut app = App {
        help: None,
        brush: Brush::new(Folder(data.clone())),
        suits,
        topic: Default::default(),
        texts: Texts::load(&files)?,
        files: &files,
        game: data.clone(),
        plays: options.plays.clone().map_or_else(|| own_folder().map(|own| own.join("plays")), Ok)?,
        own: Own::load(&saves.join("player.txt")),
        saves,
        page_clock: Default::default(),
        mouse_at: [0.0; 2],
        // Until a key or a pad is used.
        has_mouse: true,
        help_place: None,
        page_of: None,
        is_closed: false,
        line,
        dark_since: None,
        sound: None,
        screen,
        settings,
        settings_file,
        pads,
        script,
        limiter: Limiter::new(rate),
        output: if options.is_mute { Output::None } else { Output::Device },
        window,
    };
    app.take_over()?;
    let end = match &recording {
        Some(recording) => {
            let (beginning, replay) = Replay::read(recording).map_err(|stop| format!("{stop:?}"))?;
            app.watch(&beginning, Player::Recording(replay), &mut None).map(|_| ())
        }
        None => loop {
            let leads = if options.has_launcher && options.first.is_none() { app.launcher()? } else { Leads::ToGame };
            match leads {
                Leads::ToGame => break app.run(options.first.clone().unwrap_or(First::Menus), options.nation),
                Leads::Out => break Ok(()),
                // The next round has everything of the new files.
                Leads::ToFiles => {
                    app.ask_for_other_files((&data, options.data.is_none()))?;
                    if app.is_closed {
                        break Ok(());
                    }
                }
            }
        },
    };
    if options.size.is_none() {
        app.window.shape().save(&shape_file, app.settings.get(Setting::WindowMode)).unwrap_or_else(|e| journal::note(&e.to_string()));
    }
    end
}

/// Plays a recording without a window and keeps the pictures after these steps.
fn write_pictures(files: &Folder, recording: &[u8], folder: &Path, steps: &[u32], size: (u32, u32), looks: Looks, settings: &Settings) -> Result<(), String> {
    let (beginning, replay) = Replay::read(recording).map_err(|stop| format!("{stop:?}"))?;
    let mut screen = Screen::hidden(size)?;
    screen.keep_shape(!settings.is_on(Setting::Wide));
    screen.smooth_edges(settings.get(Setting::Edges) == "smooth");
    set_hard_letters(settings.get(Setting::Letters) == "hard");
    set_redrawn_pictures(settings.get(Setting::Drawings) == "sharp");
    screen.make_coarse(looks.is_coarse);
    println!("{}, {} x {}, nobody sees it", screen.card(), size.0, size.1);
    let mut show = Show::begin(&mut screen, files, &beginning, Player::Recording(replay), None, Output::None, looks)?;
    show.finish_painting(&mut screen, files, &looks)?;
    let last = steps.iter().copied().max().unwrap_or(0);
    for step in 1..=last {
        let (course, _) = show.step(&nobody())?;
        if let Course::RanOut(stop) = course {
            return Err(format!("step {step}: the recording can not be played on: {stop:?}"));
        }
        if steps.contains(&step) {
            // How long a picture takes: the mean of many, each at another moment between the two steps.
            const MANY: u32 = 500;
            let start = std::time::Instant::now();
            for i in 0..MANY {
                show.draw(&mut screen, i as f32 / MANY as f32)?;
                screen.show(i + 1 == MANY)?;
            }
            println!("{:.0} pictures a second", f64::from(MANY) / start.elapsed().as_secs_f64());
            show.draw(&mut screen, 1.0)?;
            let image = screen.show(true)?.ok_or("the picture did not come back")?;
            let file = folder.join(format!("{step:06}.ppm"));
            write_ppm(&file, &image)?;
            println!("step {step}: turn {}, {:?}, {}", show.world.battle.turn, show.world.stage.state, file.display());
        }
    }
    Ok(())
}

fn check_maps(folder: &Path) -> Result<(usize, usize), String> {
    let (mut maps, mut objects) = (0, 0);
    for entry in std::fs::read_dir(folder).map_err(in_file(folder))? {
        let path = entry.map_err(in_file(folder))?.path();
        if path.extension().is_none_or(|e| e != "pog") {
            continue;
        }
        objects += read_objects(&std::fs::read(&path).map_err(in_file(&path))?).map_err(in_file(&path))?.len();
        let ground = path.with_extension("pmg");
        Ground::read(&std::fs::read(&ground).map_err(in_file(&ground))?, 16).map_err(in_file(&ground))?;
        maps += 1;
    }
    if maps == 0 { Err(format!("{}: no maps", folder.display())) } else { Ok((maps, objects)) }
}
