//! The way through the menus: title, main menu, options, choice of the team, names, files and questions.

use std::path::PathBuf;

use hogs_render::hud::text::{Letters, Texts};
use hogs_render::hud::Hud;
use hogs_render::Around;
use hogs_render::pages::entrance::PASS;
use hogs_render::pages::menu::board::{BoardPage, Naming};
use hogs_render::pages::menu::controls::ControlsPage;
use hogs_render::pages::menu::credits::CreditsPage;
use hogs_render::pages::menu::files::{FilesPage, Kept, PLACES};
use hogs_render::pages::menu::levels::LevelsPage;
use hogs_render::pages::menu::panel::{Panel, PanelPage};
use hogs_render::pages::menu::party_squad::PartySquadPage;
use hogs_render::pages::menu::players::{Owner, PlayersPage};
use hogs_render::pages::menu::question::{About, QuestionPage};
use hogs_render::pages::menu::settings::SettingsPage;
use hogs_render::pages::menu::team::TeamPage;
use hogs_render::pages::help::Topic;
use hogs_render::pages::menu::sound::Mode;
use hogs_render::pages::menu::{Sheet, Wanted, ACCEPT, BACK, ESCAPE};
use hogs_render::pages::stand::{Company, Shown, Spot, Stand};
use hogs_render::pages::{on_page, spot_at, Canvas, Drawing};
use hogs_sim::random::Random;
use hogs_sim::stage::keys;
use hogs_sim::war::{in_battle, Secrets, War, NATIONS};
use hogs_render::{Card, Drawer};
use hogs_settings::{Setting, Settings};

use crate::pad::button;
use crate::app::{App, Touch};
use crate::career::{read, save};
use crate::choices::{self, Language};
use crate::journal;
use crate::own::number_of;
use crate::party::Table;
use crate::pictures::{Picture, Title};

/// Something that is shown until the player wants something of it.
pub(crate) trait Page {
    fn sheet(&mut self) -> &mut Sheet;
    fn touch(&mut self, touch: &Touch) -> Option<Wanted>;
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing;
    /// Its boards go away.
    fn leave(&mut self) {
        self.sheet().leave();
    }
    /// What the help says about its buttons.
    fn topic(&self) -> Option<Topic> {
        Some(Topic::CHOOSE_OR_GO_BACK)
    }
    /// Drawn in space, between what lies under the page and the page.
    /// The mouse has come over one of the page's spots.
    fn point_at(&mut self, _: usize) {}
    /// It was pressed there, or beside all of them. The place is one on the page.
    fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
        number.and_then(|_| self.touch(&Touch { pressed: ACCEPT, ..Touch::default() }))
    }
    /// Whose page it is, if it is not for all.
    fn belongs_to(&mut self, _: Option<Owner>) {}
    /// Its name for the journal.
    fn name(&self) -> &'static str {
        let name = std::any::type_name::<Self>();
        name.split('<').next().unwrap_or_default().rsplit("::").next().unwrap_or_default()
    }
    fn draw_between(&self, _: &Card, _: &mut Drawer, _: (u32, u32)) {}
    /// Something to be told over it, until the next key.
    fn notice(&self) -> Vec<Letters> {
        Vec::new()
    }
}

macro_rules! plain_page {
    ($($page:ty: $topic:expr),*) => { $(impl Page for $page {
        fn sheet(&mut self) -> &mut Sheet {
            &mut self.sheet
        }
        fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
            self.press(touch.pressed)
        }
        fn point_at(&mut self, number: usize) {
            let _ = <$page>::point_at(self, number);
        }
        fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
            <$page>::click(self, number)
        }
        fn topic(&self) -> Option<Topic> {
            Some($topic)
        }
        fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
            <$page>::draw(self, texts, milliseconds, window)
        }
    })* };
}
plain_page!(FilesPage: Topic::CHOOSE_OR_GO_BACK, CreditsPage: Topic::CREDITS, LevelsPage: Topic::LEVELS, SettingsPage: Topic::CHOOSE_OR_GO_BACK);

impl Page for PlayersPage {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        self.press_by(touch.pressed, touch.hands)
    }
    fn point_at(&mut self, number: usize) {
        PlayersPage::point_at(self, number);
    }
    fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
        PlayersPage::click(self, number)
    }
    fn topic(&self) -> Option<Topic> {
        Some(Topic::PLAYERS)
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        PlayersPage::draw(self, texts, milliseconds, window)
    }
}

impl Page for QuestionPage {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    /// The button for that is a no, not only a way back.
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if touch.refuses { Some(self.refuse()) } else { self.press(touch.pressed) }
    }
    fn point_at(&mut self, number: usize) {
        QuestionPage::point_at(self, number);
    }
    fn topic(&self) -> Option<Topic> {
        Some(QuestionPage::topic(self))
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        QuestionPage::draw(self, texts, milliseconds, window)
    }
}

impl Page for PartySquadPage<'_> {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        self.press(touch.pressed)
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        PartySquadPage::draw(self, texts, milliseconds, window)
    }
    fn point_at(&mut self, number: usize) {
        PartySquadPage::point_at(self, number);
    }
    fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
        PartySquadPage::click(self, number)
    }
    fn belongs_to(&mut self, owner: Option<Owner>) {
        self.owner = owner;
    }
    fn leave(&mut self) {
        PartySquadPage::leave(self);
    }
    fn topic(&self) -> Option<Topic> {
        Some(PartySquadPage::topic(self))
    }
    fn draw_between(&self, gpu: &Card, renderer: &mut Drawer, window: (u32, u32)) {
        self.draw_pig(gpu, renderer, window);
    }
}

/// It goes from one panel to the next by itself.
fn turn(page: &mut PanelPage, wanted: Wanted) -> Option<Wanted> {
    match wanted {
        Wanted::Open(panel) => page.open(panel),
        Wanted::Back | Wanted::ToMain if page.panel() != Panel::Launcher => page.go_back_to(Panel::Main),
        other => return Some(other),
    }
    None
}

impl Page for PanelPage {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        let wanted = self.press(touch.pressed)?;
        turn(self, wanted)
    }
    fn point_at(&mut self, number: usize) {
        PanelPage::point_at(self, number);
    }
    fn click(&mut self, number: Option<usize>, at: [f32; 2]) -> Option<Wanted> {
        let wanted = PanelPage::click(self, number, at)?;
        turn(self, wanted)
    }
    fn topic(&self) -> Option<Topic> {
        Some(PanelPage::topic(self))
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        PanelPage::draw(self, texts, milliseconds, window)
    }
}

impl Page for BoardPage {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    fn topic(&self) -> Option<Topic> {
        Some(Topic::NAME)
    }
    fn belongs_to(&mut self, owner: Option<Owner>) {
        self.owner = owner;
    }
    fn point_at(&mut self, number: usize) {
        BoardPage::point_at(self, number);
    }
    /// The gap is a letter here, though its key stands for "yes" elsewhere. A pad has a button for it.
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if let Some(letter) = touch.typed {
            self.type_letter(letter);
            return None;
        }
        if touch.buttons & button::WEST != 0 && touch.has_help {
            self.type_letter(' ');
            return None;
        }
        self.press(touch.pressed)
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        BoardPage::draw(self, texts, milliseconds, window)
    }
}

impl Page for ControlsPage {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if !self.is_waiting() {
            return self.press(touch.pressed);
        }
        // Every button and key is only a button or key now.
        match (touch.key, number_of(touch.buttons)) {
            (Some(key), _) => self.take_key(key),
            (None, 0) => None,
            (None, button) => self.take_button(button),
        }
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        ControlsPage::draw(self, texts, milliseconds, window)
    }
    fn topic(&self) -> Option<Topic> {
        (!self.is_waiting()).then_some(Topic::CHOOSE_OR_GO_BACK)
    }
    fn point_at(&mut self, number: usize) {
        ControlsPage::point_at(self, number);
    }
}

/// The choice of the team with the pig beside it.
struct Teams<'a> {
    page: TeamPage,
    stand: Stand,
    company: &'a Company,
    random: Random,
    /// When it was shown first, and how many passes have gone by since.
    since: Option<u32>,
    passes: u32,
    part: f32,
}

impl Page for Teams<'_> {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.page.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        self.page.press(touch.pressed)
    }
    fn point_at(&mut self, number: usize) {
        self.page.point_at(number);
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        /// The one who shows the uniform has seen a little of the world.
        const RANK: i32 = 1;
        let now = milliseconds;
        let passes = (now - *self.since.get_or_insert(now)) as f32 / PASS;
        while self.passes <= passes as u32 {
            self.passes += 1;
            let shown = Shown { nation: in_battle(self.page.nation()) as usize, rank: RANK };
            self.stand.step(Some((0, shown)), &self.company.movements, &mut self.random);
        }
        self.part = passes.fract();
        self.page.draw(texts, &self.stand, self.part, milliseconds, window)
    }
    fn leave(&mut self) {
        self.stand.leave();
        self.page.sheet.leave();
    }
    fn draw_between(&self, gpu: &Card, renderer: &mut Drawer, window: (u32, u32)) {
        self.stand.draw(gpu, renderer, self.company, self.part, window);
    }
}

/// What comes after the menus.
pub enum Goes {
    /// With a squad, and whether it comes out of a file.
    ToWar(Box<War>, bool),
    /// The program ends.
    End,
}

/// Where the panel before the game leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leads {
    ToGame,
    ToFiles,
    Out,
}

/// Goes on with what a page gives while the window is open.
macro_rules! unless_closed {
    ($step:expr) => {
        match $step? {
            Some(value) => value,
            None => return Ok(None),
        }
    };
}

impl App<'_> {
    pub(crate) fn show(&mut self, page: &mut dyn Page, hud: &Hud) -> Result<Option<Wanted>, String> {
        page.sheet().renew(self.files)?;
        let (gpu, renderer) = self.screen.parts();
        let canvas = Canvas::new(gpu, renderer, &page.sheet().art)?;
        // The pages count on where they have stopped.
        let (mut clock, pace) = (self.page_clock, self.pace());
        clock.open();
        if page.sheet().has_left() {
            page.sheet().enter();
        }
        /// No page takes so long to go.
        const LONG: u32 = 4000;
        // The boards go before the next page comes.
        let (mut leaves_with, mut spots, mut leaves_since) = (None, Vec::new(), None);
        journal::page(page.name());
        let topic = self.topic.clone();
        let wanted = self.on_touch(|screen, sound, touch, milliseconds| {
            page.belongs_to(touch.owner);
            let takes_keys = leaves_with.is_none() && page.sheet().takes_keys();
            let at = on_page(screen.size(), touch.mouse.at);
            let number = spot_at(&spots, at);
            if let Some(number) = number.filter(|_| takes_keys && touch.mouse.has_moved) {
                page.point_at(number);
            }
            let wanted = match takes_keys {
                true if touch.mouse.chose => page.click(number, at),
                true => page.touch(touch),
                false => None,
            };
            let stays = matches!(wanted, Some(Wanted::Sound(_) | Wanted::Assign(_) | Wanted::Set { .. } | Wanted::Style | Wanted::Pick { .. }));
            if wanted.is_some() && !stays {
                page.leave();
                leaves_with = wanted.clone();
                leaves_since = Some(milliseconds);
            }
            for (number, volume) in page.sheet().clicks.drain(..) {
                sound.click(number, volume);
            }
            topic.set(page.topic().filter(|_| leaves_with.is_none()));
            let size = screen.size();
            page.sheet().in_window(size);
            let drawing = page.draw(hud.texts(), clock.at(milliseconds, pace), size);
            // Pictures come all the same then, so the watcher does not see it.
            if leaves_since.is_some_and(|since| milliseconds - since > LONG) {
                journal::note(&format!("STANDS STILL: {} has not gone after {} s", page.name(), LONG / 1000));
                leaves_since = None;
            }
            let (gpu, renderer) = screen.parts();
            canvas.draw_with(gpu, renderer, &drawing, size, |gpu, renderer| page.draw_between(gpu, renderer, size));
            let told = page.notice();
            if !told.is_empty() {
                screen.begin_overlay();
                let (gpu, renderer) = screen.parts();
                hud.draw_choice(gpu, renderer, &told, 0, size);
            }
            if let Some(notice) = touch.notice {
                screen.begin_overlay();
                let (gpu, renderer) = screen.parts();
                hud.draw_choice(gpu, renderer, &notice.words(Language::of(hud.texts())), 0, size);
            }
            spots = drawing.spots;
            Ok(if stays { wanted } else { leaves_with.clone().filter(|_| page.sheet().has_left()) })
        })?;
        self.page_clock = clock;
        canvas.close(self.screen.parts().1);
        Ok(wanted)
    }

    /// The first thing one sees. `false`: the window was closed.
    pub(crate) fn title(&mut self) -> Result<bool, String> {
        let (is_sharp, is_wide) = (self.has_sharp_drawings(), self.settings.is_on(Setting::Wide));
        let title = Title::load(self.files)?;
        let title = if is_sharp { title.redrawn() } else { title };
        // The page is white, and goes on beside it.
        let around = if is_wide { Around::Corner(title.corner()) } else { Around::Black };
        let (in_boxes, mut shown) = (!self.looks().is_tidy, None);
        journal::page("title");
        let done = self.on_page(|screen, _, pressed, milliseconds| {
            let wave = Title::wave(milliseconds);
            if shown.replace(wave) != Some(wave) {
                let Picture { size: (width, height), pixels } = title.picture(wave, in_boxes);
                screen.set_page((width as u32, height as u32), &pixels, is_sharp, around)?;
            }
            screen.draw_still();
            Ok((pressed != 0).then_some(()))
        })?;
        Ok(done.is_some())
    }

    /// Main menu and everything behind it, until somebody goes to war or has enough.
    pub(crate) fn menus(&mut self, hud: &Hud, random: &mut Random) -> Result<Option<Goes>, String> {
        let language = Language::of(hud.texts());
        let mut panel = PanelPage::load(self.files, self.own.sound)?.with_settings(choices::title(language));
        let mut table = Table::default();
        loop {
            match unless_closed!(self.show(&mut panel, hud)) {
                Wanted::AskToQuit => {
                    if unless_closed!(self.ask(About::Quitting, hud)) == Wanted::Yes {
                        return Ok(Some(Goes::End));
                    }
                    panel.go_back_to(Panel::Main);
                }
                Wanted::Sound(sound) => {
                    self.own.sound = sound;
                    self.keep_own();
                }
                Wanted::Controls => {
                    self.controls(hud)?;
                    if self.is_closed {
                        return Ok(None);
                    }
                }
                Wanted::Settings => {
                    self.change_settings(language, hud)?;
                    if self.is_closed {
                        return Ok(None);
                    }
                }
                Wanted::Credits => {
                    let mut page = CreditsPage::load(self.files)?;
                    unless_closed!(self.show(&mut page, hud));
                }
                Wanted::Several => {
                    unless_closed!(self.party(&mut table, hud, random));
                    panel.go_back_to(Panel::Main);
                }
                Wanted::NewGame => match unless_closed!(self.new_squad(hud, random)) {
                    Some(war) => return Ok(Some(Goes::ToWar(Box::new(war), false))),
                    None => panel.go_back_to(Panel::OnePlayer),
                },
                Wanted::LoadGame => {
                    let mut files = FilesPage::load(self.files, false, self.kept(hud.texts()))?;
                    match unless_closed!(self.show(&mut files, hud)) {
                        Wanted::Load(place) => match read(&self.save_file(place)) {
                            Ok(war) => return Ok(Some(Goes::ToWar(Box::new(war), true))),
                            Err(trouble) => journal::note(&trouble.to_string()),
                        },
                        Wanted::ToMain => panel.go_back_to(Panel::Main),
                        _ => panel.go_back_to(Panel::OnePlayer),
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn ask(&mut self, about: About, hud: &Hud) -> Result<Option<Wanted>, String> {
        let mut page = QuestionPage::load(self.files, about)?;
        self.show(&mut page, hud)
    }

    /// Every change counts at once and is kept.
    fn change_settings(&mut self, language: Language, hud: &Hud) -> Result<(), String> {
        let mut page = SettingsPage::load(self.files, choices::title(language), choices::topics(&self.settings_now(), language))?;
        while let Some(Wanted::Set { topic, row, value }) = self.show(&mut page, hud)? {
            self.change(|settings| choices::choose(settings, topic, row, value))?;
            page.set(choices::topics(&self.settings, language));
        }
        Ok(())
    }

    /// Alt and Enter change the window, too, without telling the settings.
    fn settings_now(&self) -> Settings {
        let mut settings = self.settings.clone();
        let mode = if self.window.shape().is_borderless { "borderless" } else { "window" };
        settings.set(Setting::WindowMode, mode).expect("one of its values");
        settings
    }

    fn change(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        self.settings = self.settings_now();
        change(&mut self.settings);
        journal::note(&format!("style {:?}: {}", self.settings.preset(), self.settings.write().replace('\n', ", ")));
        self.window.set_borderless(self.settings.get(Setting::WindowMode) == "borderless");
        self.take_over()?;
        self.keep_settings();
        Ok(())
    }

    /// The panel before the game, until somebody plays, wants other files or has enough.
    pub fn launcher(&mut self) -> Result<Leads, String> {
        let hud = self.hud()?;
        let leads = self.launcher_with(&hud);
        hud.close(self.screen.parts().1);
        leads
    }

    fn launcher_with(&mut self, hud: &Hud) -> Result<Leads, String> {
        let language = Language::of(hud.texts());
        let mut panel = PanelPage::launcher(self.files, choices::launcher(&self.settings, language))?;
        loop {
            match self.show(&mut panel, hud)? {
                Some(Wanted::Play) => return Ok(Leads::ToGame),
                Some(Wanted::GameFiles) => return Ok(Leads::ToFiles),
                Some(Wanted::Style) => {
                    self.change(choices::turn_style)?;
                    panel.set_launcher(choices::launcher(&self.settings, language));
                }
                _ => return Ok(Leads::Out),
            }
        }
    }

    fn keep_settings(&self) {
        let text = format!("# Written by the game. Every value it knows stands in the settings of the menu.\n{}", self.settings.write());
        let written = self.settings_file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&self.settings_file, text));
        if let Err(e) = written {
            journal::note(&format!("{}: {e}", self.settings_file.display()));
        }
    }

    fn controls(&mut self, hud: &Hud) -> Result<(), String> {
        let mut page = ControlsPage::load(self.files, self.own.assignment)?;
        while let Some(Wanted::Assign(assignment)) = self.show(&mut page, hud)? {
            self.own.assignment = assignment;
            self.keep_own();
        }
        Ok(())
    }

    /// The nation, then the name. The inner nothing: the player went back to the menu.
    fn new_squad(&mut self, hud: &Hud, random: &mut Random) -> Result<Option<Option<War>>, String> {
        let nations: Vec<usize> = (0..NATIONS).map(|nation| in_battle(nation) as usize).collect();
        let company = self.company_of(&nations, None)?;
        let war = self.new_squad_of(&company, hud, random);
        company.close(self.screen.parts().1);
        war
    }

    fn new_squad_of(&mut self, company: &Company, hud: &Hud, random: &mut Random) -> Result<Option<Option<War>>, String> {
        let mut teams =
            Teams { page: TeamPage::load(self.files)?, stand: Stand::new(Spot::Team), company, random: *random, since: None, passes: 0, part: 0.0 };
        loop {
            let Wanted::Team(nation) = unless_closed!(self.show(&mut teams, hud)) else { return Ok(Some(None)) };
            let mut war = War::new(nation, random);
            match unless_closed!(self.name(Naming::Squad, &mut war, 0, hud, random)) {
                Wanted::Named(_) => return Ok(Some(Some(war))),
                Wanted::ToMain => return Ok(Some(None)),
                _ => (teams.since, teams.passes, teams.stand) = (None, 0, Stand::new(Spot::Team)),
            }
        }
    }

    /// The board of letters. What it gives is a [`Wanted::Named`], or the player went back.
    pub(crate) fn letters(&mut self, naming: Naming, old: Letters, hud: &Hud) -> Result<Option<Wanted>, String> {
        let mut page = BoardPage::load(self.files, naming, old, hud.texts())?;
        self.show(&mut page, hud)
    }

    /// The board of letters for the squad or one of its pigs. A new name counts at once.
    pub(crate) fn name(&mut self, naming: Naming, war: &mut War, pig: usize, hud: &Hud, random: &mut Random) -> Result<Option<Wanted>, String> {
        let texts = hud.texts();
        let of_menus = |number| texts.of_menus(number);
        let old = match naming {
            Naming::Squad => war.squad_name(),
            Naming::Pig => &war.members()[pig].name,
            Naming::Code | Naming::Address => return Err("a squad has no such word".into()),
        };
        let old = old.letters(of_menus);
        let wanted = unless_closed!(self.letters(naming, old, hud));
        if let Wanted::Named(Some(name)) = &wanted {
            match naming {
                Naming::Squad => war.rename_squad(name.clone()),
                Naming::Pig => war.rename(pig, name.clone()),
                Naming::Code | Naming::Address => {}
            }
            war.heed_name(&Secrets::read(of_menus), of_menus, random);
        }
        Ok(Some(wanted))
    }

    /// The page on which a squad is put into a file. `Some(true)`: it is in one.
    pub(crate) fn put_away(&mut self, war: &War, hud: &Hud) -> Result<Option<Wanted>, String> {
        loop {
            let mut page = FilesPage::load(self.files, true, self.kept(hud.texts()))?;
            let wanted = unless_closed!(self.show(&mut page, hud));
            let Wanted::Save(place) = wanted else { return Ok(Some(wanted)) };
            let Err(trouble) = save(&self.save_file(place), war) else { return Ok(Some(wanted)) };
            // The squad is still there: the player may try another place, or go on without.
            journal::note(&format!("not saved: {trouble}"));
            if self.script.is_none() {
                self.window.tell(&match Language::of(hud.texts()) {
                    Language::German => format!("Die Truppe wurde nicht gespeichert. Ist die Platte voll oder der Ordner gesperrt?\n\n{trouble}"),
                    Language::English => format!("The squad was not saved. Is the disk full, or the folder locked?\n\n{trouble}"),
                    Language::French => format!("L'équipe n'a pas été sauvegardée. Le disque est-il plein, ou le dossier verrouillé ?\n\n{trouble}"),
                    Language::Spanish => format!("El equipo no se ha guardado. ¿Está lleno el disco, o la carpeta bloqueada?\n\n{trouble}"),
                });
            }
        }
    }

    /// The first one has the name the only one had before there were eight.
    fn save_file(&self, place: usize) -> PathBuf {
        self.saves.join(if place == 0 { "squad.hogswar".to_string() } else { format!("squad-{}.hogswar", place + 1) })
    }

    fn kept(&self, texts: &Texts) -> [Option<Kept>; PLACES] {
        std::array::from_fn(|place| read(&self.save_file(place)).ok().map(|war| Kept::of(&war, texts)))
    }

    /// Without this file everything goes on; the settings are only lost at the end.
    pub(crate) fn keep_own(&mut self) {
        if let Err(trouble) = self.own.save(&self.saves.join("player.txt")) {
            journal::note(&trouble.to_string());
        }
        if let Some(sound) = &mut self.sound {
            sound.set_volumes(self.own.sound.percent());
            sound.set_mono(self.own.sound.mode == Mode::Mono);
        }
    }
}

const _: () = assert!(ACCEPT & (BACK | ESCAPE) == 0 && ESCAPE == keys::START);
