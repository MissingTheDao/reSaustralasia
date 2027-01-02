//! The program while it has a window: pages, battles, and what lies between them.

use std::cell::Cell;
use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hogs_formats::Files;
use hogs_render::pages::entrance::{Pace, PageClock};
use hogs_render::hud::art::{backdrop, set_hard_letters, set_redrawn_pictures};
use hogs_render::hud::Hud;
use hogs_render::scene::fine::Fineness;
use hogs_render::scene::finer_pigs::PigDetail;
use hogs_render::hud::text::{letters, Letters, Texts};
use hogs_render::pages::help::{Help, Signs, Topic};
use hogs_render::pages::menu::players::{Holder, Owner, Presses};
use hogs_render::pages::menu::sound::{Mode, Settings as SoundSettings};
use hogs_render::pages::menu::{click, ACCEPT, BACK};
use hogs_render::pages::{on_page, Canvas};
use hogs_render::{Around, Image, Screen};
use hogs_settings::{Setting, Settings};
use hogs_sim::faults::{Fault, Repairs};
use hogs_sim::campaign::{is_for_several, map_name, Choice, Party, CAMPAIGN};
use hogs_sim::war::{Name, SIDE_NAMES};
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::stage::State;
use hogs_sim::thing::Kind;
use hogs_sim::pig::Pig;
use hogs_sim::turns::squad;
use hogs_sim::world::World;
use hogs_sound::{files_of_battle, Manner, Output, Sound};

use crate::background::{Ahead, Brush, Paper};
use crate::career::{at_place, Left};
use crate::choices::{name_of, Language, Words};
use crate::hands::{Hands, Notice, Plugged};
use crate::first_start::{ask_for_game, Before, End};
use crate::menus::Goes;
use crate::journal;
use crate::line::{Arrival, Line};
use crate::mind::Mind;
use crate::mouse::{Mouse, PauseMouse};
use crate::meeting::Meeting;
use crate::online::{Link, Message, Peer, Trouble, HOST};
use crate::own::Own;
use crate::pad::{self, button, Bindings, Devices};
use crate::pads::{letter_of, Pads};
use crate::pictures::Picture;
use crate::picture_rate::{Limiter, PictureRate};
use crate::recording::{Beginning, Recorder, Replay, Stop};
use crate::rumble::Motors;
use crate::script::Script;
use crate::show::{Course, Looks, Player, Show};
use crate::steps::Steps;
use crate::window::{Events, Window};

/// What is needed all the time. The order matters: what is dropped last has been opened first.
pub struct App<'f> {
    pub files: &'f dyn Files,
    /// Where they lie.
    pub game: PathBuf,
    pub plays: PathBuf,
    /// The folder in which squads are kept.
    pub saves: PathBuf,
    pub screen: Screen,
    /// What the next battle will show is painted before it begins.
    pub brush: Brush,
    /// The finer pigs that suit this PC, unless the player says something else.
    pub suits: Option<PigDetail>,
    pub pads: Pads,
    pub limiter: Limiter,
    pub output: Output,
    /// How the game looks and behaves, and the file it is kept in. After a change: [`App::take_over`].
    pub settings: Settings,
    pub settings_file: PathBuf,
    /// The help of the menus, with its sheet on the graphics card, and what it is about on the page that is shown.
    pub help: Option<(Help, Canvas)>,
    pub topic: Rc<Cell<Option<Topic>>>,
    /// Presses the pad in tests.
    pub script: Option<Script>,
    /// Where the mouse is, in pixels of the picture, and whether it was used last, and not keys or a pad.
    pub mouse_at: [f32; 2],
    pub has_mouse: bool,
    /// Where the help or its sign was drawn, on the page.
    pub help_place: Option<[f32; 4]>,
    /// Of the menus, while no battle is going on.
    pub sound: Option<Sound<'f>>,
    /// While the pages of the squads are shown and everybody has a controller of their own: who holds what, and whose page it is. Nobody: a computer's squad.
    pub page_of: Option<(Hands, Option<usize>)>,
    /// Whether somebody has closed it.
    pub is_closed: bool,
    /// Since when no picture could be shown, once the journal has heard of it.
    pub dark_since: Option<Instant>,
    /// What the player has set in the menus.
    pub own: Own,
    pub texts: Texts,
    pub page_clock: PageClock,
    /// To another PC, until the battle with it begins.
    pub line: Option<(Line, Meeting)>,
    pub window: Window,
}

/// How a battle looks with these settings. The keys are the usual ones.
pub fn looks(settings: &Settings, suits: Option<PigDetail>) -> Looks {
    Looks {
        has_haze: settings.is_on(Setting::Haze),
        is_near_ground_flat: settings.get(Setting::NearGround) == "flat",
        has_lamps: settings.get(Setting::Light) == "playstation",
        ground: match settings.get(Setting::FineGround) {
            "on" => Some(Fineness::Finer),
            "painted" => Some(Fineness::Painted),
            _ => None,
        },
        pigs: match settings.get(Setting::FinePigs) {
            "light" => Some(PigDetail::Light),
            "full" => Some(PigDetail::Full),
            "auto" => suits,
            _ => None,
        },
        is_coarse: settings.get(Setting::Points) == "playstation",
        is_tidy: settings.is_on(Setting::TidyPages),
        bindings: Bindings::CONSOLE,
        has_no: settings.get(Setting::RightButton) == "no",
        names_buttons: settings.get(Setting::Prompts) == "pad",
    }
}

/// The other PC opens its window and its files before it says which battle.
const FOR_A_BEGINNING: Duration = Duration::from_secs(60);
/// Steps of the other PC that may wait here without hurry, and how many more than usual are taken at once to catch up.
const UNDER_WAY: usize = 2;
const MOST_TO_CATCH_UP: usize = 20;

/// What the program begins with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum First {
    Menus,
    /// A single battle, by its place in the campaign.
    Battle(usize),
    /// A single battle of several on this map, with who of them is a computer, and how many pigs each of them has if not as many as usual.
    Several(i32, Vec<bool>, Option<usize>),
    /// The battle that the other PC chooses, see [`App::line`].
    Joined,
    /// A new campaign from this place on.
    Campaign(usize),
}

/// What a player has touched since the last picture.
#[derive(Debug, Clone, Copy, Default)]
pub struct Touch {
    /// The game's keys that went down, as they are at first: nobody can lock himself out of the menus.
    pub pressed: u32,
    /// A letter that was typed.
    pub typed: Option<char>,
    /// Key and buttons themselves.
    pub key: Option<u16>,
    pub buttons: u32,
    /// The button for that says no.
    pub refuses: bool,
    /// There is a help that says what the buttons do.
    pub has_help: bool,
    /// In pixels of the picture.
    pub mouse: Mouse,
    /// The same for each controller by itself.
    pub hands: Presses,
    /// The one player whose page it is, if it is not for all.
    pub owner: Option<Owner>,
    pub notice: Option<Notice>,
    /// What the pages name in place of keys, if a pad is there and its buttons are to be named.
    pub signs: Option<Signs>,
}

/// What was held down at the last picture. At first that is everything: whatever is down then was meant for the page before.
pub(crate) struct Held {
    keys: u32,
    devices: Option<Devices>,
    plugged: Option<Plugged>,
}

impl Default for Held {
    fn default() -> Held {
        Held { keys: u32::MAX, devices: None, plugged: None }
    }
}

pub const NATIONS: usize = 6;

impl<'f> App<'f> {
    pub fn looks(&self) -> Looks {
        looks(&self.settings, self.suits)
    }

    /// Before the next battle begins: this is what it will be.
    pub(crate) fn paint_ahead(&self, choice: &Choice) {
        self.brush.paint(choice, self.looks().finer());
    }

    /// How fast the menus and the page of the squad move.
    pub(crate) fn pace(&self) -> Pace {
        match self.settings.get(Setting::MenuSpeed) {
            "meant" => Pace::MEANT,
            "playstation" => Pace::PLAYSTATION,
            _ => Pace::EVEN,
        }
    }

    pub(crate) fn computers_walk(&self) -> bool {
        self.settings.is_on(Setting::ComputersWalk)
    }

    pub(crate) fn repairs(&self) -> Repairs {
        Repairs { camp_ends: self.settings.is_on(Setting::CampEnds), nothing_stops: self.settings.is_on(Setting::NothingStops) }
    }

    /// How music is played, and whether it steps back when somebody speaks.
    fn music(&self) -> (Manner, bool) {
        let manner = if self.settings.get(Setting::Music) == "shipped" { Manner::Files } else { Manner::Meant };
        (manner, self.settings.get(Setting::MusicUnderSpeech) == "softer")
    }

    /// Brings the screen and what is already there in line with the settings. Everything else asks them when it needs them.
    pub fn take_over(&mut self) -> Result<(), String> {
        let rate = PictureRate::of(&self.settings);
        self.limiter = Limiter::new(rate);
        self.screen.wait_for_screen(rate == PictureRate::Screen);
        self.screen.keep_shape(!self.settings.is_on(Setting::Wide));
        set_hard_letters(self.settings.get(Setting::Letters) == "hard");
        set_redrawn_pictures(self.settings.get(Setting::Drawings) == "sharp");
        self.screen.smooth_edges(self.settings.get(Setting::Edges) == "smooth");
        let (manner, steps_back) = self.music();
        if let Some(sound) = &mut self.sound {
            sound.set_music(manner, steps_back);
        }
        let has_help = self.settings.is_on(Setting::Help);
        if let Some((_, canvas)) = self.help.take_if(|(help, _)| !help.art.is_current()) {
            canvas.close(self.screen.parts().1);
        }
        if has_help && self.help.is_none() {
            let help = Help::load(self.files)?;
            let (gpu, renderer) = self.screen.parts();
            let canvas = Canvas::new(gpu, renderer, &help.art)?;
            self.help = Some((help, canvas));
        } else if !has_help {
            if let Some((_, canvas)) = self.help.take() {
                canvas.close(self.screen.parts().1);
            }
        }
        Ok(())
    }

    /// From the menus to a campaign and back, until somebody has enough.
    pub fn run(&mut self, first: First, nation: usize) -> Result<(), String> {
        let mut random = Random(since_1970().as_nanos() as u32);
        match first {
            First::Menus => {}
            First::Battle(mission) => {
                let beginning = beginning(CAMPAIGN[mission], nation, random.draw() as u32, self.computers_walk(), self.repairs(), self.own.sound);
                return self.battle(mission, &beginning).map(|_| ());
            }
            First::Several(map, ref by_computer, pigs) => {
                let mut party = Party::new(by_computer.clone());
                party.pigs = pigs.unwrap_or(party.pigs);
                let nations = (0..by_computer.len()).map(|i| (nation + i) % NATIONS);
                let hud = self.hud()?;
                let name = |nation| Name::of_squad(nation).letters(|number| hud.texts().of_menus(number));
                let names = (SIDE_NAMES..).zip(nations.clone().map(name)).collect();
                let squads = nations.map(|nation| Squad::recruit(nation, &mut random)).collect();
                let choice = Choice { mission: map, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: Some(party), seed: random.draw() as u32 };
                let beginning = Beginning { choice, computers_walk: self.computers_walk(), repairs: self.repairs(), has_speech: self.own.sound.has_speech, volumes: self.own.sound.percent(), names };
                let Some((mut line, meeting)) = self.line.take() else { return self.fight(&beginning, &mut None).map(|_| ()) };
                // The first person sits here, and all others there.
                let first = by_computer.iter().position(|&is_one| !is_one);
                let places: Vec<u8> = by_computer.iter().enumerate().map(|(player, &is_one)| u8::from(!is_one && Some(player) != first)).collect();
                let pass = RandomState::new().build_hasher().finish() as u32;
                line.send(&Message::Begins { pass, me: 1, places: places.clone(), beginning: beginning.bytes() });
                return self.fight_linked(&beginning, Link::new(vec![Peer::new(1, line, Some(meeting), pass)], places, HOST)).map(|_| ());
            }
            First::Joined => {
                let (line, meeting) = self.line.take().ok_or("there is no other PC")?;
                return self.join(line, meeting);
            }
            First::Campaign(place) => {
                let war = at_place(nation, place, &mut random);
                if self.campaign(war, false, &mut random)? == Left::WindowClosed {
                    return Ok(());
                }
            }
        }
        let hud = self.hud()?;
        if first == First::Menus && (self.opening()?.is_none() || !self.title()?) {
            return Ok(());
        }
        while let Some(Goes::ToWar(war, is_out_of_file)) = self.menus(&hud, &mut random)? {
            if self.campaign(*war, is_out_of_file, &mut random)? == Left::WindowClosed {
                break;
            }
        }
        Ok(())
    }

    /// Other files of the game in place of these. What was read out of the old ones is read again.
    pub fn ask_for_other_files(&mut self, folder: (&Path, bool)) -> Result<(), String> {
        let language = Language::of(&self.texts);
        self.sound = None;
        let before = Before { window: &mut self.window, screen: &mut self.screen, pads: &mut self.pads, script: self.script.as_mut() };
        match ask_for_game(before, folder, language, true)? {
            End::Left => return Ok(()),
            End::Closed => {
                self.is_closed = true;
                return Ok(());
            }
            End::Brought => {}
        }
        self.texts = Texts::load(self.files)?;
        if let Some((_, canvas)) = self.help.take() {
            canvas.close(self.screen.parts().1);
        }
        self.take_over()
    }

    /// The same for a page that only wants to know which of the game's keys went down.
    pub(crate) fn on_page<T>(&mut self, mut each: impl FnMut(&mut Screen, &mut Sound, u32, u32) -> Result<Option<T>, String>) -> Result<Option<T>, String> {
        // Such a page is pressed anywhere.
        self.on_touch(|screen, sound, touch, milliseconds| {
            let pressed = touch.pressed | if touch.mouse.chose { ACCEPT } else { 0 };
            each(screen, sound, pressed, milliseconds)
        })
    }

    /// Shows a page until it is done. `each` is told what was touched and how many milliseconds the page has been there, and draws
    /// it; what it gives back ends the page. Nothing: the window was closed.
    pub(crate) fn on_touch<T>(&mut self, mut each: impl FnMut(&mut Screen, &mut Sound, &Touch, u32) -> Result<Option<T>, String>) -> Result<Option<T>, String> {
        const MENU_SOUNDS: &str = "fesounds/fesounds.srl";
        // The music goes on from one page to the next.
        let mut sound = match self.sound.take() {
            Some(sound) => sound,
            None => {
                let mut sound = Sound::open_list(self.files, MENU_SOUNDS, self.output)?;
                let (manner, steps_back) = self.music();
                sound.set_music(manner, steps_back);
                sound.set_volumes(self.own.sound.percent());
                sound.set_mono(self.own.sound.mode == Mode::Mono);
                sound
            }
        };
        let (start, mut last) = (Instant::now(), Instant::now());
        let mut held = Held::default();
        self.topic.set(None);
        loop {
            let Some((mut touch, shot)) = self.look_around(&mut held) else { return Ok(None) };
            if !sound.has_music() {
                sound.play_theme();
            }
            sound.play_on();
            journal::step("waits for the time of the next picture");
            self.limiter.wait();
            self.turn_help(&mut touch, &mut sound);
            journal::step("draws the page");
            if let Some(done) = each(&mut self.screen, &mut sound, &touch, start.elapsed().as_millis() as u32)? {
                self.sound = Some(sound);
                return Ok(Some(done));
            }
            self.draw_help(last.elapsed().as_secs_f32() * 1000.0);
            last = Instant::now();
            self.present(shot)?;
        }
    }

    /// The help opens and closes by a key of its own. While it is open the one for going back only closes it.
    fn turn_help(&mut self, touch: &mut Touch, sound: &mut Sound) {
        const F1: u16 = 58;
        let Some((help, _)) = self.help.as_mut() else { return };
        touch.has_help = true;
        if self.topic.get().is_none() {
            help.is_open = false;
            return;
        }
        let closes = help.is_open && touch.pressed & BACK != 0;
        let at = on_page(self.screen.size(), touch.mouse.at);
        let is_there = |[left, top, right, bottom]: [f32; 4]| at[0] >= left && at[0] < right && at[1] >= top && at[1] < bottom;
        let is_pressed = touch.mouse.chose && (help.is_open || self.help_place.is_some_and(is_there));
        if closes || is_pressed || touch.key == Some(F1) || touch.buttons & button::BACK != 0 {
            help.is_open = !help.is_open;
            *touch = Touch { has_help: true, mouse: Mouse { at: touch.mouse.at, ..Mouse::default() }, ..Touch::default() };
            let (number, volume) = click::SOUND_BOX;
            sound.click(number, volume);
        }
    }

    fn draw_help(&mut self, milliseconds: f32) {
        let has_no = self.looks().has_no;
        let (Some((help, canvas)), Some(topic)) = (self.help.as_mut(), self.topic.get()) else { return };
        let signs = self.pads.kind().map_or(Signs::KEYS, |(pad, has_middle)| Signs::of_pad(pad, has_middle, has_no));
        let size = self.screen.size();
        let quads = help.draw(topic, signs, &self.texts, milliseconds, size);
        self.help_place = quads.iter().flat_map(|quad| quad.corners).map(|corner| corner.at).fold(None, |around: Option<[f32; 4]>, [x, y]| {
            let [left, top, right, bottom] = around.unwrap_or([x, y, x, y]);
            Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
        });
        let (gpu, renderer) = self.screen.parts();
        canvas.draw_over(gpu, renderer, &quads, size);
    }

    /// The size of the picture goes with the window, and the journal hears of it.
    fn follow_window(&mut self, events: &Events) {
        if let Some(is_in_front) = events.focus {
            journal::note(if is_in_front { "in front" } else { "another window is in front" });
        }
        if events.resized {
            let (width, height) = self.window.size();
            let shape = self.window.shape();
            journal::note(&format!("window {width} x {height}{}", if shape.is_borderless { ", fills the screen" } else { "" }));
            self.screen.resize((width, height));
        }
    }

    fn obey_script(&mut self) -> Option<PathBuf> {
        let script = self.script.as_mut()?;
        let shot = script.act();
        script.treat(&mut self.window, &mut self.screen);
        shot
    }

    fn press_scripted(&mut self) {
        if let Some(key) = self.script.as_mut().and_then(Script::take_key) {
            self.pads.press(key);
        }
    }

    /// Whether the player has seen no picture for a while. A single one that is missing does not count.
    fn is_dark(&self) -> bool {
        const LONG: Duration = Duration::from_millis(300);
        self.screen.dark().is_some_and(|dark| dark.since.elapsed() >= LONG)
    }

    fn note_darkness(&mut self) {
        const LONG: Duration = Duration::from_secs(2);
        if let Some(fault) = self.screen.take_fault() {
            journal::note(&format!("THE CARD REFUSES: {fault}"));
        }
        match (self.screen.dark(), self.dark_since) {
            (Some(dark), None) if dark.since.elapsed() >= LONG => {
                journal::note(&format!("no picture can be shown for {} s ({:?}); it is tried again and again", LONG.as_secs(), dark.loss));
                self.dark_since = Some(dark.since);
            }
            (None, Some(since)) => {
                journal::note(&format!("pictures are shown again, after {:.1} s", since.elapsed().as_secs_f32()));
                self.dark_since = None;
            }
            _ => {}
        }
    }

    /// What the mouse has done, in pixels of the picture.
    fn mouse(&mut self, events: &Events) -> Mouse {
        let of_script = self.script.as_mut().map(Script::take_mouse).filter(Mouse::is_used);
        let mouse = of_script.unwrap_or(events.mouse);
        if mouse.has_moved {
            self.mouse_at = self.screen.in_picture(mouse.at);
        }
        self.has_mouse |= mouse.is_used();
        Mouse { at: self.mouse_at, ..mouse }
    }

    /// What has happened outside since the last picture, and whether this one is to be kept in a file. Nothing: the window was closed.
    pub(crate) fn look_around(&mut self, held: &mut Held) -> Option<(Touch, Option<PathBuf>)> {
        journal::step("asks what has happened");
        let events = self.window.events();
        if events.close {
            journal::note("the window is closed");
            self.is_closed = true;
            return None;
        }
        self.follow_window(&events);
        let shot = self.obey_script();
        let mut mouse = self.mouse(&events);
        self.pads.poll();
        self.press_scripted();
        let plugged = self.pads.plugged(self.window.is_active());
        let mut devices = self.pads.take(self.window.is_active());
        let has_no = self.looks().has_no;
        let bindings = if has_no { Bindings::CONSOLE.with_no() } else { Bindings::CONSOLE };
        let hands = held.plugged.as_ref().map_or(Presses::default(), |before| plugged.presses(before, &bindings));
        let (mut owner, mut notice) = (None, None);
        if let Some((hands, Some(player))) = &mut self.page_of {
            if hands.look_at_page(&plugged, &bindings, *player) {
                journal::note(&format!("controllers: {:?}", hands.holders()));
            }
            let holder = hands.in_turn();
            (devices, notice) = (hands.devices_in_turn(), hands.notice());
            owner = Some(Owner { number: hands.number_of(*player), holder });
            self.pads.hand_over(holder.unwrap_or(Holder::Keyboard));
            // The mouse goes with the keyboard.
            if holder != Some(Holder::Keyboard) {
                mouse = Mouse { at: mouse.at, ..Mouse::default() };
                self.has_mouse = false;
            }
        }
        let now = pad::read(&devices, &bindings, false).0;
        let mut touch = touched(&devices, held.devices.as_ref(), now & !held.keys);
        touch.refuses = has_no && (touch.buttons & button::EAST != 0 || mouse.refused);
        touch.pressed |= mouse.keys();
        touch.mouse = mouse;
        (touch.hands, touch.owner, touch.notice) = (hands, owner, notice);
        touch.signs = self.pads.kind().filter(|_| self.looks().names_buttons).map(|(pad, has_middle)| Signs::of_pad(pad, has_middle, has_no));
        if touch.key.is_some() || touch.buttons != 0 {
            self.has_mouse = false;
        }
        self.window.show_pointer(self.has_mouse);
        *held = Held { keys: now, devices: Some(devices), plugged: Some(plugged) };
        Some((touch, shot))
    }

    /// The orders for a mission, then the battle, which is written down. Nothing: the window was closed.
    pub(crate) fn battle(&mut self, place: usize, beginning: &Beginning) -> Result<Option<(State, World)>, String> {
        self.paint_ahead(&beginning.choice);
        let enemy = beginning.choice.squads[1].nation;
        let hud = self.hud()?;
        self.hang(&Picture::briefing(self.files, place, enemy)?, Around::Backdrop, false)?;
        journal::page("orders");
        let done = self.on_page(|screen, _, pressed, _| {
            if pressed != 0 {
                return Ok(Some(()));
            }
            screen.draw_still();
            let size = screen.size();
            screen.begin_overlay();
            let (gpu, renderer) = screen.parts();
            hud.draw_press_key(gpu, renderer, size);
            Ok(None)
        })?;
        hud.close(self.screen.parts().1);
        if done.is_none() {
            self.sound = None;
            return Ok(None);
        }
        self.fight(beginning, &mut None)
    }

    /// A battle, which is written down. Nothing: the window was closed.
    pub(crate) fn fight(&mut self, beginning: &Beginning, hands: &mut Option<Hands>) -> Result<Option<(State, World)>, String> {
        self.sound = None;
        let recorder = record(&self.plays, beginning, since_1970().as_secs());
        let end = self.watch(beginning, Player::Person(recorder), hands)?;
        // Whoever has changed the volumes in the pause wants them so from now on.
        if let Some((_, world)) = &end {
            let volumes = world.stage.volumes.map(|percent| (percent.clamp(0, 100) / 10) as u8);
            let sound = SoundSettings { volumes, has_speech: world.battle.has_speech, ..self.own.sound };
            if sound != self.own.sound {
                self.own.sound = sound;
                self.keep_own();
            }
        }
        Ok(end)
    }

    /// A battle with another PC at the other end of the line, which both write down, and then the page of the result.
    /// `false`: this one has left, and the others play on. Nothing: the window was closed.
    pub(crate) fn fight_linked(&mut self, beginning: &Beginning, link: Link) -> Result<Option<bool>, String> {
        self.sound = None;
        let recorder = record(&self.plays, beginning, since_1970().as_secs());
        match self.watch(beginning, Player::Linked(recorder, Box::new(link)), &mut None)? {
            // Nobody has won where the two have come apart, and nobody looks where the window was closed.
            None => Ok(None),
            Some((State::Quit, _)) => Ok(Some(true)),
            // Only whoever goes sees it like that.
            Some((State::DemoEnds, _)) => Ok(Some(false)),
            Some((end, world)) => self.result_of_linked(beginning, &world, end != State::Decided).map(|()| Some(true)),
        }
    }

    /// The battle that the other PC has chosen.
    fn join(&mut self, mut line: Line, meeting: Meeting) -> Result<(), String> {
        let (pass, me, places, bytes) = loop {
            match line.wait(FOR_A_BEGINNING) {
                Some(Arrival::Message(Message::StillHere)) => continue,
                Some(Arrival::Message(Message::Begins { pass, me, places, beginning })) => break (pass, me, places, beginning),
                other => return Err(format!("the other PC does not say which battle: {other:?}")),
            }
        };
        let (beginning, _) = Replay::read(&bytes).map_err(|stop| format!("the other PC's battle can not be read: {stop:?}"))?;
        let players = beginning.choice.party.as_ref().map_or(0, |party| party.by_computer.len());
        if players != places.len() || players != beginning.choice.squads.len() || !is_for_several(beginning.choice.mission) {
            return Err("the other PC's battle is none for several players".into());
        }
        self.fight_linked(&beginning, Link::new(vec![Peer::new(HOST, line, Some(meeting), pass)], places, me)).map(|_| ())
    }

    /// Says over the still picture where the shipped game crashes and which setting prevents it, and waits for a key, a button or the mouse. Nothing: the
    /// window was closed.
    pub(crate) fn tell_crash(&mut self, words: Words, setting: Setting) -> Result<Option<()>, String> {
        self.tell("where the original crashes", |language| crash_notice(language, words, setting))
    }

    /// Says something over the still picture, and waits for a key, a button or the mouse. Nothing: the window was closed.
    fn tell(&mut self, page: &str, words: impl FnOnce(Language) -> [Letters; 4]) -> Result<Option<()>, String> {
        /// A key pressed in the heat of the battle does not count.
        const UNSEEN: u32 = 700;
        let hud = self.hud()?;
        let lines = words(Language::of(hud.texts()));
        journal::page(page);
        let done = self.on_page(|screen, _, pressed, milliseconds| {
            if pressed != 0 && milliseconds > UNSEEN {
                return Ok(Some(()));
            }
            screen.draw_still();
            let size = screen.size();
            screen.begin_overlay();
            let (gpu, renderer) = screen.parts();
            hud.draw_notice(gpu, renderer, &lines, size);
            Ok(None)
        })?;
        hud.close(self.screen.parts().1);
        Ok(done)
    }

    /// What was drawn last is the still picture from now on.
    pub(crate) fn keep_picture(&mut self) -> Result<(), String> {
        let image = self.screen.show(true)?.ok_or("the picture did not come back")?;
        let pixels: Vec<[u8; 3]> = image.rgba.chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
        self.screen.set_still((image.width, image.height), &pixels)
    }

    pub(crate) fn hud(&mut self) -> Result<Hud, String> {
        let (gpu, renderer) = self.screen.parts();
        let mut hud = Hud::load(gpu, renderer, self.files)?;
        hud.set_soft_letters(!self.looks().is_tidy);
        Ok(hud)
    }

    /// `has_grain`: see [`Picture::redrawn`].
    pub(crate) fn hang(&mut self, picture: &Picture, around: Around, has_grain: bool) -> Result<(), String> {
        let is_sharp = self.has_sharp_drawings();
        let redrawn = is_sharp.then(|| picture.redrawn(has_grain));
        self.hang_as_it_is(redrawn.as_ref().unwrap_or(picture), around, is_sharp)
    }

    pub(crate) fn has_sharp_drawings(&self) -> bool {
        self.settings.get(Setting::Drawings) == "sharp"
    }

    /// Only a wide picture has something beside the page.
    pub(crate) fn hang_as_it_is(&mut self, picture: &Picture, around: Around, is_smooth: bool) -> Result<(), String> {
        let around = if self.settings.is_on(Setting::Wide) { around } else { Around::Black };
        if around == Around::Backdrop && !self.screen.has_backdrop() {
            let ([width, height], pixels) = backdrop(self.files)?;
            self.screen.set_backdrop((width as u32, height as u32), &pixels)?;
        }
        self.screen.set_page((picture.size.0 as u32, picture.size.1 as u32), &picture.pixels, is_smooth, around)
    }

    /// Shows what was drawn, and keeps it if there is a file for it.
    pub(crate) fn present(&mut self, shot: Option<PathBuf>) -> Result<(), String> {
        journal::step("shows the picture");
        let image = self.screen.show(shot.is_some())?;
        journal::picture();
        self.note_darkness();
        match shot.zip(image) {
            Some((file, image)) => write_ppm(&file, &image),
            None => Ok(()),
        }
    }

    /// Shows a battle to its end. Gives back how it ended and stands then, nothing if the window was closed. `hands`: who holds what, if everybody has
    /// a controller of their own; it may change on the way.
    pub fn watch(&mut self, beginning: &Beginning, player: Player<'f>, hands: &mut Option<Hands>) -> Result<Option<(State, World)>, String> {
        let looks = Looks { bindings: self.own.bindings(), ..self.looks() };
        // The third of the menu's sound modes is something of its own. A battle opens the device for it; the menus have nothing that comes
        // from a place.
        let output = match self.output {
            Output::Device if self.settings.get(Setting::Surround) == "real" && self.own.sound.mode == Mode::Surround => Output::Around,
            output => output,
        };
        self.brush.paint(&beginning.choice, looks.finer());
        let began = Instant::now();
        let show = Show::begin(&mut self.screen, self.files, beginning, player, hands.take(), output, looks);
        self.brush.is_fetched();
        let mut show = show?;
        // How long the pictures take while better ones are still coming.
        let (battle_began, mut picture_ended, mut longest, mut is_unfinished) = (Instant::now(), None, Duration::ZERO, !show.is_painted());
        journal::note(&format!("made ready in {:.1} s: {}", began.elapsed().as_secs_f64(), show.progress()));
        if show.is_linked() {
            // What the PCs have in common are not their loudspeakers.
            show.sound.keep_own(self.own.sound.percent());
        }
        // Until the battle is over.
        let _ahead = Ahead::read(files_of_battle(&show.world).iter().map(|file| self.game.join(file)).collect());
        let (manner, steps_back) = self.music();
        show.sound.set_music(manner, steps_back);
        show.sound.set_mono(self.own.sound.mode == Mode::Mono);
        self.screen.make_coarse(looks.is_coarse);
        let mut steps = Steps::default();
        let mut last = Instant::now();
        let waits_in_background = self.settings.get(Setting::InBackground) == "stands_still";
        let answers_at_once = self.settings.get(Setting::PauseMenu) == "at_once";
        let (mut end, mut stands_still, mut trouble) = (None, false, None);
        let is_linked = show.is_linked();
        let mut waits = Waits::default();
        // That the other one has left.
        let mut is_told = true;
        let mut held_before: Option<u32> = None;
        let mut pause_mouse = PauseMouse::default();
        journal::page(&format!("battle on {}", map_name(beginning.choice.mission).unwrap_or("a map made by lot")));
        while end.is_none() {
            journal::step("asks what has happened");
            let events = self.window.events();
            if events.close {
                journal::note("the window is closed");
                break;
            }
            self.follow_window(&events);
            let shot = self.obey_script();
            self.pads.poll();
            self.press_scripted();
            // The mouse counts only in the menu of the pause.
            let mouse = self.mouse(&events);
            let paused = show.pause();
            self.window.show_pointer(paused.is_some() && self.has_mouse);
            let key = match &paused {
                Some(now) => {
                    pause_mouse.touch(&mouse, on_page(self.screen.size(), mouse.at), now);
                    pause_mouse.key(now)
                }
                None => {
                    pause_mouse.forget();
                    0
                }
            };
            if key != 0 {
                let key = looks.bindings.key_for(key);
                match &mut show.hands {
                    Some(hands) => hands.press(key),
                    None => self.pads.press(key),
                }
            }
            journal::step("a step of the battle");
            let now = Instant::now();
            let passed = now - std::mem::replace(&mut last, now);
            // Nobody has to fight blind, except those who want the battle to go on behind other windows.
            let is_behind = if self.window.is_active() { self.is_dark() } else { waits_in_background };
            // Another PC would have to wait.
            let is_behind = is_behind && !is_linked;
            if is_behind != stands_still {
                stands_still = is_behind;
                journal::note(if is_behind { "the battle stands still" } else { "the battle goes on" });
                show.sound.stand_still(is_behind);
                self.pads.forget();
            }
            let due = if stands_still { 0 } else { steps.after(passed) };
            // Whoever lags behind the other PC catches up.
            let due = due + show.behind().saturating_sub(UNDER_WAY).min(MOST_TO_CATCH_UP) as u32;
            for _ in 0..due {
                if !show.can_step() {
                    waits.begin();
                    steps.hold();
                    break;
                }
                waits.end();
                show.look(&self.pads.plugged(self.window.is_active()));
                let devices = self.pads.take(self.window.is_active());
                let owner = show.hands.as_ref().map(Hands::in_turn);
                if let Some(Some(holder)) = owner {
                    self.pads.hand_over(holder);
                }
                show.show_pad(self.pads.kind().map(|(pad, _)| pad));
                let is_here = show.is_decided_here();
                let (course, motors) = show.step(&devices)?;
                // With controllers of their own nobody's shakes while the computer plays.
                self.pads.shake(if owner == Some(None) || !is_here { Motors::default() } else { motors });
                match course {
                    Course::GoesOn => continue,
                    Course::Over(state) => end = Some(state),
                    Course::RanOut(stop) => {
                        if stop != Stop::End {
                            journal::note(&format!("the recording can not be played on: {stop:?}"));
                        }
                        end = Some(State::Left);
                    }
                }
                break;
            }
            show.look(&self.pads.plugged(self.window.is_active()));
            if end.is_none() && answers_at_once && show.has_answer(&self.pads.look(self.window.is_active())) {
                let devices = self.pads.take(self.window.is_active());
                if let Course::Over(state) = show.answer(&devices)? {
                    end = Some(state);
                }
            }
            // After the end the other one may leave.
            if end.is_none() {
                // Only what goes down while it can be read there counts.
                let held = if show.may_give_up() { Some(pad::read(&self.pads.take(self.window.is_active()), &looks.bindings, false).0) } else { None };
                if held.zip(held_before).is_some_and(|(held, before)| held & !before & ACCEPT != 0) || held.is_some() && mouse.chose {
                    journal::note("nobody waits here any more");
                    show.give_up();
                }
                held_before = held;
                trouble = show.trouble();
                let has_winner = |trouble| trouble == Trouble::Left || trouble == Trouble::TooLate && show.is_between_two();
                end = trouble.map(|(trouble, _)| if has_winner(trouble) { State::Decided } else { State::Quit });
                if let Some((trouble, _)) = trouble.filter(|&(trouble, _)| has_winner(trouble)) {
                    show.leave_to_the_other(trouble == Trouble::TooLate);
                    // Who has won is known already, and that the other one has gone is nothing to tell.
                    is_told = !show.is_over();
                }
            } else if show.trouble().is_some_and(|(trouble, _)| trouble == Trouble::ILeave) {
                // The others play on. No battle of several ends like a demo, so that says it.
                end = Some(State::DemoEnds);
            } else if is_linked && end == Some(State::Left) && show.world.faults.stopped_by.is_none() {
                // In the menu of the pause: whoever stays has won.
                let by_me = show.was_decided_here();
                show.leave_to_the_other(by_me);
                end = Some(State::Decided);
                if !by_me {
                    is_told = !show.is_over();
                    trouble = Some((Trouble::Left, 0));
                }
            }
            let fallen = self.script.as_mut().map_or(0, Script::take_fallen);
            if self.script.as_mut().is_some_and(Script::take_thinks) {
                show.mind = Some(Mind::default());
            }
            lose(&mut show.world, if is_linked { 0 } else { fallen });
            if let Some(won) = self.script.as_mut().and_then(Script::take_end).filter(|_| !is_linked) {
                show.world.stage.winners[0] = won;
                end = Some(if won { State::Decided } else { State::Left });
            }
            show.sound.play_on();
            journal::step("waits for the time of the next picture");
            self.limiter.wait();
            journal::step("draws the battle");
            show.draw(&mut self.screen, steps.part())?;
            self.present(shot)?;
            if is_unfinished {
                longest = longest.max(picture_ended.replace(Instant::now()).map_or(Duration::ZERO, |last: Instant| last.elapsed()));
                is_unfinished = !show.is_painted();
                if !is_unfinished {
                    journal::note(&format!("everything is painted after {:.1} s, the longest picture until then took {} ms", battle_began.elapsed().as_secs_f64(), longest.as_millis()));
                }
            }
        }
        if is_linked {
            journal::note(&waits.words());
        }
        for trouble in show.sound.take_troubles() {
            journal::note(&trouble.to_string());
        }
        // The next page may begin over the last picture of the battle.
        if end.is_some() {
            show.draw(&mut self.screen, 1.0)?;
            self.keep_picture()?;
        }
        // Only battles are.
        self.screen.make_coarse(false);
        *hands = show.hands.take();
        let is_person = show.is_played();
        let world = show.end(&mut self.screen)?;
        if let Some(fault) = world.faults.stopped_by.filter(|_| end.is_some()) {
            journal::note(&format!("here the shipped game crashes: {fault:?}"));
            if is_person && self.tell_crash(crash_words(fault), Setting::NothingStops)?.is_none() {
                return Ok(None);
            }
        }
        if let Some((trouble, step)) = trouble {
            journal::note(&if step == 0 { "the other player has left the battle".into() } else { format!("the battle with the other PC stops after step {step}: {trouble:?}") });
            if is_told && self.tell("the other PC", |language| trouble_notice(language, trouble))?.is_none() {
                return Ok(None);
            }
        }
        journal::page(&format!("end of the battle: {end:?}"));
        Ok(end.map(|state| (state, world)))
    }
}

/// How long a battle had to wait for the other PC when a step was due.
#[derive(Debug, Default)]
struct Waits {
    since: Option<Instant>,
    /// Longer than 20 ms, half a step; longer than 100 ms, which one sees.
    counts: [u32; 2],
    longest: Duration,
}

impl Waits {
    fn begin(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }

    fn end(&mut self) {
        let Some(waited) = self.since.take().map(|since| since.elapsed()) else { return };
        for (count, limit) in self.counts.iter_mut().zip([20, 100]) {
            *count += u32::from(waited.as_millis() > limit);
        }
        self.longest = self.longest.max(waited);
    }

    fn words(&self) -> String {
        let [half, seen] = self.counts;
        format!("waited for the other PC: {half} times over 20 ms, {seen} times over 100 ms, {} ms at most", self.longest.as_millis())
    }
}

/// What is written where the shipped game crashes.
pub fn crash_notice(language: Language, words: Words, setting: Setting) -> [Letters; 4] {
    let (words, name) = (words[language as usize], name_of(setting, language));
    match language {
        Language::German => ["Das Original stürzt hier ab", words, "", &format!("In den Einstellungen verhindert das: {name}")].map(letters),
        Language::English => ["The original crashes here", words, "", &format!("A setting prevents this: {name}")].map(letters),
        Language::French => ["L'original plante ici", words, "", &format!("Un réglage l'évite : {name}")].map(letters),
        Language::Spanish => ["El original falla aquí", words, "", &format!("Un ajuste lo evita: {name}")].map(letters),
    }
}

/// Why a battle on two PCs ends before its end.
fn trouble_notice(language: Language, trouble: Trouble) -> [Letters; 4] {
    const ENDS: Words = ["Das Gefecht ist zu Ende", "The battle ends here", "La bataille s'arrête ici", "La batalla termina aquí"];
    let words: Words = match trouble {
        Trouble::Left => ["Der andere Spieler ist gegangen.", "The other player has left.", "L'autre joueur est parti.", "El otro jugador se ha ido."],
        Trouble::TooLate => ["Der andere Spieler wollte nicht mehr warten.", "The other player would not wait any longer.", "L'autre joueur n'a plus voulu attendre.", "El otro jugador no quiso esperar más."],
        Trouble::Parted(_) => ["Auf beiden PCs steht es nicht mehr gleich.", "It no longer stands the same on both PCs.", "La partie diffère entre les deux PC.", "La partida ya no es igual en los dos PC."],
        Trouble::HostLeft => ["Der Gastgeber ist gegangen. Niemand hat gewonnen.", "The host has left. Nobody has won.", "L'hôte est parti. Personne n'a gagné.", "El anfitrión se ha ido. Nadie ha ganado."],
        // Whoever goes knows it.
        Trouble::ILeave => ["Die anderen spielen weiter.", "The others play on.", "Les autres continuent.", "Los demás siguen jugando."],
        Trouble::Garbled => ["Vom anderen PC kommt Unverständliches.", "What the other PC says makes no sense.", "L'autre PC envoie des données illisibles.", "Lo que envía el otro PC no se entiende."],
    };
    [ENDS[language as usize], words[language as usize], "", ""].map(letters)
}

/// What the shipped game takes hold of where it crashes, in German and in English.
pub fn crash_words(fault: Fault) -> Words {
    match fault {
        Fault::NothingToEnter => ["Ein Schwein steigt ein, wo nichts ist.", "A pig climbs into nothing.", "Un cochon monte dans le vide.", "Un cerdo se sube a la nada."],
        Fault::NoGunToFire => ["Ein Geschütz feuert, das es nicht gibt.", "A gun is fired that is not there.", "Un canon absent fait feu.", "Dispara un cañón que no existe."],
        Fault::NoGunToSee => ["Der Blick geht durch ein Visier, das es nicht gibt.", "The view goes through a sight that is not there.", "La vue passe par un viseur absent.", "La vista pasa por una mira que no existe."],
        Fault::TooMuchAround => ["Zu viel steht um die Explosion herum.", "Too much stands around the explosion.", "Trop de choses entourent l'explosion.", "Hay demasiadas cosas junto a la explosión."],
        Fault::EffectLost => ["Bei zu vielen Explosionen ging eine verloren.", "One of too many explosions got lost.", "Trop d'explosions : l'une s'est perdue.", "Demasiadas explosiones: una se perdió."],
    }
}

/// For tests: so many of the first player's pigs are lost, one after the other.
fn lose(world: &mut World, count: usize) {
    const PERSON: usize = 0;
    for (order, id) in squad(world, PERSON).into_iter().take(count).enumerate() {
        if let Kind::Pig(pig) = &mut world.thing_mut(id).kind {
            (pig.state, pig.left_as) = (Pig::GONE, order as u8);
        }
    }
}

pub fn since_1970() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// What is down now and was not before. At first nothing counts: it was meant for the page before.
fn touched(now: &Devices, before: Option<&Devices>, pressed: u32) -> Touch {
    let Some(before) = before else { return Touch::default() };
    let key = now.keyboard.without(before.keyboard).first();
    let buttons = |devices: &Devices| devices.pad.map_or(0, |pad| pad.buttons);
    Touch { pressed, typed: key.and_then(letter_of), key, buttons: buttons(now) & !buttons(before), refuses: false, has_help: false, mouse: Mouse::default(), hands: Presses::default(), owner: None, notice: None, signs: None }
}

/// A new squad of a nation against one of another.
pub fn beginning(mission: i32, nation: usize, seed: u32, computers_walk: bool, repairs: Repairs, sound: SoundSettings) -> Beginning {
    let mut lot = Random(seed);
    let enemy = (nation + 1 + lot.below(NATIONS as i32 - 1) as usize) % NATIONS;
    let squads = [nation, enemy].map(|nation| Squad::recruit(nation, &mut lot)).to_vec();
    Beginning { choice: Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed: lot.draw() as u32 ^ seed }, computers_walk, repairs, has_speech: sound.has_speech, volumes: sound.percent(), names: Vec::new() }
}

/// Opens the file into which a play is written, with the time and the map in its name.
fn record(folder: &Path, beginning: &Beginning, seconds: u64) -> Recorder<Box<dyn Write>> {
    let map = map_name(beginning.choice.mission).unwrap_or("map");
    let file = folder.join(format!("{seconds}-{map}.hogsplay"));
    let paper = match std::fs::create_dir_all(folder).and_then(|()| File::create_new(&file)) {
        Ok(out) => {
            journal::note(&format!("this battle is written down in {}", file.display()));
            Paper::on(out)
        }
        Err(e) => {
            journal::note(&format!("this battle is not written down: {}: {e}", file.display()));
            Paper::default()
        }
    };
    Recorder::begin(Box::new(paper) as Box<dyn Write>, beginning).expect("this paper has no errors")
}

pub fn write_ppm(file: &Path, image: &Image) -> Result<(), String> {
    let mut out = format!("P6 {} {} 255\n", image.width, image.height).into_bytes();
    out.extend(image.rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
    std::fs::write(file, out).map_err(|e| format!("{}: {e}", file.display()))
}

/// Where the program keeps what is the player's, if nobody says otherwise. It is never a folder that depends on where the program was started.
pub fn own_folder() -> Result<PathBuf, String> {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    let data = from("XDG_DATA_HOME").or_else(|| from("APPDATA")).or_else(|| from("HOME").map(|home| home.join(".local/share")));
    const NOWHERE: &str = "There is no folder for your saved games and settings: this account has none (XDG_DATA_HOME, APPDATA and HOME are empty). \
        Set one of them, or name the folders with --saves and --plays and the one with the game's files.";
    data.map(|data| data.join("resaustralasia")).ok_or_else(|| NOWHERE.to_string())
}

/// Nobody touches anything.
pub fn nobody() -> Devices {
    Devices::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A battle must not end because it cannot be written down.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_full_disk_does_not_end_a_battle() {
        let mut paper = Paper::on(File::create("/dev/full").unwrap());
        paper.write_all(&[0; 100_000]).unwrap();
        drop(paper);
        let beginning = beginning(1, 0, 7, true, Repairs::default(), SoundSettings::default());
        // Nobody can make a folder there.
        record(Path::new("/proc/nowhere"), &beginning, 0).end().unwrap();
    }
}
