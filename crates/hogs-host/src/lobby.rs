//! Playing with other PCs of the home network: the list of rooms, a room from inside, and the way from there into a battle and back.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_render::hud::text::{letters, Letters, Texts};
use hogs_render::hud::Hud;
use hogs_render::pages::help::Topic;
use hogs_render::pages::menu::board::{BoardPage, Naming};
use hogs_render::pages::menu::levels::{rule_words, By, LevelsPage};
use hogs_render::pages::menu::lobby::{Line, LobbyPage, Section};
use hogs_render::pages::menu::party_squad::PartySquadPage;
use hogs_render::pages::menu::players::{Holder, Owner};
use hogs_render::pages::menu::question::{About, QuestionPage};
use hogs_render::pages::menu::{Sheet, Wanted};
use hogs_render::pages::Drawing;
use hogs_render::{Card, Drawer};
use hogs_sim::chance::{Code, Feature, Features};
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, PartySquad, Roll, Rule, Several, PLACES};
use hogs_sim::war::{in_battle, Name, Secrets};

use crate::background::{Brush, Finer};
use crate::app::{App, Touch};
use crate::career::Troop;
use crate::choices::{Language, Words};
use crate::journal;
use crate::menus::Page;
use crate::nearby::{Found, Search, PORT};
use crate::online::{Link, HOST};
use crate::room::{sum_of_files, Hurdle, Mine, News, Pick, Refusal, Room, Seat, Standing, Visit};

macro_rules! unless_closed {
    ($step:expr) => {
        match $step? {
            Some(value) => value,
            None => return Ok(None),
        }
    };
}

/// So long one waits after a battle until the host has the room open again.
const COMES_BACK: Duration = Duration::from_secs(120);

/// The lines at the left of both pages.
mod rooms {
    pub const LIST: usize = 0;
    pub const OPEN: usize = 1;
    pub const ADDRESS: usize = 2;
    /// A row of the list, as if it were a line.
    pub const FOUND: usize = 100;
}

mod inside {
    pub const PLACES: usize = 0;
    pub const LEVEL: usize = 1;
    pub const RULES: usize = 2;
    pub const TEAM: usize = 3;
    // The address of this PC is only to be read.
    pub const BEGIN: usize = 5;
}

const NETWORK: Words = ["NETZWERK", "NETWORK", "RÉSEAU", "RED"];

fn said(language: Language, words: Words) -> Letters {
    letters(words[language as usize])
}

fn row(name: Letters, value: Letters) -> Line {
    Line { name, value, ..Line::default() }
}

fn told(language: Language, lines: &[Words]) -> Vec<Line> {
    lines.iter().map(|&words| row(said(language, words), Vec::new())).collect()
}

fn lot() -> u32 {
    RandomState::new().build_hasher().finish() as u32
}

/// Two lines that say why somebody is not in, or not any more.
fn refusal_words(language: Language, refusal: &Refusal) -> Vec<Letters> {
    const NO: Words = ["DIESER RAUM PASST NICHT", "THIS ROOM DOES NOT FIT", "CETTE SALLE NE CONVIENT PAS", "ESTA SALA NO ENCAJA"];
    const SHUT: Words = ["DER RAUM IST ZU", "THE ROOM IS CLOSED", "LA SALLE EST FERMÉE", "LA SALA ESTÁ CERRADA"];
    let here = env!("CARGO_PKG_VERSION");
    match refusal {
        Refusal::Version(there) => {
            let words = match language {
                Language::German => format!("DORT LÄUFT {there}, HIER {here}"),
                Language::English => format!("THEY HAVE {there}, YOU HAVE {here}"),
                Language::French => format!("LÀ-BAS {there}, ICI {here}"),
                Language::Spanish => format!("ALLÍ {there}, AQUÍ {here}"),
            };
            vec![said(language, NO), letters(&words)]
        }
        Refusal::Full => vec![said(language, NO), said(language, ["ALLE PLÄTZE SIND BESETZT", "ALL PLACES ARE TAKEN", "TOUTES LES PLACES SONT PRISES", "TODAS LAS PLAZAS ESTÁN OCUPADAS"])],
        Refusal::Gone => vec![said(language, SHUT), said(language, ["DORT ANTWORTET NIEMAND", "NOBODY ANSWERS THERE", "PERSONNE NE RÉPOND", "NADIE RESPONDE"])],
        Refusal::Nonsense => vec![said(language, NO), said(language, ["DORT LÄUFT ETWAS ANDERES", "SOMETHING ELSE RUNS THERE", "AUTRE CHOSE TOURNE LÀ-BAS", "ALLÍ HAY OTRA COSA"])],
    }
}

/// What a level is called, also one made by lot.
fn level_name(texts: &Texts, language: Language, pick: &Pick) -> Letters {
    match pick {
        Pick::Level(group, level) => group.levels().get(*level).map_or_else(Vec::new, |level| texts.of_menus(level.name).to_vec()),
        Pick::Word { word, .. } => word.clone(),
        Pick::Wishes { .. } => said(language, ["ZUFALLSLEVEL", "RANDOM LEVEL", "NIVEAU ALÉATOIRE", "NIVEL AL AZAR"]),
    }
}

/// The list of rooms, as they come and go.
struct RoomsPage<'t> {
    page: LobbyPage,
    /// Nothing: there is no network at all.
    search: Option<Search>,
    found: Vec<Found>,
    texts: &'t Texts,
    language: Language,
    notice: Vec<Letters>,
}

fn room_lines(texts: &Texts, language: Language, found: &[Found]) -> Vec<Line> {
    if found.is_empty() {
        return told(language, &[["SUCHT RÄUME ...", "LOOKING FOR ROOMS ...", "CHERCHE ...", "BUSCANDO SALAS ..."]]);
    }
    let lines = found.iter().take(LobbyPage::LINES / 2).flat_map(|Found { notice, .. }| {
        let free = if notice.free == 0 {
            said(language, ["VOLL", "FULL", "PLEIN", "LLENA"])
        } else {
            [notice.free.to_string().into_bytes(), b" ".to_vec(), said(language, ["FREI", "FREE", "LIBRES", "LIBRES"])].concat()
        };
        let level = notice.level.map_or_else(|| said(language, ["ZUFALLSLEVEL", "RANDOM LEVEL", "AU HASARD", "AL AZAR"]), |(group, level)| level_name(texts, language, &Pick::Level(group, level)));
        [
            Line { is_open: true, ..row(notice.name.clone(), free) },
            // The version only says something if it is another one. Then the level does not matter.
            Line { goes_with: true, ..row([b"  ".to_vec(), if notice.version == env!("CARGO_PKG_VERSION") { level } else { letters(&notice.version) }].concat(), Vec::new()) },
        ]
    });
    lines.collect()
}

fn room_sections(texts: &Texts, language: Language, found: &[Found]) -> Vec<Section> {
    let section = |name: Words, lines| Section { name: said(language, name), lines, ..Section::default() };
    vec![
        section(["RÄUME", "ROOMS", "SALLES", "SALAS"], room_lines(texts, language, found)),
        Section { leads_away: true, ..section(["RAUM ÖFFNEN", "OPEN A ROOM", "OUVRIR", "ABRIR SALA"], told(language, &[
            ["ANDERE SEHEN IHN", "OTHERS SEE THE ROOM", "LES AUTRES LA VOIENT", "LOS DEMÁS LA VEN"], ["UND KOMMEN HEREIN", "AND COME IN", "ET ENTRENT", "Y ENTRAN"],
        ])) },
        Section { leads_away: true, ..section(["PER ADRESSE", "BY ADDRESS", "PAR ADRESSE", "POR DIRECCIÓN"], told(language, &[
            ["WENN EIN RAUM", "IF A ROOM", "SI UNE SALLE", "SI UNA SALA"], ["IN DER LISTE FEHLT", "IS NOT IN THE LIST", "MANQUE DANS LA LISTE", "NO ESTÁ EN LA LISTA"],
        ])) },
    ]
}

impl Page for RoomsPage<'_> {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.page.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if touch.pressed != 0 { self.notice.clear() }
        let wanted = self.page.press(touch.pressed);
        self.chosen(wanted)
    }
    fn draw(&mut self, _: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        if let Some(search) = &mut self.search { self.found = search.look() }
        self.page.set(room_sections(self.texts, self.language, &self.found));
        self.page.draw(milliseconds, window)
    }
    fn topic(&self) -> Option<Topic> {
        Some(Topic::CHOOSE_OR_GO_BACK)
    }
    fn point_at(&mut self, number: usize) {
        self.page.point_at(number);
    }
    fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
        self.notice.clear();
        let wanted = self.page.click(number);
        self.chosen(wanted)
    }
    fn notice(&self) -> Vec<Letters> {
        self.notice.clone()
    }
}

impl RoomsPage<'_> {
    /// What can be seen to be in vain is told at once.
    fn chosen(&mut self, wanted: Option<Wanted>) -> Option<Wanted> {
        let Some(Wanted::Pick { section, line, .. }) = wanted else { return wanted };
        let number = line.filter(|_| section == rooms::LIST)? / 2;
        let notice = &self.found.get(number)?.notice;
        let refusal = match () {
            _ if notice.version != env!("CARGO_PKG_VERSION") => Refusal::Version(notice.version.clone()),
            _ if notice.free == 0 => Refusal::Full,
            _ => return Some(Wanted::Go(rooms::FOUND + number)),
        };
        self.notice = refusal_words(self.language, &refusal);
        None
    }
}

/// On which side of a room one is.
enum At {
    Host(Room),
    Guest(Visit),
}

/// What the host keeps to open the same room again after a battle, and what the others do.
enum Back {
    Host { door: TcpListener, name: Letters, standing: Box<Standing> },
    Guest(SocketAddr),
}

/// The host has begun the battle.
struct Start {
    pass: u32,
    seed: u32,
    names: Vec<(i32, Letters)>,
}

/// A room while one is in it, whatever page is shown.
struct Inside<'f> {
    at: At,
    mine: Mine,
    files: &'f dyn Files,
    texts: &'f Texts,
    /// The battle as it was seen last. With another one everybody has to say again that they are ready, and the files are others.
    seen: Option<(Pick, PartyRules)>,
    /// The battle begins, or one is out.
    start: Option<Start>,
    out: Option<Refusal>,
    /// The host could begin at the last picture.
    could_begin: bool,
    /// Until then a room that does not answer is asked again.
    patience: Option<(SocketAddr, Instant)>,
    /// Each PC begins to paint the level while everybody is still in the room. Nobody waits for that.
    brush: Brush,
    finer: Finer,
}

impl Inside<'_> {
    fn standing(&self) -> Option<&Standing> {
        match &self.at {
            At::Host(room) => Some(&room.standing),
            At::Guest(visit) => visit.standing.as_ref(),
        }
    }

    fn me(&self) -> u8 {
        if let At::Guest(visit) = &self.at { visit.me } else { HOST }
    }

    /// What is mine has changed.
    fn say(&mut self) {
        let mine = self.mine.clone();
        match &mut self.at {
            At::Host(room) => {
                room.name = squad_name(&mine.squad, self.texts);
                room.change(|standing| {
                    for seat in &mut standing.seats {
                        if matches!(seat, Seat::Person { pc: HOST, .. }) { *seat = Seat::Person { pc: HOST, mine: mine.clone() } }
                    }
                });
            }
            At::Guest(visit) => visit.say(mine),
        }
    }

    /// For every picture: hears what has come, and answers what follows from it.
    fn look(&mut self) {
        let mut has_changed = false;
        match &mut self.at {
            At::Host(room) => { room.look(); }
            At::Guest(visit) => match visit.look() {
                News::Nothing => {}
                News::Changed => (has_changed, self.patience) = (true, None),
                News::Start { pass, seed, names } => self.start = Some(Start { pass, seed, names }),
                News::Out(refusal) => match self.patience.filter(|(_, until)| Instant::now() < *until) {
                    Some((at, _)) => match Visit::begin(at) {
                        Ok(visit) => self.at = At::Guest(visit),
                        Err(refusal) => self.out = Some(refusal),
                    },
                    None => self.out = Some(refusal),
                },
            },
        }
        let Some(standing) = self.standing().cloned() else { return };
        let before = self.mine.clone();
        let now = (standing.pick.clone(), standing.rules);
        if self.seen.as_ref() != Some(&now) {
            if self.seen.as_ref().is_none_or(|(pick, _)| *pick != now.0) {
                // Without the files the other PCs hear that they are not the same.
                self.mine.files = sum_of_files(self.files, &standing).unwrap_or_else(|trouble| { journal::note(&trouble); 0 });
            }
            self.mine.is_ready = false;
            self.seen = Some(now);
        }
        if let Some((beginning, _)) = standing.beginning(0, |number| self.texts.of_menus(number)) {
            self.brush.paint(&beginning.choice, self.finer);
        }
        // No two have the same team. Whoever sits further down takes another one.
        let squads = standing.seats.iter().take_while(|seat| !matches!(seat, Seat::Person { pc, .. } if *pc == self.me()));
        let is_taken = squads.filter_map(squad_of).any(|squad| squad.nation == self.mine.squad.nation);
        if is_taken {
            self.change_team(&standing);
        }
        let is_known = standing.mine(self.me()) == Some(&self.mine);
        if self.mine != before || has_changed && !is_known && standing.mine(self.me()).is_some_and(|seen| seen.files == 0) {
            self.say();
        }
    }

    fn change_team(&mut self, standing: &Standing) {
        let (mut several, at) = dressing(standing, self.me(), &self.mine.squad);
        several.change_team(at, &mut Random(lot()));
        self.mine.squad = several.squads[at].roll();
    }
}

fn squad_of(seat: &Seat) -> Option<&Roll> {
    match seat {
        Seat::Free => None,
        Seat::Computer(squad) | Seat::Person { mine: Mine { squad, .. }, .. } => Some(squad),
    }
}

/// All squads of a room, for the page of one of them, and which one that is.
fn dressing(standing: &Standing, me: u8, mine: &Roll) -> (Several, usize) {
    let mut squads = Vec::new();
    let mut at = 0;
    for seat in &standing.seats {
        let is_mine = matches!(seat, Seat::Person { pc, .. } if *pc == me);
        if is_mine { at = squads.len() }
        squads.extend(if is_mine { Some(mine) } else { squad_of(seat) }.and_then(PartySquad::of_roll));
    }
    (Several::to_dress(squads, standing.rules), at)
}

/// As it is called here.
fn squad_name(squad: &Roll, texts: &Texts) -> Letters {
    squad.name.clone().unwrap_or_else(|| Name::of_squad(squad.nation).letters(|number| texts.of_menus(number)))
}

/// Where others find this PC. Nothing is sent for it: the system only says which way a packet would go.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(10, 255, 255, 255), 1)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(address) if !address.ip().is_unspecified() => Some(*address.ip()),
        _ => None,
    }
}

/// How a room looks from one of its places.
fn inside_sections(texts: &Texts, language: Language, standing: Option<&Standing>, me: u8, hurdle: Option<Hurdle>, address: Option<Ipv4Addr>) -> Vec<Section> {
    let is_host = me == HOST;
    let section = |name: Words, lines| Section { name: said(language, name), lines, ..Section::default() };
    let Some(standing) = standing else {
        return vec![section(["PLÄTZE", "PLACES", "PLACES", "PLAZAS"], told(language, &[["WARTET AUF DEN", "WAITING FOR THE", "EN ATTENTE", "ESPERANDO AL"], ["GASTGEBER ...", "HOST ...", "DE L'HÔTE ...", "ANFITRIÓN ..."]]))];
    };
    let ready = said(language, ["BEREIT", "READY", "PRÊT", "LISTO"]);
    let mut lines = Vec::new();
    for (number, seat) in (1..).zip(&standing.seats) {
        let called = |name: Letters| [format!("{number} ").into_bytes(), name].concat();
        match seat {
            Seat::Free => lines.push(Line { is_open: is_host, ..row(called(said(language, ["FREI", "FREE", "LIBRE", "LIBRE"])), Vec::new()) }),
            Seat::Computer(_) => lines.push(Line { is_open: is_host, ..row(called(b"CPU".to_vec()), ready.clone()) }),
            Seat::Person { pc, mine } => {
                let holder = said(language, if mine.holder == Some(Holder::Keyboard) { ["TASTATUR", "KEYBOARD", "CLAVIER", "TECLADO"] } else { ["PAD", "PAD", "MANETTE", "MANDO"] });
                let state = match () {
                    _ if *pc == HOST => said(language, ["GASTGEBER", "HOST", "HÔTE", "ANFITRIÓN"]),
                    _ if mine.is_ready => ready.clone(),
                    _ => said(language, ["WÄHLT", "CHOOSING", "CHOISIT", "ELIGE"]),
                };
                lines.push(row(called(squad_name(&mine.squad, texts)), Vec::new()));
                lines.push(Line { goes_with: true, ..row([b"   ".to_vec(), holder].concat(), state) });
            }
        }
    }
    let is_ready = standing.mine(me).is_some_and(|mine| mine.is_ready);
    let below: [Words; 2] = match hurdle {
        _ if !is_host && is_ready => [["WARTET AUF DEN", "WAITING FOR THE", "EN ATTENTE", "ESPERANDO AL"], ["GASTGEBER ...", "HOST ...", "DE L'HÔTE ...", "ANFITRIÓN ..."]],
        _ if !is_host => [["SAG BEREIT, WENN", "SAY READY WHEN", "DIS QUE TU ES PRÊT", "DI QUE ESTÁS LISTO"], ["DU SO WEIT BIST", "YOU ARE", "QUAND TU L'ES", "CUANDO LO ESTÉS"]],
        Some(Hurdle::TooFew) => [["WARTET AUF", "WAITING FOR", "EN ATTENTE DE", "ESPERANDO A"], ["MITSPIELER ...", "PLAYERS ...", "JOUEURS ...", "JUGADORES ..."]],
        Some(Hurdle::TooMany) => [["DAS LEVEL IST NICHT", "THIS LEVEL IS NOT", "CE NIVEAU N'EST PAS", "ESTE NIVEL NO ES"], ["FÜR SO VIELE", "FOR SO MANY", "POUR AUTANT", "PARA TANTOS"]],
        Some(Hurdle::NotReady) => [["NOCH SIND NICHT", "NOT EVERYBODY", "TOUS NE SONT", "AÚN NO ESTÁN"], ["ALLE BEREIT", "IS READY", "PAS PRÊTS", "TODOS LISTOS"]],
        Some(Hurdle::Files(_)) => [["EIN PC HAT ANDERE", "ONE PC HAS OTHER", "UN PC A D'AUTRES", "UN PC TIENE OTROS"], ["SPIELDATEN", "GAME FILES", "FICHIERS DU JEU", "ARCHIVOS"]],
        None => [["ALLE SIND BEREIT", "ALL ARE READY", "TOUS SONT PRÊTS", "TODOS LISTOS"], ["", "", "", ""]],
    };
    lines.resize(LobbyPage::LINES - 2, Line::default());
    lines.extend(told(language, &below));
    let shown: Vec<Line> = lines.iter().map(|line| Line { is_open: false, ..line.clone() }).collect();
    let rules = Rule::ALL.into_iter().map(|rule| {
        let [name, value] = rule_words(texts, standing.rules, rule);
        Line { is_open: is_host, ..row(name, value) }
    }).collect();
    let mine = standing.mine(me).map(|mine| row(squad_name(&mine.squad, texts), Vec::new()));
    let mut address = address.map_or_else(Vec::new, |address| [told(language, &[["DIESER PC:", "THIS PC:", "CE PC :", "ESTE PC:"]]), vec![row(address.to_string().into_bytes(), Vec::new()), Line::default()]].concat());
    address.extend(told(language, &[
        ["KOMMT NIEMAND REIN?", "NOBODY CAN COME IN?", "PERSONNE N'ENTRE ?", "¿NO ENTRA NADIE?"],
        ["DIE FIREWALL MUSS", "THE FIREWALL HAS TO", "LE PARE-FEU DOIT", "EL CORTAFUEGOS DEBE"],
        ["PORT 47801 ERLAUBEN", "ALLOW PORT 47801", "OUVRIR LE PORT 47801", "ABRIR PUERTO 47801"],
        ["(TCP UND UDP)", "(TCP AND UDP)", "(TCP ET UDP)", "(TCP Y UDP)"],
    ]));
    let last: Words = match () {
        _ if is_host => ["BEGINNEN", "BEGIN", "COMMENCER", "EMPEZAR"],
        _ if is_ready => ["NICHT BEREIT", "NOT READY", "PAS PRÊT", "NO LISTO"],
        _ => ["BEREIT", "READY", "PRÊT", "LISTO"],
    };
    vec![
        section(["PLÄTZE", "PLACES", "PLACES", "PLAZAS"], lines),
        Section { leads_away: is_host, ..section(["LEVEL", "LEVEL", "NIVEAU", "NIVEL"], vec![row(level_name(texts, language, &standing.pick), Vec::new())]) },
        section(["REGELN", "RULES", "RÈGLES", "REGLAS"], rules),
        Section { leads_away: true, ..section(["MEIN TEAM", "MY TEAM", "MON ÉQUIPE", "MI EQUIPO"], mine.into_iter().collect()) },
        if is_host { section(["ADRESSE", "ADDRESS", "ADRESSE", "DIRECCIÓN"], address) } else { Section::default() },
        Section { is_dark: is_host && hurdle.is_some(), ..section(last, shown) },
    ]
}

/// Everything on these pages that does not fit, in the worst case and the language of the files. For tests.
pub fn too_wide(files: &dyn Files) -> Result<Vec<(Letters, Letters)>, String> {
    let texts = Texts::load(files)?;
    let language = Language::of(&texts);
    let mut page = LobbyPage::load(files, said(language, NETWORK))?;
    let mut wide = Vec::new();
    let squad = |nation: usize| PartySquad::of_roll(&Roll { nation, name: Some(b"BONSAI QUIEKER"[..13].to_vec()), pigs: (0..8).map(|number| hogs_sim::several::Recruit { calling: 0, number, name: None }).collect() }).expect("a squad").roll();
    for (holder, is_ready) in [(Holder::Keyboard, true), (Holder::Pad(1), false)] {
        let person = |pc: u8| Seat::Person { pc, mine: Mine { squad: squad(pc.into()), holder: Some(holder), is_ready, files: 0 } };
        for pick in Group::ALL.into_iter().flat_map(|group| (0..group.levels().len()).map(move |level| Pick::Level(group, level))).chain([Pick::Wishes { is_slaughter: false, features: Features::default(), lot: 0 }]) {
            let found = Found { at: (Ipv4Addr::LOCALHOST, 1).into(), notice: crate::nearby::Notice { name: squad_name(&squad(0), &texts), version: env!("CARGO_PKG_VERSION").into(), level: if let Pick::Level(group, level) = pick { Some((group, level)) } else { None }, free: 3 } };
            page.set(room_sections(&texts, language, &[found]));
            wide.extend(page.too_wide());
            let mut standing = Standing { seats: [person(0), person(1), person(2), person(3)], pick, rules: PartyRules::default(), computers_walk: true, repairs: Default::default() };
            for me in [HOST, 1] {
                for hurdle in [None, Some(Hurdle::TooFew), Some(Hurdle::TooMany), Some(Hurdle::NotReady), Some(Hurdle::Files(1))] {
                    for rule in Rule::ALL { standing.rules.change(rule, 1) }
                    page.set(inside_sections(&texts, language, Some(&standing), me, hurdle, Some(Ipv4Addr::new(192, 168, 200, 200))));
                    wide.extend(page.too_wide());
                }
            }
            page.set(inside_sections(&texts, language, None, 0, None, None));
            wide.extend(page.too_wide());
        }
    }
    // Names of levels are the game's own; what is too long of them is cut.
    let levels: Vec<Letters> = Group::ALL.into_iter().flat_map(Group::levels).map(|level| texts.of_menus(level.name).to_vec()).collect();
    wide.retain(|(name, _)| !levels.iter().any(|level| name.ends_with(level)));
    wide.sort();
    wide.dedup();
    Ok(wide)
}

/// A room from inside.
struct InsidePage<'i, 'f, 't> {
    page: &'i mut LobbyPage,
    inside: &'i mut Inside<'f>,
    texts: &'t Texts,
    language: Language,
    address: Option<Ipv4Addr>,
}

impl Page for InsidePage<'_, '_, '_> {
    fn sheet(&mut self) -> &mut Sheet {
        &mut self.page.sheet
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if self.inside.start.is_some() || self.inside.out.is_some() {
            return Some(Wanted::News);
        }
        // With what somebody plays is what they have pressed last.
        let holder = match touch.hands.takes {
            0 => None,
            1 => Some(Holder::Keyboard),
            pads => Some(Holder::Pad(pads.trailing_zeros().max(1) as u8)),
        };
        if holder.is_some() && self.inside.mine.holder != holder && self.inside.standing().is_some() {
            self.inside.mine.holder = holder;
            self.inside.say();
        }
        self.page.press(touch.pressed)
    }
    fn draw(&mut self, _: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.inside.look();
        let hurdle = if let At::Host(room) = &self.inside.at { room.hurdle() } else { None };
        let can_begin = matches!(self.inside.at, At::Host(_)) && hurdle.is_none();
        if can_begin && !std::mem::replace(&mut self.inside.could_begin, can_begin) {
            journal::page("everybody is ready");
        }
        self.inside.could_begin = can_begin;
        let standing = self.inside.standing();
        let host = standing.and_then(|standing| standing.mine(HOST)).map(|mine| squad_name(&mine.squad, self.texts));
        const TITLE: Words = ["RAUM: ", "ROOM: ", "SALLE : ", "SALA: "];
        self.page.set_title(host.map_or_else(|| said(self.language, NETWORK), |host| [said(self.language, TITLE), host].concat()));
        self.page.set(inside_sections(self.texts, self.language, standing, self.inside.me(), hurdle, self.address));
        self.page.draw(milliseconds, window)
    }
    fn topic(&self) -> Option<Topic> {
        Some(Topic::CHOOSE_OR_GO_BACK)
    }
    fn point_at(&mut self, number: usize) {
        self.page.point_at(number);
    }
    fn click(&mut self, number: Option<usize>, _: [f32; 2]) -> Option<Wanted> {
        self.page.click(number)
    }
}

/// Another page while the room goes on behind it. It closes when the battle begins.
struct Meanwhile<'i, 'f> {
    page: &'i mut dyn Page,
    inside: &'i mut Inside<'f>,
}

impl Page for Meanwhile<'_, '_> {
    fn sheet(&mut self) -> &mut Sheet {
        self.page.sheet()
    }
    fn touch(&mut self, touch: &Touch) -> Option<Wanted> {
        if self.inside.start.is_some() || self.inside.out.is_some() { Some(Wanted::News) } else { self.page.touch(touch) }
    }
    fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.inside.look();
        self.page.draw(texts, milliseconds, window)
    }
    fn leave(&mut self) {
        self.page.leave();
    }
    fn topic(&self) -> Option<Topic> {
        self.page.topic()
    }
    fn point_at(&mut self, number: usize) {
        self.page.point_at(number);
    }
    fn click(&mut self, number: Option<usize>, at: [f32; 2]) -> Option<Wanted> {
        self.page.click(number, at)
    }
    fn belongs_to(&mut self, owner: Option<Owner>) {
        self.page.belongs_to(owner);
    }
    fn name(&self) -> &'static str {
        self.page.name()
    }
    fn draw_between(&self, card: &Card, drawer: &mut Drawer, size: (u32, u32)) {
        self.page.draw_between(card, drawer, size);
    }
}

/// How one came out of a room.
enum Left {
    ByOneself,
    Refused(Refusal),
    /// Into a battle, and the way back after it.
    ToBattle(Box<(crate::recording::Beginning, Link)>, Back),
}

impl App<'_> {
    /// Until somebody goes back to the places. Nothing: the window was closed.
    pub(crate) fn network(&mut self, rules: PartyRules, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        let (texts, language) = (hud.texts(), Language::of(hud.texts()));
        // The squad stays, whatever room it is in.
        let mut first = Several::to_dress(Vec::new(), rules);
        first.prepare(0, random);
        let mut mine = Mine { squad: first.squads[0].roll(), holder: None, is_ready: false, files: 0 };
        let mut address = Vec::new();
        let mut notice = Vec::new();
        loop {
            let search = Search::begin(lot());
            if let Err(trouble) = &search { journal::note(&format!("no rooms can be looked for: {trouble}")) }
            let mut page = RoomsPage { page: LobbyPage::load(self.files, said(language, NETWORK))?, search: search.ok(), found: Vec::new(), texts, language, notice: std::mem::take(&mut notice) };
            let wanted = unless_closed!(self.show(&mut page, hud));
            let at = match wanted {
                Wanted::Go(rooms::OPEN) => {
                    let seats = [Seat::Person { pc: HOST, mine: mine.clone() }, Seat::Free, Seat::Free, Seat::Free];
                    let standing = Standing { seats, pick: Pick::Level(Group::Rookies, 0), rules, computers_walk: self.computers_walk(), repairs: self.repairs() };
                    match Room::open(Ipv4Addr::UNSPECIFIED, PORT, squad_name(&mine.squad, texts), standing) {
                        Ok(room) => At::Host(room),
                        Err(trouble) => {
                            journal::note(&format!("no room can be opened: {trouble}"));
                            notice = vec![said(language, ["ES GEHT KEIN RAUM AUF", "NO ROOM CAN BE OPENED", "IMPOSSIBLE D'OUVRIR UNE SALLE", "NO SE PUEDE ABRIR UNA SALA"]), said(language, ["PORT 47801 IST SCHON BELEGT", "PORT 47801 IS IN USE", "LE PORT 47801 EST PRIS", "EL PUERTO 47801 ESTÁ OCUPADO"])];
                            continue;
                        }
                    }
                }
                Wanted::Go(rooms::ADDRESS) => {
                    const TITLE: Words = ["ADRESSE EINGEBEN", "ENTER THE ADDRESS", "ENTRER L'ADRESSE", "ESCRIBIR DIRECCIÓN"];
                    let mut board = BoardPage::load_address(self.files, said(language, TITLE), std::mem::take(&mut address), texts)?;
                    let Wanted::Named(Some(written)) = unless_closed!(self.show(&mut board, hud)) else { continue };
                    address = written;
                    let place = std::str::from_utf8(&address).ok().and_then(|address| address.parse::<Ipv4Addr>().ok());
                    match place.ok_or(Refusal::Gone).and_then(|place| Visit::begin((place, PORT).into())) {
                        Ok(visit) => At::Guest(visit),
                        Err(_) => {
                            notice = vec![said(language, ["DIESE ADRESSE GEHT NICHT", "THIS ADDRESS DOES NOT WORK", "CETTE ADRESSE NE VA PAS", "ESTA DIRECCIÓN NO SIRVE"]), said(language, ["NUR SOLCHE IM HEIMNETZ", "ONLY THOSE OF THE HOME NETWORK", "SEULEMENT CELLES DU RÉSEAU LOCAL", "SOLO LAS DE LA RED LOCAL"])];
                            continue;
                        }
                    }
                }
                Wanted::Go(number) if number >= rooms::FOUND => match page.found.get(number - rooms::FOUND).map(|found| Visit::begin(found.at)) {
                    Some(Ok(visit)) => At::Guest(visit),
                    _ => continue,
                },
                _ => return Ok(Some(())),
            };
            drop(page);
            if let Some(refusal) = unless_closed!(self.room(at, &mut mine, company, hud, random)) {
                notice = refusal_words(language, &refusal);
            }
        }
    }

    /// In one room, one battle after the other.
    fn room(&mut self, mut at: At, mine: &mut Mine, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<Option<Refusal>>, String> {
        let mut patience = None;
        loop {
            let mut inside = Inside { at, mine: Mine { is_ready: false, ..mine.clone() }, files: self.files, texts: hud.texts(), seen: None, start: None, out: None, could_begin: false, patience, brush: self.brush.clone(), finer: self.looks().finer() };
            let left = unless_closed!(self.inside(&mut inside, company, hud, random));
            *mine = inside.mine.clone();
            let back = match left {
                Left::ByOneself => {
                    if let At::Guest(visit) = inside.at { visit.end() }
                    return Ok(Some(None));
                }
                Left::Refused(refusal) => return Ok(Some(Some(refusal))),
                Left::ToBattle(battle, back) => {
                    let (beginning, link) = *battle;
                    self.keep_picture()?;
                    unless_closed!(self.run_into_dark(hud, company, random));
                    let plays_on = unless_closed!(self.fight_linked(&beginning, link));
                    if self.is_closed { return Ok(None) }
                    // Whoever has left the others in the middle does not want to wait for them. Only the host has the room, which opens again for all.
                    if !plays_on && matches!(back, Back::Guest(_)) { return Ok(Some(None)) }
                    back
                }
            };
            at = match back {
                Back::Host { door, name, standing } => {
                    patience = None;
                    At::Host(Room::open_again(door, name, *standing).map_err(|e| format!("the room does not open again: {e}"))?)
                }
                Back::Guest(host) => {
                    patience = Some((host, Instant::now() + COMES_BACK));
                    match Visit::begin(host) {
                        Ok(visit) => At::Guest(visit),
                        Err(refusal) => return Ok(Some(Some(refusal))),
                    }
                }
            };
        }
    }

    fn inside(&mut self, inside: &mut Inside, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<Left>, String> {
        let (texts, language) = (hud.texts(), Language::of(hud.texts()));
        let of_menus = |number| texts.of_menus(number);
        let address = own_address();
        let mut page = LobbyPage::load(self.files, said(language, NETWORK))?;
        loop {
            let wanted = unless_closed!(self.show(&mut InsidePage { page: &mut page, inside: &mut *inside, texts, language, address }, hud));
            if let Some(refusal) = inside.out.take() {
                return Ok(Some(Left::Refused(refusal)));
            }
            if let Some(Start { pass, seed, names }) = inside.start.take() {
                let At::Guest(visit) = std::mem::replace(&mut inside.at, At::Guest(Visit::nowhere())) else { continue };
                let host = visit.at;
                let Some((beginning, peer, places, me)) = visit.start(pass, seed, names, of_menus) else { return Ok(Some(Left::Refused(Refusal::Nonsense))) };
                return Ok(Some(Left::ToBattle(Box::new((beginning, Link::new(vec![peer], places, me))), Back::Guest(host))));
            }
            match wanted {
                Wanted::Back => {
                    let mut question = QuestionPage::load(self.files, About::Leaving)?;
                    if unless_closed!(self.show(&mut Meanwhile { page: &mut question, inside: &mut *inside }, hud)) == Wanted::Yes {
                        return Ok(Some(Left::ByOneself));
                    }
                }
                Wanted::Go(inside::TEAM) => unless_closed!(self.dress(inside, company, hud, random)),
                Wanted::Go(inside::LEVEL) => unless_closed!(self.choose_level(inside, hud, random)),
                Wanted::Pick { section: inside::PLACES, line: Some(line), .. } => {
                    if let At::Host(room) = &mut inside.at {
                        // Persons have two lines.
                        let mut lines = 0;
                        let seat = room.standing.seats.iter().position(|seat| { lines += if matches!(seat, Seat::Person { .. }) { 2 } else { 1 }; line < lines });
                        let Some(seat) = seat else { continue };
                        let new = match &room.standing.seats[seat] {
                            Seat::Free => {
                                let squads: Vec<PartySquad> = room.standing.seats.iter().filter_map(squad_of).filter_map(PartySquad::of_roll).collect();
                                let at = squads.len();
                                let mut several = Several::to_dress(squads, room.standing.rules);
                                several.prepare(at, random);
                                Seat::Computer(several.squads[at].roll())
                            }
                            Seat::Computer(_) => Seat::Free,
                            Seat::Person { .. } => continue,
                        };
                        room.change(|standing| standing.seats[seat] = new);
                    }
                }
                Wanted::Pick { section: inside::RULES, line: Some(line), by } => {
                    if let (At::Host(room), Some(&rule)) = (&mut inside.at, Rule::ALL.get(line)) {
                        room.change(|standing| standing.rules.change(rule, by));
                    }
                }
                Wanted::Pick { section: inside::BEGIN, .. } => match &inside.at {
                    At::Guest(_) => {
                        inside.mine.is_ready = !inside.mine.is_ready;
                        inside.say();
                    }
                    At::Host(room) if room.hurdle().is_none() => {
                        let At::Host(room) = std::mem::replace(&mut inside.at, At::Guest(Visit::nowhere())) else { continue };
                        let back = Back::Host { door: room.door().map_err(|e| format!("the room can not be kept: {e}"))?, name: room.name.clone(), standing: Box::new(room.standing.clone()) };
                        let (beginning, peers, places) = room.begin(random.draw() as u32, lot, of_menus).ok_or("this room makes no battle")?;
                        return Ok(Some(Left::ToBattle(Box::new((beginning, Link::new(peers, places, HOST))), back)));
                    }
                    At::Host(_) => {}
                },
                _ => {}
            }
        }
    }

    /// The page of one's own squad, as before a battle at one PC.
    fn dress(&mut self, inside: &mut Inside, company: &mut Troop, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        let texts = hud.texts();
        let of_menus = |number| texts.of_menus(number);
        let Some(standing) = inside.standing().cloned() else { return Ok(Some(())) };
        let (mut several, at) = dressing(&standing, inside.me(), &inside.mine.squad);
        let mut page = PartySquadPage::load(self.files, &mut several, at, &company.pigs, *random)?;
        loop {
            match unless_closed!(self.show(&mut Meanwhile { page: &mut page, inside: &mut *inside }, hud)) {
                Wanted::NameSquad => {
                    let old = page.squad_mut().name.letters(of_menus);
                    let mut board = BoardPage::load(self.files, Naming::Squad, old, texts)?;
                    if let Wanted::Named(Some(name)) = unless_closed!(self.show(&mut Meanwhile { page: &mut board, inside: &mut *inside }, hud)) {
                        page.squad_mut().rename(name, &Secrets::read(of_menus), random);
                    }
                }
                Wanted::NamePig(pig) => {
                    let old = page.squad_mut().members[pig].name.letters(of_menus);
                    let mut board = BoardPage::load(self.files, Naming::Pig, old, texts)?;
                    if let Wanted::Named(Some(name)) = unless_closed!(self.show(&mut Meanwhile { page: &mut board, inside: &mut *inside }, hud)) {
                        page.squad_mut().rename_pig(pig, name);
                    }
                }
                _ => break,
            }
        }
        drop(page);
        inside.mine.squad = several.squads[at].roll();
        company.nation = in_battle(several.squads[at].nation) as usize;
        if inside.start.is_none() && inside.out.is_none() {
            inside.say();
        }
        Ok(Some(()))
    }

    /// The game's own page of the levels, for the host.
    fn choose_level(&mut self, inside: &mut Inside, hud: &Hud, random: &mut Random) -> Result<Option<()>, String> {
        let Some(standing) = inside.standing().cloned() else { return Ok(Some(())) };
        let players = (PLACES - standing.free()).max(2);
        let mut levels = LevelsPage::load(self.files, players, standing.rules, Features::default())?;
        loop {
            let wanted = unless_closed!(self.show(&mut Meanwhile { page: &mut levels, inside: &mut *inside }, hud));
            let crates = levels.features.value(Feature::Crates);
            let pick = match (&wanted, levels.made, levels.level()) {
                (Wanted::EnterCode, Some((group, _)), _) => {
                    let mut board = BoardPage::load(self.files, Naming::Code, Vec::new(), hud.texts())?;
                    match unless_closed!(self.show(&mut Meanwhile { page: &mut board, inside: &mut *inside }, hud)) {
                        Wanted::Named(Some(word)) if !word.is_empty() => Some(Pick::Word { is_slaughter: group == Group::Slaughter, word, crates }),
                        _ => continue,
                    }
                }
                (Wanted::LevelChosen, Some((group, by)), _) => {
                    let is_slaughter = group == Group::Slaughter;
                    Some(if by == By::Wishes { Pick::Wishes { is_slaughter, features: levels.features, lot: random.draw() as u32 } } else { Pick::Word { is_slaughter, word: Code::draw(random).letters().to_vec(), crates } })
                }
                (Wanted::LevelChosen, None, Some((group, level))) => group.levels().iter().position(|its| *its == level).map(|level| Pick::Level(group, level)),
                _ => None,
            };
            let rules = levels.rules;
            if let At::Host(room) = &mut inside.at {
                room.change(|standing| {
                    standing.rules = rules;
                    if let Some(pick) = pick { standing.pick = pick }
                });
            }
            return Ok(Some(()));
        }
    }
}
