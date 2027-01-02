//! How evenly pictures come, on this PC and with its graphics card, in a window nobody sees. By hand:
//! `PLAY=<a recorded battle> cargo test -p hogs-host --release --test evenness -- --ignored --nocapture`

use std::path::Path;
use std::time::Instant;

use hogs_formats::Folder;
use hogs_host::pad::Bindings;
use hogs_host::picture_rate::{Limiter, PictureRate};
use hogs_host::recording::Replay;
use hogs_host::show::{Looks, Player, Show};
use hogs_host::steps::Steps;
use hogs_render::Screen;
use hogs_sound::Output;

#[test]
#[ignore = "takes a minute and says something only when nothing else runs"]
fn pictures_come_evenly() {
    let files = Folder(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into());
    let recording = std::fs::read(Path::new(&std::env::var("PLAY").expect("PLAY"))).unwrap();
    for rate in [60, 144, 320] {
        let (beginning, replay) = Replay::read(&recording).unwrap();
        let mut screen = Screen::hidden((1920, 1080)).unwrap();
        screen.smooth_edges(true);
        let looks = Looks { has_haze: false, is_near_ground_flat: false, is_tidy: true, bindings: Bindings::CONSOLE, has_no: true, names_buttons: false, has_lamps: false, ground: None, pigs: None, is_coarse: false };
        let mut show = Show::begin(&mut screen, &files, &beginning, Player::Recording(replay), None, Output::None, looks).unwrap();
        let (mut limiter, mut steps) = (Limiter::new(PictureRate::PerSecond(rate)), Steps::default());
        let (mut last, mut before) = (Instant::now(), None);
        let (mut apart, mut work) = (Vec::new(), Vec::new());
        for _ in 0..rate * 15 {
            let now = Instant::now();
            for _ in 0..steps.after(now - std::mem::replace(&mut last, now)) {
                show.step(&hogs_host::app::nobody()).unwrap();
            }
            show.sound.play_on();
            let stepped = now.elapsed();
            limiter.wait();
            let begun = Instant::now();
            show.draw(&mut screen, steps.part()).unwrap();
            screen.show(false).unwrap();
            let shown = Instant::now();
            work.push([stepped, shown - begun].map(|time| time.as_secs_f64() * 1000.0));
            apart.extend(before.replace(shown).map(|before| (shown - before).as_secs_f64() * 1000.0));
        }
        // The first second loads what is seen for the first time.
        let mut apart = apart.split_off(rate as usize);
        apart.sort_by(f64::total_cmp);
        let at = |part: f64| apart[((apart.len() - 1) as f64 * part) as usize];
        let due = 1000.0 / f64::from(rate);
        let late = apart.iter().filter(|&&time| time > due * 1.5).count();
        let longest = [0, 1].map(|i| work[rate as usize..].iter().map(|both| both[i]).fold(0.0, f64::max));
        println!("longest step {:.2} ms, longest picture {:.2} ms", longest[0], longest[1]);
        println!("{rate} a second, {due:.2} ms each: middle {:.2}, 1 of 100 below {:.2} or above {:.2}, longest {:.2}, {late} of {} more than half a picture late", at(0.5), at(0.01), at(0.99), at(1.0), apart.len());
    }
}
