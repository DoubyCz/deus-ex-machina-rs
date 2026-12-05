//! Kodovani Kamenickych (KEYBCS2), ve kterem jsou ceske texty v DM souborech.
//!
//! 0x80-0xAF jsou ceske a slovenske znaky, od 0xB0 vys je to shodne s CP437.

const HIGH: [char; 128] = [
    // 0x80
    'Č', 'ü', 'é', 'ď', 'ä', 'Ď', 'Ť', 'č', 'ě', 'Ě', 'Ĺ', 'Í', 'ľ', 'ĺ', 'Ä', 'Á',
    // 0x90
    'É', 'ž', 'Ž', 'ô', 'ö', 'Ó', 'ů', 'Ú', 'ý', 'Ö', 'Ü', 'Š', 'Ľ', 'Ý', 'Ř', 'ť',
    // 0xA0
    'á', 'í', 'ó', 'ú', 'ň', 'Ň', 'Ů', 'Ô', 'š', 'ř', 'ŕ', 'Ŕ', '¼', '§', '«', '»',
    // 0xB0 (CP437)
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

/// Prevede jeden bajt na znak. Ridici znaky pod 0x20 nechava jak jsou,
/// Machina je pouziva jako formatovaci kody.
#[must_use]
pub fn decode_byte(b: u8) -> char {
    if b < 0x80 { char::from(b) } else { HIGH[usize::from(b - 0x80)] }
}

#[must_use]
pub fn decode(bytes: &[u8]) -> String {
    bytes.iter().copied().map(decode_byte).collect()
}

/// Opacny prevod, `None` pro znak, ktery v Kamenickych neni.
#[must_use]
pub fn encode_char(c: char) -> Option<u8> {
    if c.is_ascii() {
        return u8::try_from(c).ok();
    }
    HIGH.iter().position(|&h| h == c).and_then(|i| u8::try_from(0x80 + i).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ceske_znaky() {
        // "Kdyz klikne" a "razeni" tak, jak jsou ulozene v !PROJECT.CZ
        assert_eq!(decode(b"Kdy\x91 klikne\xa8"), "Když klikneš");
        assert_eq!(decode(b"\xa9azen\xa1 str\xa0nek"), "řazení stránek");
    }

    #[test]
    fn tam_a_zpet() {
        for b in 0u8..=255 {
            assert_eq!(encode_char(decode_byte(b)), Some(b));
        }
    }
}
