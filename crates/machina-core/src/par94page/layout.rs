//! Stav sazby jedne stranky a vysazeni sloupce polozku po polozce.

use super::canvas::{plain, rgb, Canvas, Palette, TextColor};
use super::page::{Column, Item};
use super::profile::EngineProfile;
use super::text::{TextFont, Word};
use super::{Fonts, Link};
use crate::par94::{CHECKBOX_W, Issue};

/// Vychozi barva car a ramecku (azurova, `cmdROVNALINE` / `cmdSVISLALINE` v Machine).
const LINE_COLOR: usize = 24;
/// Zaskrtavatko: ctverecek 88 px vlevo od stredu sloupce, popis 30 px za nim
/// (zmereno v emulaci c. 1 i 2).
const CHECKBOX_OFFSET: i32 = 88;
const CHECKBOX_LABEL_GAP: i32 = 30;
/// "Mramor" (`0x3920`): bit 1 pixelu pozadi vybere barvu, text barvou 9 (`[0x4B40] = 9`).
const MARBLE_LIGHT: usize = 0x18;
const MARBLE_DARK: usize = 0x17;
const MARBLE_TEXT: usize = 9;

pub struct Layout<'a> {
    pub(super) profile: EngineProfile,
    pub(super) fonts: &'a Fonts,
    pub(super) pal: Palette,
    /// Spolecna paleta obrazku stranky ([`super::image::shared_palette`]).
    pub(super) img_pal: Option<Palette>,
    /// Kazdy obrazek se svou horni casti palety ([`super::ImagePalettes`]).
    pub(super) per_image_palettes: bool,
    pub(super) canvas: Canvas,
    pub(super) links: Vec<Link>,
    pub(super) images: Vec<super::ImageRect>,
    pub(super) checkboxes: Vec<Link>,
    /// Aktualni barva a font textu (meni se kody `` `a `` .. v textu, plati i do dalsich radku).
    pub(super) color: TextColor,
    pub(super) font: TextFont,
    /// Jsme v tabulce `popisek: hodnota` (od `\x93` do prvniho radku bez dvojtecky).
    pub(super) table: bool,
    /// Barva car a ramecku; `\xB3` ji muze prepnout na barvu textu (viz profil).
    line_color: usize,
    pub(super) heading_tables: &'a [[u8; 8]],
    pub(super) text_colors: &'a [[u8; 2]],
    pub(super) texture: &'a [u8],
    issue: &'a Issue,
    checked: &'a [bool],
}

impl<'a> Layout<'a> {
    pub(super) fn new(issue: &'a Issue, fonts: &'a Fonts, texture: &'a [u8], checked: &'a [bool], pal: Palette, img_pal: Option<Palette>, canvas: Canvas) -> Self {
        let mut l = Self {
            profile: EngineProfile::of(issue),
            fonts,
            pal,
            img_pal,
            per_image_palettes: true,
            canvas,
            links: Vec::new(),
            images: Vec::new(),
            checkboxes: Vec::new(),
            color: plain(0),
            font: TextFont::Normal,
            table: false,
            line_color: LINE_COLOR,
            heading_tables: &issue.heading_tables,
            text_colors: &issue.text_colors,
            texture,
            issue,
            checked,
        };
        l.color = l.text_color(b'a');
        l
    }

    /// Vysazi polozky sloupce od `top`; vraci, kde sloupec skoncil.
    pub(super) fn column(&mut self, col: &Column, mid: i32, top: i32) -> i32 {
        let mut y = top;
        let mut frame_start: Option<i32> = None;
        let left = mid - col.width / 2;
        for item in &col.items {
            match item {
                Item::Text(t) => y = self.text(t, mid, y, col.width),
                Item::Heading { color, font, text, link } => {
                    let h = self.heading(*color, *font, text, mid, y);
                    if let Some(target) = link {
                        self.links.push(Link { x: h.x - 4, y, w: h.width + 8, h: h.height, target: target.clone() });
                    }
                    y += h.height;
                }
                Item::Image { name, half_width, double_height } => {
                    if let Some(img) = self.issue.image(name) {
                        let colors = self.issue.find(name).map_or(256, |e| usize::from(e.colors));
                        y = self.image(&img, colors, mid, y, *half_width, *double_height);
                    }
                }
                Item::Rule => {
                    let c = rgb(self.pal[self.line_color]);
                    self.canvas.fill(left, y, col.width, self.profile.rule_thickness, c);
                }
                Item::VLine => {
                    if self.profile.frame_takes_text_color {
                        self.line_color = self.color.0;
                    }
                    if let Some(start) = frame_start.take() {
                        let c = rgb(self.pal[self.line_color]);
                        self.canvas.fill(left, start, 1, y - start, c);
                        self.canvas.fill(left + col.width - 1, start, 1, y - start, c);
                    } else {
                        frame_start = Some(y);
                    }
                }
                Item::Checkbox(t) => y = self.checkbox(t, mid, y, col.width),
                Item::Marble(t) => y = self.marble(t, mid, y, col.width),
                Item::TableStart => self.table = true,
            }
        }
        self.table = false;
        y
    }

    /// Zaskrtavatko: ctverecek a popis zarovnany doleva / do bloku az k pravemu okraji sloupce.
    fn checkbox(&mut self, label: &[u8], mid: i32, y: i32, width: i32) -> i32 {
        let bx = mid - CHECKBOX_OFFSET;
        let on = self.checked.get(self.checkboxes.len()).copied().unwrap_or(false);
        if let Some(sprites) = &self.issue.checkbox {
            let sprite = &sprites[usize::from(!on)];
            for (i, &v) in sprite.iter().enumerate() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                let (sx, sy) = ((i % CHECKBOX_W) as i32, (i / CHECKBOX_W) as i32);
                if v != 0 {
                    self.canvas.put(bx + sx, y + sy, rgb(self.pal[usize::from(v)]));
                }
            }
        }
        let (left, right) = (bx + CHECKBOX_LABEL_GAP, mid - width / 2 + width);
        let mut line = vec![b'@'];
        line.extend_from_slice(label);
        let end = self.text(&line, (left + right) / 2, y, right - left);
        self.checkboxes.push(Link { x: bx, y, w: right - bx, h: (end - y).max(16), target: String::new() });
        end
    }

    /// Mramorovy pruh pres sirku sloupce s textem uprostred.
    fn marble(&mut self, text: &[u8], mid: i32, y: i32, width: i32) -> i32 {
        let h = self.fonts.normal.height();
        let left = mid - width / 2;
        for yy in 0..h {
            for xx in 0..width {
                let bg = crate::par94tex::at(self.texture, left + xx, y + yy);
                let c = rgb(self.pal[if bg & 2 != 0 { MARBLE_LIGHT } else { MARBLE_DARK }]);
                self.canvas.put(left + xx, y + yy, c);
            }
        }
        let (words, _) = self.words(text);
        let space = self.space();
        let words: Vec<Word> = words.iter().map(|w| w.iter().map(|g| super::text::Glyph { color: plain(MARBLE_TEXT), ..*g }).collect()).collect();
        let total: i32 = words.iter().map(|w| self.word_width(w) + space).sum::<i32>() - space;
        let mut x = mid - total / 2;
        for w in &words {
            x = self.draw_word(w, x, y + self.fonts.normal.size_over) + space;
        }
        y + h
    }
}
