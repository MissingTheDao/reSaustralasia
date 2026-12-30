//! The mouse. The shipped game knows none; here it chooses what it is over and presses it, on every page and in the menu of the pause.

use hogs_sim::pause::{Line, Pause};
use hogs_sim::stage::keys;

/// What has happened to it since the last picture.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mouse {
    /// Where it is, in pixels: of the window as it comes, later of the picture in it.
    pub at: [f32; 2],
    pub has_moved: bool,
    /// The left button went down, and the right one.
    pub chose: bool,
    pub refused: bool,
    /// Up is more than 0.
    pub wheel: i32,
}

impl Mouse {
    pub fn is_used(&self) -> bool {
        self.has_moved || self.chose || self.refused || self.wheel != 0
    }

    /// The game's keys for what is not a matter of places.
    pub fn keys(&self) -> u32 {
        let wheel = match self.wheel {
            0 => 0,
            up if up > 0 => keys::FORWARD,
            _ => keys::BACK,
        };
        wheel | if self.refused { keys::PUT_AWAY } else { 0 }
    }
}

/// What the pause is to become. The battle knows only keys, and a recording has to hold them: so the menu is led there with keys.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Goal {
    Line(Line),
    /// Then it is pressed.
    Press(Line),
    /// One of the volumes, of a hundred.
    Volume(Line, i16),
    /// The answer whether one is sure, and whether it is given.
    Sure(bool, bool),
    GoOn,
}

/// What of the pause it has to know.
#[derive(Debug, Clone, Copy)]
pub struct PauseNow {
    pub pause: Pause,
    pub volumes: [i16; 2],
    pub has_speech: bool,
}

#[derive(Debug, Default)]
pub struct PauseMouse {
    goal: Option<Goal>,
    /// A key counts when it goes down, so every other time none is.
    rests: bool,
}

impl PauseMouse {
    /// `at`: on a page of 640 x 480.
    pub fn touch(&mut self, mouse: &Mouse, at: [f32; 2], now: &PauseNow) {
        let goal = match () {
            _ if mouse.refused => Some(Goal::GoOn),
            _ if now.pause.asks => answer_at(at).filter(|_| mouse.is_used()).map(|yes| Goal::Sure(yes, mouse.chose)),
            _ if mouse.chose => line_at(at).map(|line| match line {
                Line::All | Line::Effects => Goal::Volume(line, volume_at(at[0])),
                line => Goal::Press(line),
            }),
            _ if mouse.has_moved => line_at(at).map(Goal::Line),
            _ => None,
        };
        if goal.is_some() {
            self.goal = goal;
        }
    }

    pub fn forget(&mut self) {
        *self = PauseMouse::default();
    }

    /// The key of the game that is to be down now.
    pub fn key(&mut self, now: &PauseNow) -> u32 {
        let Some(goal) = self.goal else { return 0 };
        // A volume moves as long as the key is held.
        let (key, is_held, is_last) = way_to(goal, now);
        self.rests = !self.rests && !is_held;
        if !self.rests && !is_held && key != 0 {
            return 0;
        }
        if is_last {
            self.goal = None;
        }
        key
    }
}

/// The next key on the way, whether it stays down, and whether that was all.
fn way_to(goal: Goal, now: &PauseNow) -> (u32, bool, bool) {
    let Pause { line, asks, is_sure, .. } = now.pause;
    let to_line = |wanted: Line| (line != wanted).then_some((if wanted > line { keys::BACK } else { keys::FORWARD }, false, false));
    let done = (0, false, true);
    match goal {
        Goal::GoOn => (keys::START, false, true),
        Goal::Sure(..) if !asks => done,
        Goal::Sure(wanted, _) if wanted != is_sure => (if wanted { keys::LEFT } else { keys::RIGHT }, false, false),
        Goal::Sure(_, is_given) => (if is_given { keys::ACTION } else { 0 }, false, true),
        _ if asks => done,
        Goal::Line(wanted) => to_line(wanted).unwrap_or(done),
        Goal::Press(Line::Speech) if line == Line::Speech => (if now.has_speech { keys::LEFT } else { keys::RIGHT }, false, true),
        Goal::Press(wanted) => to_line(wanted).unwrap_or((keys::ACTION, false, true)),
        Goal::Volume(wanted, volume) => to_line(wanted).unwrap_or_else(|| {
            let is = now.volumes[usize::from(wanted == Line::Effects)];
            if is == volume { done } else { (if volume > is { keys::RIGHT } else { keys::LEFT }, true, false) }
        }),
    }
}

/// The lines as the pause draws them.
fn line_at([x, y]: [f32; 2]) -> Option<Line> {
    const LINES: [(Line, f32, f32); 5] =
        [(Line::GoOn, 165.0, 200.0), (Line::All, 200.0, 250.0), (Line::Effects, 250.0, 305.0), (Line::Speech, 305.0, 345.0), (Line::Leave, 345.0, 385.0)];
    let is_in = (190.0..450.0).contains(&x);
    LINES.into_iter().find(|(_, top, bottom)| is_in && (*top..*bottom).contains(&y)).map(|(line, ..)| line)
}

/// "Yes" stands on the left.
fn answer_at([x, y]: [f32; 2]) -> Option<bool> {
    ((200.0..440.0).contains(&x) && (170.0..225.0).contains(&y)).then_some(x < 320.0)
}

fn volume_at(x: f32) -> i16 {
    const LEFT: f32 = 203.0;
    const STROKE: f32 = 11.7;
    ((x - LEFT) / STROKE).ceil().clamp(0.0, 20.0) as i16 * 5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the pause does it, see `hogs_sim::pause`.
    fn press(now: &mut PauseNow, key: u32) -> bool {
        const LINES: [Line; 5] = [Line::GoOn, Line::All, Line::Effects, Line::Speech, Line::Leave];
        let line = now.pause.line as usize;
        match key {
            keys::BACK => now.pause.line = LINES[(line + 1).min(4)],
            keys::FORWARD => now.pause.line = LINES[line.saturating_sub(1)],
            keys::RIGHT | keys::LEFT if line == 1 || line == 2 => now.volumes[line - 1] += if key == keys::RIGHT { 5 } else { -5 },
            keys::RIGHT | keys::LEFT if now.pause.asks => now.pause.is_sure = key == keys::LEFT,
            keys::RIGHT | keys::LEFT if line == 3 => now.has_speech = key == keys::RIGHT,
            keys::ACTION | keys::START => return true,
            _ => {}
        }
        false
    }

    fn led(now: &mut PauseNow, mouse: Mouse) -> bool {
        let mut leads = PauseMouse::default();
        leads.touch(&mouse, mouse.at, now);
        (0..100).any(|_| {
            let key = leads.key(now);
            press(now, key)
        })
    }

    #[test]
    fn the_menu_of_the_pause_is_led_to_where_the_mouse_is() {
        let mut now = PauseNow { pause: Pause::default(), volumes: [50, 50], has_speech: true };
        assert!(!led(&mut now, Mouse { at: [320.0, 320.0], has_moved: true, ..Mouse::default() }));
        assert_eq!((now.pause.line, now.has_speech), (Line::Speech, true));
        assert!(!led(&mut now, Mouse { at: [320.0, 320.0], chose: true, ..Mouse::default() }));
        assert!(!now.has_speech);
        assert!(!led(&mut now, Mouse { at: [203.0 + 11.7 * 15.5, 280.0], chose: true, ..Mouse::default() }));
        assert_eq!((now.pause.line, now.volumes), (Line::Effects, [50, 80]));
        assert!(led(&mut now, Mouse { at: [320.0, 360.0], chose: true, ..Mouse::default() }), "it is pressed");
        assert_eq!(now.pause.line, Line::Leave);
        now.pause.asks = true;
        assert!(led(&mut now, Mouse { at: [290.0, 195.0], chose: true, ..Mouse::default() }) && now.pause.is_sure);
        assert!(led(&mut now, Mouse { refused: true, ..Mouse::default() }));
    }
}
