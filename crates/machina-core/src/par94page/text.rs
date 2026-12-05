//! Text: rozdeleni na slova s barvami a fonty, lamani a zarovnani radku.
//!
//! Pravidla podle `SRC/WRITER2.PAS` (kratky radek se centruje, dlouhy do bloku s odsazenym
//! prvnim radkem, `@` = od kraje) a podle kodu prehravacu (lamani `0x334A`, mezery `0x71B5`).

use super::canvas::{mix, plain, rgb, shade, TextColor};
use super::layout::Layout;
use crate::fnfont::Font;

/// Odsazeni prvniho radku odstavce (`slpOdsazX` v Machine).
pub const INDENT: i32 = 24;

/// Font znaku textu: normalni, `tenkejh` (`` `e ``) nebo `tenkejhb` (`` `f ``).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFont {
    Normal,
    Dabl,
    DablBold,
}

/// Jeden znak slova: kod, barva, font.
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    pub code: u8,
    pub color: TextColor,
    pub font: TextFont,
}

pub type Word = Vec<Glyph>;

/// Rozlozeni slov do radku podle prehravace: slovo se vejde, jen kdyz konci ostre pred pravym
/// okrajem (`cmp cx,[okraj]; jb`, c. 1 `0x334A`). Vraci pocty slov na radcich.
#[must_use]
pub fn wrap(widths: &[i32], first_indent: i32, width: i32, space: i32) -> Vec<usize> {
    let mut lines = vec![0usize];
    let mut used = first_indent;
    for &ww in widths {
        let count = lines.last_mut().expect("radek");
        if *count > 0 && used + space + ww >= width {
            lines.push(1);
            used = ww;
        } else {
            if *count > 0 {
                used += space;
            }
            used += ww;
            *count += 1;
        }
    }
    lines
}

/// Sirky mezer zarovnaneho radku: kazda `space + extra/gaps`, zbytek po bodu dostanou posledni
/// mezery (prehravac deli zbytek postupne `extra / zbyvajicich mezer`, `0x71B5`; v emulaci c. 3
/// `uvodnik` napr. 10,10,11,11,11,11,11).
#[must_use]
pub fn justified_gaps(extra: i32, gaps: i32, space: i32) -> Vec<i32> {
    (0..gaps).map(|i| space + extra / gaps + i32::from(i >= gaps - extra % gaps)).collect()
}

impl Layout<'_> {
    pub(super) fn text_font(&self, f: TextFont) -> &Font {
        match f {
            TextFont::Normal => &self.fonts.normal,
            TextFont::Dabl => &self.fonts.dabl,
            TextFont::DablBold => &self.fonts.dabl_bold,
        }
    }

    /// `` `a `` .. z tabulky prehravace: dvojice (spodni, horni) index palety.
    /// Kdyz tabulka chybi, zelena / zluto-cervena / zluta / bila (podle screenshotu).
    pub(super) fn text_color(&self, code: u8) -> TextColor {
        let k = usize::from(code.wrapping_sub(b'a'));
        self.text_colors.get(k).map_or_else(
            || [plain(shade(1, 4)), (shade(3, 4), shade(2, 4)), plain(shade(3, 4)), plain(shade(4, 4))][k.min(3)],
            |&[bottom, top]| (usize::from(top), usize::from(bottom)),
        )
    }

    /// Rozseka radek na slova, zpracuje barvy a fonty (`` `a ``-`` `z ``).
    /// Vraci slova a pocet tabulatoru (`@`) na zacatku.
    pub(super) fn words(&mut self, line: &[u8]) -> (Vec<Word>, usize) {
        let tabs = line.iter().take_while(|&&c| c == b'@').count();
        let mut words: Vec<Word> = vec![Vec::new()];
        let mut i = tabs;
        while i < line.len() {
            let c = line[i];
            if c == b'`' && i + 1 < line.len() {
                match line[i + 1] {
                    // barva, pokud ji cislo v tabulce ma (c. 1: a-d, c. 2: a-h)
                    c @ b'a'..=b'z' if usize::from(c - b'a') < self.text_colors.len().max(4) => {
                        self.color = self.text_color(c);
                    }
                    // jinak `e / `f prepinaji font (prevod v Machine, `TransChgfnts`)
                    b'e' => self.font = if self.font == TextFont::Dabl { TextFont::Normal } else { TextFont::Dabl },
                    b'f' => self.font = if self.font == TextFont::DablBold { TextFont::Normal } else { TextFont::DablBold },
                    _ => {}
                }
                i += 2;
                continue;
            }
            if c == b' ' || c == b'@' {
                if !words.last().is_some_and(Vec::is_empty) {
                    words.push(Vec::new());
                }
            } else if let Some(w) = words.last_mut() {
                w.push(Glyph { code: c, color: self.color, font: self.font });
            }
            i += 1;
        }
        words.retain(|w| !w.is_empty());
        (words, tabs)
    }

    pub(super) fn word_width(&self, w: &Word) -> i32 {
        w.iter().map(|g| self.text_font(g.font).advance(g.code)).sum()
    }

    fn line_height(&self, words: &[Word]) -> i32 {
        words.iter().flatten().map(|g| self.text_font(g.font).height()).max().unwrap_or_else(|| self.fonts.normal.height())
    }

    /// Mezera mezi slovy (sirka mezery pisma, nejmene 3).
    pub(super) fn space(&self) -> i32 {
        self.fonts.normal.advance(b' ').max(3)
    }

    /// Nakresli slovo od `x` na lince `base`; vraci konec.
    pub(super) fn draw_word(&mut self, w: &Word, mut x: i32, base: i32) -> i32 {
        for g in w {
            let (top, bottom) = (self.pal[g.color.0], self.pal[g.color.1]);
            let f = match g.font {
                TextFont::Normal => &self.fonts.normal,
                TextFont::Dabl => &self.fonts.dabl,
                TextFont::DablBold => &self.fonts.dabl_bold,
            };
            let canvas = &mut self.canvas;
            x += f.draw_char(g.code, x, base, &mut |px, py, row, h| canvas.put(px, py, rgb(mix(top, bottom, row, h))));
        }
        x
    }

    /// Slova za sebou od `x` s mezerou `space`.
    fn draw_run(&mut self, words: &[Word], mut x: i32, base: i32, space: i32) {
        for w in words {
            x = self.draw_word(w, x, base) + space;
        }
    }

    /// Radek textu: tabulka `popisek: hodnota`, kratky centrovany, nebo odstavec do bloku.
    pub(super) fn text(&mut self, line: &[u8], mid: i32, y: i32, width: i32) -> i32 {
        let (words, tabs) = self.words(line);
        let lh = self.line_height(&words);
        if words.is_empty() {
            return y + lh;
        }
        let base = y + self.fonts.normal.size_over;
        let space = self.space();

        if self.table {
            if let Some(split) = words.iter().position(|w| w.last().is_some_and(|g| g.code == b':')) {
                self.table_row(&words, split, mid, base, space);
                return y + lh;
            }
            self.table = false;
        }

        let total: i32 = words.iter().map(|w| self.word_width(w)).sum::<i32>() + space * (i32::try_from(words.len()).unwrap_or(1) - 1);
        if tabs == 0 && total <= width {
            self.draw_run(&words, mid - total / 2, base, space);
            return y + lh;
        }
        self.paragraph(&words, tabs, mid - width / 2 + self.profile.paragraph_shift, y, width, lh)
    }

    /// Tabulka: popisek (azurove) konci uprostred sloupce, hodnota (zlute) za nim.
    fn table_row(&mut self, words: &[Word], split: usize, mid: i32, base: i32, space: i32) {
        let recolor = |ws: &[Word], color| -> Vec<Word> {
            ws.iter().map(|w| w.iter().map(|g| Glyph { color, ..*g }).collect()).collect()
        };
        let (label, value) = words.split_at(split + 1);
        let label = recolor(label, plain(shade(5, 4)));
        let value = recolor(value, plain(shade(3, 4)));
        let lw: i32 = label.iter().map(|w| self.word_width(w) + space).sum::<i32>() - space;
        self.draw_run(&label, mid - lw, base, space);
        self.draw_run(&value, mid + space, base, space);
    }

    /// Odstavec do bloku s odsazenym prvnim radkem (radek s jednim `@` bez odsazeni).
    fn paragraph(&mut self, words: &[Word], tabs: usize, left: i32, mut y: i32, width: i32, lh: i32) -> i32 {
        let space = self.space();
        let first_indent = if tabs == 1 { 0 } else { INDENT };
        let widths: Vec<i32> = words.iter().map(|w| self.word_width(w)).collect();
        let counts = wrap(&widths, first_indent, width, space);
        let mut start = 0;
        for (li, &count) in counts.iter().enumerate() {
            let line = &words[start..start + count];
            let indent = if li == 0 { first_indent } else { 0 };
            let gaps = i32::try_from(count).unwrap_or(1) - 1;
            let last_line = li + 1 == counts.len();
            let gap_widths = if last_line || gaps == 0 {
                vec![space; usize::try_from(gaps.max(0)).unwrap_or(0)]
            } else {
                let ws: i32 = widths[start..start + count].iter().sum();
                justified_gaps(width - indent - ws - gaps * space, gaps, space)
            };
            let base = y + self.fonts.normal.size_over;
            let mut x = left + indent;
            for (wi, w) in line.iter().enumerate() {
                x = self.draw_word(w, x, base) + gap_widths.get(wi).copied().unwrap_or(space);
            }
            start += count;
            y += lh;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mezery_navic_poslednim() {
        assert_eq!(justified_gaps(5, 7, 7), vec![7, 7, 8, 8, 8, 8, 8]);
        assert_eq!(justified_gaps(3, 10, 0), vec![0, 0, 0, 0, 0, 0, 0, 1, 1, 1]);
        assert_eq!(justified_gaps(0, 3, 5), vec![5, 5, 5]);
    }

    #[test]
    fn lamani_ostre_pred_okrajem() {
        // 10 + 5 + 10 = 25: pri sirce 25 se uz nevejde (musi skoncit ostre pred okrajem)
        assert_eq!(wrap(&[10, 10], 0, 25, 5), vec![1, 1]);
        assert_eq!(wrap(&[10, 10], 0, 26, 5), vec![2]);
        // odsazeni prvniho radku se pocita: 24 + 10 + 5 + 10 = 49 se vejde, treti slovo uz ne
        assert_eq!(wrap(&[10, 10, 10], 24, 50, 5), vec![2, 1]);
    }
}
