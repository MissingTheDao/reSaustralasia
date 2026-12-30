//! The texts of the training camp name keys of the keyboard. Whoever has a pad in the hands reads its buttons there instead, drawn among
//! the letters.

use super::buttons::Button;
use super::text::Letters;

/// The keys that the texts name, as they are written there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Backspace,
    PageDown,
    PageUp,
    Return,
    Shift,
    Space,
    Control,
}

impl Key {
    /// Longer ones first: the end of one is the name of another.
    pub const ALL: [Key; 7] = [Key::Backspace, Key::PageDown, Key::PageUp, Key::Return, Key::Shift, Key::Space, Key::Control];

    /// The French game has words of its own for two of them, but not in every text.
    fn names(self) -> &'static [&'static [u8]] {
        match self {
            Key::Backspace => &[b"BACKSPACE"],
            Key::PageDown => &[b"PAGE DOWN"],
            Key::PageUp => &[b"PAGE UP"],
            Key::Return => &[b"RETURN", b"RETOUR"],
            Key::Shift => &[b"SHIFT"],
            Key::Space => &[b"SPACE", b"ESPACE"],
            Key::Control => &[b"CTRL"],
        }
    }
}

/// The texts of the camp that tell what to press.
const TELL_KEYS: std::ops::RangeInclusive<i32> = 212..=234;

/// From here on letters are buttons, by their places in [`Button::ALL`]. No font has so many letters.
const FIRST: u8 = 0xa0;

/// What a pad has for each of [`Key::ALL`]; a key without a button keeps its name.
pub type Prompts = [Option<Button>; Key::ALL.len()];

pub fn letter_of(button: Button) -> Option<u8> {
    Button::ALL.iter().position(|&other| other == button).map(|place| FIRST + place as u8)
}

/// The place in [`Button::ALL`] of a letter that is a button.
pub fn button_of(letter: u8) -> Option<u8> {
    letter.checked_sub(FIRST).filter(|&place| usize::from(place) < Button::ALL.len())
}

/// A text of the game with buttons for its keys.
pub fn with_buttons(number: i32, words: &[u8], prompts: &Prompts) -> Letters {
    if !TELL_KEYS.contains(&number) {
        return words.to_vec();
    }
    /// What the English game says behind a key, and the German one. There the word stays, but goes before.
    const NAMES_IT: &[u8] = b" BUTTON";
    const GERMAN: &[u8] = b"-TASTE";
    let mut out = Letters::new();
    let mut rest = words;
    while let Some((&letter, behind)) = rest.split_first() {
        let mut names = Key::ALL.into_iter().zip(prompts).flat_map(|(key, button)| key.names().iter().map(move |name| (*name, button)));
        let named = names.find(|(name, _)| rest.starts_with(name));
        let Some((name, Some(sign))) = named.map(|(name, button)| (name, button.and_then(letter_of))) else {
            // The name of a key without a button is gone past as a whole, so that no part of it is taken for another.
            let length = named.map_or(1, |(name, _)| name.len());
            out.push(letter);
            out.extend_from_slice(&behind[..length - 1]);
            rest = &rest[length..];
            continue;
        };
        rest = &rest[name.len()..];
        if let Some(behind) = rest.strip_prefix(GERMAN) {
            out.extend_from_slice(b"TASTE ");
            rest = behind;
        }
        out.push(sign);
        rest = rest.strip_prefix(NAMES_IT).unwrap_or(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_buttons() {
        let prompts = [Some(Button::Triangle), None, Some(Button::R2), Some(Button::Circle), Some(Button::Square), Some(Button::Cross), Some(Button::L1)];
        let sign = |button| char::from(letter_of(button).unwrap());
        let told = |words: &str| with_buttons(212, words.as_bytes(), &prompts).into_iter().map(char::from).collect::<String>();
        let [cross, circle, triangle, l1, r2] = [Button::Cross, Button::Circle, Button::Triangle, Button::L1, Button::R2].map(sign);
        assert_eq!(told("PRESS RETURN BUTTON FOR SKILL MENU AND SPACE TO SELECT."), format!("PRESS {circle} FOR SKILL MENU AND {cross} TO SELECT."));
        assert_eq!(told("HALTE CTRL - MIT DER SPACE-TASTE FEUERST DU."), format!("HALTE {l1} - MIT DER TASTE {cross} FEUERST DU."));
        assert_eq!(told("APPUIE SUR RETOUR ET SUR ESPACE"), format!("APPUIE SUR {circle} ET SUR {cross}"));
        assert_eq!(told("PULSA RETURN Y SPACE PARA"), format!("PULSA {circle} Y {cross} PARA"));
        assert_eq!(told("AUF DIE BACKSPACE-TASTE KOMMST"), format!("AUF DIE TASTE {triangle} KOMMST"));
        assert_eq!(told("PAGE UP UND PAGE DOWN"), format!("{r2} UND PAGE DOWN"), "one without a button");
        assert_eq!(with_buttons(52, b"PIGS IN SPACE", &prompts), b"PIGS IN SPACE", "no task");
        let buttons = Button::ALL.map(|button| button_of(letter_of(button).unwrap()));
        assert!(buttons.iter().zip(0..).all(|(&place, at)| place == Some(at)));
    }
}
