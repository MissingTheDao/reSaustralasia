//! How the player has left the window: it opens like that again.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// While it neither fills the screen nor is maximised.
    pub size: (u32, u32),
    pub is_borderless: bool,
    pub is_maximised: bool,
}

impl Shape {
    pub const FIRST: Shape = Shape { size: (1280, 960), is_borderless: false, is_maximised: false };

    /// `asked`: what the file of the settings says about the window. If somebody has changed it there since, that counts.
    fn read(text: &str, asked: &str) -> Option<Shape> {
        const SMALLEST: u32 = 160;
        const LARGEST: u32 = 16_384;
        let value = |name: &str| text.lines().filter_map(|line| line.split_once('=')).find(|(other, _)| other.trim() == name).map(|(_, value)| value.trim());
        let size = value("size")?.split_once('x').and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
        let size = size.filter(|&(width, height)| [width, height].iter().all(|side| (SMALLEST..=LARGEST).contains(side)))?;
        let is_borderless = if value("asked") == Some(asked) { value("borderless")? == "on" } else { asked == "borderless" };
        Some(Shape { size, is_borderless, is_maximised: value("maximised")? == "on" })
    }

    fn write(&self, asked: &str) -> String {
        let on = |is_on: bool| if is_on { "on" } else { "off" };
        format!("size = {}x{}\nborderless = {}\nmaximised = {}\nasked = {asked}\n", self.size.0, self.size.1, on(self.is_borderless), on(self.is_maximised))
    }

    pub fn load(file: &Path, asked: &str) -> Shape {
        let kept = std::fs::read_to_string(file).ok().and_then(|text| Shape::read(&text, asked));
        kept.unwrap_or(Shape { is_borderless: asked == "borderless", ..Shape::FIRST })
    }

    pub fn save(&self, file: &Path, asked: &str) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", file.display());
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        std::fs::write(file, self.write(asked)).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_as_it_was_left() {
        let shape = Shape { size: (1000, 700), is_borderless: true, is_maximised: false };
        assert_eq!(Shape::read(&shape.write("window"), "window"), Some(shape));
        // The player has changed the settings since.
        assert_eq!(Shape::read(&Shape::FIRST.write("window"), "borderless").map(|shape| shape.is_borderless), Some(true));
        assert_eq!(Shape::read(&shape.write("borderless"), "window").map(|shape| shape.is_borderless), Some(false));
        for broken in ["", "size = 0x0\nborderless = on\nmaximised = off", "size = 99999x500\nborderless = on\nmaximised = off", "size = 800"] {
            assert_eq!(Shape::read(broken, "window"), None);
        }
    }
}
