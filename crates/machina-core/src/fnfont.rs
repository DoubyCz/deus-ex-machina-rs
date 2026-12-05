//! Bitmapove fonty `.FN` (format z CiA, `CIA/FONTY.PAS`).
//!
//! Magic (7 B), nazev zakonceny nulou, `firstchar`, `lastchar`, `sizeover: i8`,
//! `sizeunder: i8`, `addspace: u8`, `future: u8` (vzdy 0), pak 7 B na znak:
//! `relx: i8, rely: i8, sirb: u8, vysb: u8, shift: u8, ofsb: u16` (offset bitmapy
//! od zacatku souboru). Bitmapy jsou 1 bit na pixel, po radcich zarovnanych na bajt,
//! nejvyssi bit vlevo. Znaky jsou v kodovani Kamenickych.

const MAGIC: &[u8] = b"\xEBm\xD5on\xE7 ";

#[derive(Debug, Clone, Copy, Default)]
struct Glyph {
    relx: i8,
    rely: i8,
    w: u8,
    h: u8,
    shift: u8,
    ofs: u16,
}

#[derive(Debug, Clone)]
pub struct Font {
    data: Vec<u8>,
    glyphs: Vec<Option<Glyph>>,
    pub name: String,
    pub size_over: i32,
    pub size_under: i32,
    pub add_space: i32,
    /// Sirky znaku podle prehravace (prebiji sirky z FN souboru), viz `Issue::text_widths`.
    widths: Option<Box<[i32; 256]>>,
}

impl Font {
    /// Nacte font z obsahu souboru. `None` pro neplatna data.
    #[must_use]
    pub fn parse(data: &[u8]) -> Option<Self> {
        let rest = data.strip_prefix(MAGIC)?;
        let name_len = rest.iter().position(|&b| b == 0)?;
        let name = crate::kamenicky::decode(&rest[..name_len]);
        let mut i = MAGIC.len() + name_len + 1;
        let first = *data.get(i)?;
        let last = *data.get(i + 1)?;
        let size_over = i32::from(data.get(i + 2).copied()?.cast_signed());
        let size_under = i32::from(data.get(i + 3).copied()?.cast_signed());
        let add_space = i32::from(*data.get(i + 4)?);
        if *data.get(i + 5)? != 0 {
            return None;
        }
        i += 6;
        let mut glyphs = vec![None; 256];
        if first <= last {
            for c in first..=last {
                let g = data.get(i..i + 7)?;
                glyphs[usize::from(c)] = Some(Glyph {
                    relx: g[0].cast_signed(),
                    rely: g[1].cast_signed(),
                    w: g[2],
                    h: g[3],
                    shift: g[4],
                    ofs: u16::from_le_bytes([g[5], g[6]]),
                });
                i += 7;
            }
        }
        Some(Self { data: data.to_vec(), glyphs, name, size_over, size_under, add_space, widths: None })
    }

    /// Radky bitmapy znaku sirokeho nejvys 8 px (1 bajt na radek, nejvyssi bit vlevo).
    #[must_use]
    pub fn narrow_rows(&self, c: u8) -> Option<Vec<u8>> {
        let g = self.glyphs[usize::from(c)]?;
        if g.w > 8 || g.h == 0 {
            return None;
        }
        let o = usize::from(g.ofs);
        self.data.get(o..o + usize::from(g.h)).map(<[u8]>::to_vec)
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        self.size_over + self.size_under
    }

    /// O kolik se posune kurzor po znaku (vcetne mezery mezi pismeny).
    #[must_use]
    pub fn advance(&self, c: u8) -> i32 {
        if let Some(w) = &self.widths {
            return w[usize::from(c)];
        }
        self.glyphs[usize::from(c)].map_or(0, |g| i32::from(g.shift) + self.add_space)
    }

    /// Sirka znaku podle FN souboru (bez tabulky prehravace).
    #[must_use]
    pub fn fn_advance(&self, c: u8) -> i32 {
        self.glyphs[usize::from(c)].map_or(0, |g| i32::from(g.shift) + self.add_space)
    }

    /// Ma font sirky z tabulky prehravace?
    #[must_use]
    pub fn has_widths(&self) -> bool {
        self.widths.is_some()
    }

    /// Font se sirkami znaku z jineho zdroje (tabulka prehravace).
    #[must_use]
    pub fn with_widths(mut self, widths: [i32; 256]) -> Self {
        self.widths = Some(Box::new(widths));
        self
    }

    #[must_use]
    pub fn text_width(&self, text: &[u8]) -> i32 {
        text.iter().map(|&c| self.advance(c)).sum()
    }

    /// Vykresli znak, `y` je linka na ktere pismena sedi. Pro kazdy rozsviceny
    /// pixel zavola `put(x, y, radek_v_bitmape, vyska_bitmapy)`.
    pub fn draw_char(&self, c: u8, x: i32, y: i32, put: &mut impl FnMut(i32, i32, i32, i32)) -> i32 {
        let Some(g) = self.glyphs[usize::from(c)] else { return self.advance(c) };
        let bpr = usize::from(g.w).div_ceil(8);
        let base = usize::from(g.ofs);
        for row in 0..usize::from(g.h) {
            for col in 0..usize::from(g.w) {
                let Some(&byte) = self.data.get(base + row * bpr + col / 8) else { continue };
                if byte & (0x80 >> (col % 8)) != 0 {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                    put(
                        x + i32::from(g.relx) + col as i32,
                        y + i32::from(g.rely) + row as i32,
                        row as i32,
                        i32::from(g.h),
                    );
                }
            }
        }
        self.advance(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dm::Archive;

    #[test]
    fn fonty_ze_systemoveho_dm() {
        let data = include_bytes!("../../../data/dm.dm");
        let a = Archive::parse(data).unwrap();
        for name in ["TENKEJ.FN", "BIG_0.FN", "BIGPUL_0.FN", "BARD_0.FN", "TENKEJH.FN", "TENKEJHB.FN"] {
            let f = Font::parse(a.file(data, a.find(name).unwrap())).unwrap();
            assert!(f.height() > 0, "{name}");
            assert!(f.text_width(b"Pa\xa9eni\xa8t\x88") > 0, "{name}");
        }
    }
}
