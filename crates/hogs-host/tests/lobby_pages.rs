//! Stills of the pages for playing in the home network, drawn by the code of the menus, before there is anything behind them. By hand:
//! `PAGES=<folder> SIZE=1720x720 cargo test -p hogs-host --release --test lobby_pages -- --ignored`

use std::path::PathBuf;

use hogs_formats::Files;
use hogs_render::hud::art::{set_hard_letters, set_redrawn_pictures};
use hogs_render::hud::text::{letters, Letters};
use hogs_render::hud::Hud;
use hogs_render::pages::menu::board::BoardPage;
use hogs_render::pages::menu::players::{Plain, PlayersPage};
use hogs_render::pages::menu::settings::{Row, SettingsPage, Topic};
use hogs_render::pages::{Canvas, Drawing};
use hogs_render::Screen;
use hogs_sim::several::Place;
use hogs_sim::stage::keys;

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

fn topic(name: &str, rows: &[[&str; 2]]) -> Topic {
    let row = |[name, value]: &[&str; 2]| Row { name: letters(name), values: vec![letters(value)], chosen: 0 };
    Topic { name: letters(name), rows: rows.iter().map(row).collect() }
}

/// In the language of the game that `HOGS_DATA` names.
#[test]
fn everything_fits_on_the_board() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into());
    let wide = hogs_host::lobby::too_wide(&files).unwrap();
    let shown: Vec<_> = wide.iter().map(|(name, value)| [name, value].map(|letters| String::from_utf8_lossy(letters).into_owned())).collect();
    assert!(shown.is_empty(), "{shown:#?}");
}

#[test]
#[ignore = "takes a graphics card"]
fn stills() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into());
    let folder = PathBuf::from(std::env::var_os("PAGES").expect("PAGES"));
    let size = std::env::var("SIZE").ok().and_then(|size| size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))).unwrap_or((1280, 720));
    set_hard_letters(true);
    set_redrawn_pictures(true);
    let mut screen = Screen::hidden(size).unwrap();
    let hud = { let (gpu, renderer) = screen.parts(); let mut hud = Hud::load(gpu, renderer, &files).unwrap(); hud.set_soft_letters(false); hud };
    let mut keep = |name: &str, art: &hogs_render::hud::art::Art, draw: &mut dyn FnMut(u32) -> Drawing, notice: &[Letters]| {
        let canvas = { let (gpu, renderer) = screen.parts(); Canvas::new(gpu, renderer, art).unwrap() };
        let drawing = (0..3000).step_by(16).map(&mut *draw).last().unwrap();
        let (gpu, renderer) = screen.parts();
        canvas.draw(gpu, renderer, &drawing, size);
        if !notice.is_empty() {
            screen.begin_overlay();
            let (gpu, renderer) = screen.parts();
            hud.draw_choice(gpu, renderer, notice, 0, size);
        }
        let image = screen.show(true).unwrap().unwrap();
        let mut out = format!("P6 {} {} 255\n", size.0, size.1).into_bytes();
        out.extend(image.rgba.chunks(4).flat_map(|point| [point[0], point[1], point[2]]));
        std::fs::write(folder.join(format!("{name}.ppm")), out).unwrap();
        canvas.close(screen.parts().1);
    };
    let texts = hogs_render::hud::text::Texts::load(&files).unwrap();

    let plain = Plain {
        turn: letters("LINKS ODER RECHTS:"), ways: [letters("EIN CONTROLLER"), letters("EIGENE CONTROLLER")], choice: Vec::new(), take: Vec::new(),
        network: Some(letters("MIT ANDEREN PCS IM HEIMNETZ")),
    };
    let mut page = PlayersPage::load(&files, [Place::Person, Place::Person, Place::Nobody, Place::Nobody], Some(plain)).unwrap();
    let art = page.sheet.art.clone();
    page.sheet.in_window(size);
    page.draw(&texts, 0, size);
    page.press(keys::FORWARD);
    keep("1-eingang", &art, &mut |at| page.draw(&texts, at + 16, size), &[]);

    let mut board = |name: &str, title: &str, topics: Vec<Topic>, presses: &[u32], notice: &[&str]| {
        let mut page = SettingsPage::load(&files, letters(title), topics).unwrap();
        let art = page.sheet.art.clone();
        page.sheet.in_window(size);
        page.draw(&texts, 0, size);
        for &key in presses { page.press(key); }
        let notice: Vec<Letters> = notice.iter().map(|line| letters(line)).collect();
        keep(name, &art, &mut |at| page.draw(&texts, at + 16, size), &notice);
    };
    let found = [["BONSAI QUIEKER", "2 FREI"], ["  DIE BRÜCKE", "0.4.0"], ["BEEFY BOYS", "1 FREI"], ["  TOTAL BEKLOPPT", "0.4.0"], ["PORC AU VIN", "VOLL"], ["  EISWÜSTE", "0.4.0"]];
    let ways = |rooms: &[[&str; 2]]| vec![topic("RÄUME", rooms), topic("RAUM ÖFFNEN", &[["ANDERE SEHEN DEN RAUM", ""], ["UND KOMMEN HEREIN", ""]]), topic("PER ADRESSE", &[["WENN EIN RAUM", ""], ["NICHT IN DER LISTE STEHT", ""]])];
    board("2-raumliste", "NETZWERK", ways(&found), &[keys::RIGHT], &[]);
    board("2b-raumliste-leer", "NETZWERK", ways(&[["SUCHT RÄUME ...", ""]]), &[], &[]);

    let places = |end: [&'static str; 2], mine: &'static str| [
        ["1 BONSAI QUIEKER", ""], ["   PAD", "GASTGEBER"], ["2 BEEFY BOYS", ""], ["   TASTATUR", mine], ["3 CPU", "BEREIT"], ["4 FREI", ""], ["", ""], ["", ""], [end[0], ""], [end[1], ""],
    ];
    let lobby = |rows: &[[&str; 2]], last: &str| vec![
        topic("PLÄTZE", rows),
        topic("LEVEL", &[["DIE BRÜCKE", ""]]),
        topic("REGELN", &[["RUNDENZEIT", "45"], ["SCHWEINE", "3"], ["GESUNDHEIT", "NORMAL"]]),
        topic("MEIN TEAM", &[["BONSAI QUIEKER", ""]]),
        topic("ADRESSE", &[["DIESER PC:", ""], ["192.168.123.45", ""], ["", ""], ["KOMMT NIEMAND HEREIN?", ""], ["DIE FIREWALL MUSS", ""], ["PORT 47801 ERLAUBEN", ""], ["(TCP UND UDP)", ""]]),
        topic(last, rows),
    ];
    board("3-gastgeber", "RAUM: BONSAI QUIEKER", lobby(&places(["", ""], "BEREIT"), "BEGINNEN"), &[], &[]);
    board("3b-gastgeber-adresse", "RAUM: BONSAI QUIEKER", lobby(&places(["", ""], "BEREIT"), "BEGINNEN"), &[keys::BACK; 4], &[]);
    board("4-gast-wartet", "RAUM: BONSAI QUIEKER", lobby(&places(["WARTET AUF DEN", "GASTGEBER ..."], "BEREIT"), "NICHT BEREIT"), &[keys::FORWARD], &[]);
    board("6-passt-nicht", "NETZWERK", ways(&found), &[keys::RIGHT], &["DIESER RAUM PASST NICHT", "DORT LÄUFT 0.4.1, HIER 0.4.0"]);

    let mut page = BoardPage::load_address(&files, letters("ADRESSE EINGEBEN"), letters("192.168.123.67"), &texts).unwrap();
    let art = page.sheet.art.clone();
    page.sheet.in_window(size);
    keep("5-adresse", &art, &mut |at| page.draw(&texts, at.min(2864), size), &[]);
}
