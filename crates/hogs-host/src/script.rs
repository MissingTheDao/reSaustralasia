//! Plays by itself, for tests of the whole program: a pad that exists only inside this program is pressed at set times, and pictures
//! are kept. Everything goes the way it goes for a person's pad.
//!
//! `4:down 4.5:south 12:push=0,-32767 14:push=0,0 15:shot=ready` : after so many seconds a button, the stick, or a picture.
//! `result+2:south` : so many seconds after a page of that name has come, each time; `result#3+2:south` only the third time. The names are those
//! of the journal, with `_` for a space, and their beginning is enough. What was still to come of the page before is left out.
//! `mouse=x,y`, `click=x,y`, `right=x,y` and `wheel=1` are the mouse, in pixels of the window. `drop=path` drops a file onto the window (only the question for the game takes it). `won` and `lost` end the battle that is going on, `fallen=3` lets
//! so many of the first player's pigs be lost before. `full` is Alt and Enter, `away` puts the window away, `back` brings it back.
//! `dark=gone,3`: for so many seconds as if no picture could be shown; the names are those of `Loss::ALL`.

use crate::journal;
use crate::mouse::Mouse;
use crate::window::Window;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hogs_render::window::Loss;
use hogs_render::Screen;

use sdl3_sys::everything::*;

/// How long a button is held.
const HELD: f32 = 0.12;

#[derive(Debug, Clone, PartialEq)]
enum Act {
    Button(i32, bool),
    Stick([i16; 2]),
    Shot(String),
    Drop(PathBuf),
    /// The mouse goes there, and one of its buttons may be pressed.
    Mouse { at: [f32; 2], chose: bool, refused: bool },
    Wheel(i32),
    /// The battle ends at once, won or not, to see what comes then.
    End { won: bool },
    Fallen(usize),
    Outside(Outside),
}

/// What happens to the window.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Outside {
    Full,
    Away,
    Back,
    Dark(Loss, Duration),
}

/// After so many seconds.
type Timed = (f32, Act);

/// What is done when a page has come.
#[derive(Debug, Clone, PartialEq)]
struct OnPage {
    page: String,
    /// Only the time with this number, counted from 1 on.
    only: Option<usize>,
    /// How often it has come.
    count: usize,
    acts: Vec<Timed>,
}

pub struct Script {
    acts: std::iter::Peekable<std::vec::IntoIter<Timed>>,
    on_pages: Vec<OnPage>,
    pages: usize,
    /// What is to be done because of the page that is there now.
    soon: std::collections::VecDeque<Timed>,
    start: Instant,
    folder: PathBuf,
    end: Option<bool>,
    fallen: usize,
    outside: Vec<Outside>,
    dropped: Option<PathBuf>,
    mouse: Mouse,
    pad: *mut SDL_Joystick,
}

/// The acts in the order of their times, and those that wait for a page.
fn read(text: &str) -> Option<(Vec<Timed>, Vec<OnPage>)> {
    let (mut at_times, mut on_pages) = (String::new(), Vec::new());
    for entry in text.split_whitespace() {
        let (when, act) = entry.split_once(':')?;
        let Some((page, after)) = when.split_once('+').filter(|(page, _)| !page.is_empty()) else {
            at_times += &format!("{entry} ");
            continue;
        };
        let (page, only) = page.split_once('#').map_or(Some((page, None)), |(page, number)| Some((page, Some(number.parse().ok()?))))?;
        on_pages.push(OnPage { page: page.replace('_', " "), only, count: 0, acts: read_acts(&format!("{after}:{act}"))? });
    }
    Some((read_acts(&at_times)?, on_pages))
}

fn read_acts(text: &str) -> Option<Vec<Timed>> {
    const BUTTONS: [&str; 15] =
        ["south", "east", "west", "north", "back", "guide", "start", "lstick", "rstick", "lshoulder", "rshoulder", "up", "down", "left", "right"];
    let mut acts = Vec::new();
    for entry in text.split_whitespace() {
        let (time, act) = entry.split_once(':')?;
        let time: f32 = time.parse().ok().filter(|time: &f32| time.is_finite())?;
        match act.split_once('=') {
            Some(("shot", name)) => acts.push((time, Act::Shot(name.to_string()))),
            Some((what @ ("mouse" | "click" | "right"), place)) => {
                let (x, y) = place.split_once(',')?;
                acts.push((time, Act::Mouse { at: [x.parse().ok()?, y.parse().ok()?], chose: what == "click", refused: what == "right" }));
            }
            Some(("fallen", count)) => acts.push((time, Act::Fallen(count.parse().ok()?))),
            Some(("dark", what)) => {
                let (name, seconds) = what.split_once(',')?;
                let (_, loss) = Loss::ALL.into_iter().find(|(known, _)| *known == name)?;
                acts.push((time, Act::Outside(Outside::Dark(loss, Duration::try_from_secs_f32(seconds.parse().ok()?).ok()?))));
            }
            Some(("wheel", steps)) => acts.push((time, Act::Wheel(steps.parse().ok()?))),
            Some(("drop", path)) => acts.push((time, Act::Drop(path.into()))),
            Some(("push", stick)) => {
                let (aside, back) = stick.split_once(',')?;
                acts.push((time, Act::Stick([aside.parse().ok()?, back.parse().ok()?])));
            }
            Some(_) => return None,
            None if act == "won" || act == "lost" => acts.push((time, Act::End { won: act == "won" })),
            None if act == "full" => acts.push((time, Act::Outside(Outside::Full))),
            None if act == "away" => acts.push((time, Act::Outside(Outside::Away))),
            None if act == "back" => acts.push((time, Act::Outside(Outside::Back))),
            None => {
                let button = BUTTONS.iter().position(|name| *name == act)? as i32;
                acts.extend([(time, Act::Button(button, true)), (time + HELD, Act::Button(button, false))]);
            }
        }
    }
    acts.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(acts)
}

impl Script {
    /// After [`crate::pads::Pads::open`]. The pictures go into the folder.
    pub fn new(text: &str, folder: &Path) -> Result<Script, String> {
        let (acts, on_pages) = read(text).ok_or("the script is not understood")?;
        // For the pictures of its buttons it can pass for any pad: SCRIPT_PAD=054c:0ce6.
        let named = std::env::var("SCRIPT_PAD").ok().and_then(|name| {
            let (vendor, product) = name.split_once(':')?;
            Some((u16::from_str_radix(vendor, 16).ok()?, u16::from_str_radix(product, 16).ok()?))
        });
        let (vendor_id, product_id) = named.unwrap_or_default();
        let desc = SDL_VirtualJoystickDesc { vendor_id, product_id, r#type: SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16, naxes: 6, nbuttons: 15, name: c"script".as_ptr(), ..Default::default() };
        // SAFETY: SDL runs and copies the description; the results are checked. The pad lives as long as SDL.
        let pad = unsafe {
            let id = SDL_AttachVirtualJoystick(&desc);
            if id.0 == 0 { std::ptr::null_mut() } else { SDL_OpenJoystick(id) }
        };
        if pad.is_null() {
            return Err("no pad for the script".into());
        }
        Ok(Script { acts: acts.into_iter().peekable(), on_pages, pages: 0, soon: Default::default(), start: Instant::now(), folder: folder.to_path_buf(), end: None, fallen: 0, outside: Vec::new(), dropped: None, mouse: Mouse::default(), pad })
    }

    /// Whether the battle is to end now, and whether it is won then.
    pub fn take_end(&mut self) -> Option<bool> {
        self.end.take()
    }

    /// How many of the first player's pigs are to be lost now.
    pub fn take_fallen(&mut self) -> usize {
        std::mem::take(&mut self.fallen)
    }

    /// Does what is due to the window.
    pub fn treat(&mut self, window: &mut Window, screen: &mut Screen) {
        for act in self.outside.drain(..) {
            match act {
                Outside::Full => window.turn_borderless(),
                Outside::Away => window.put_away(),
                Outside::Back => window.bring_back(),
                Outside::Dark(loss, lasts) => screen.pretend(loss, lasts),
            }
        }
    }

    /// What the mouse has done since the last time.
    pub fn take_mouse(&mut self) -> Mouse {
        let mouse = self.mouse;
        self.mouse = Mouse { at: mouse.at, ..Mouse::default() };
        mouse
    }

    pub fn take_dropped(&mut self) -> Option<PathBuf> {
        self.dropped.take()
    }

    /// Does what is due. Gives back where a picture is to go, if one is wanted now.
    pub fn act(&mut self) -> Option<PathBuf> {
        let now = self.start.elapsed().as_secs_f32();
        for page in journal::pages_after(self.pages) {
            self.pages += 1;
            // A button that is down has to come up all the same.
            self.soon.retain(|(_, act)| matches!(act, Act::Button(_, false)));
            for wanted in self.on_pages.iter_mut().filter(|wanted| page.starts_with(&wanted.page)) {
                wanted.count += 1;
                if wanted.only.is_none_or(|number| number == wanted.count) {
                    self.soon.extend(wanted.acts.iter().map(|(after, act)| (now + after, act.clone())));
                }
            }
            self.soon.make_contiguous().sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        while let Some((_, act)) = self.acts.next_if(|(time, _)| *time <= now).or_else(|| self.soon.pop_front_if(|(time, _)| *time <= now)) {
            // SAFETY: the pad is open.
            unsafe {
                match act {
                    // One change at a time: when a picture takes longer than a button is held, both would come at once and nobody would see it.
                    Act::Button(button, is_down) => {
                        SDL_SetJoystickVirtualButton(self.pad, button, is_down);
                        return None;
                    }
                    Act::Stick([aside, back]) => {
                        SDL_SetJoystickVirtualAxis(self.pad, 0, aside);
                        SDL_SetJoystickVirtualAxis(self.pad, 1, back);
                    }
                    Act::Mouse { at, chose, refused } => {
                        self.mouse = Mouse { at, has_moved: true, chose: chose || self.mouse.chose, refused: refused || self.mouse.refused, ..self.mouse };
                    }
                    Act::Wheel(steps) => self.mouse.wheel += steps,
                    Act::Drop(path) => self.dropped = Some(path),
                    Act::Fallen(count) => self.fallen = count,
                    Act::Outside(what) => self.outside.push(what),
                    Act::End { won } => self.end = Some(won),
                    Act::Shot(name) => return Some(self.folder.join(format!("{name}.ppm"))),
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_is_to_be_done() {
        let (acts, on_pages) = read("2:shot=a 3:won 1:down 1.05:push=0,-32767 page_of#2+1.5:won").unwrap();
        assert_eq!(on_pages, [OnPage { page: "page of".into(), only: Some(2), count: 0, acts: vec![(1.5, Act::End { won: true })] }]);
        assert_eq!(acts, [
            (1.0, Act::Button(12, true)), (1.05, Act::Stick([0, -32767])), (1.0 + HELD, Act::Button(12, false)), (2.0, Act::Shot("a".into())), (3.0, Act::End { won: true }),
        ]);
        assert_eq!(read("1:fallen=3 2:full 3:away 4:dark=gone,0.5").unwrap().0, [
            (1.0, Act::Fallen(3)), (2.0, Act::Outside(Outside::Full)), (3.0, Act::Outside(Outside::Away)), (4.0, Act::Outside(Outside::Dark(Loss::Gone, Duration::from_millis(500)))),
        ]);
        assert!(["1:dark=gone", "1:dark=light,3", "1:fallen=x", "1:jump", "down", "x:down", "1:push=3", "1:shoot=a", "result+x:won", "result#+1:won"].iter().all(|text| read(text).is_none()));
    }
}
