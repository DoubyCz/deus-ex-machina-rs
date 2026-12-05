//! Nadpisy `|X` a tlacitka `\x7FX`: velke pismo (normalni zvetsene 8x / 4x) se stinovanim
//! od okraje ("blob" z `CIA/FONTY.PAS`) nebo s rezimy pracujicimi s pozadim, a Bard.

use super::canvas::rgb;
use super::layout::Layout;
use super::page::HeadFont;
use crate::fnfont::Font;

/// Kolik obtahu od okraje "blob" rozlisuje (obrys = 1, dovnitr 2..7, zbytek 8).
const BLOB_LEVELS: u8 = 8;
/// Okraj masky okolo pisma (blob saha za obrys).
const MARGIN: i32 = 2;
/// Tabulka, kdyz cislo pro pismeno zadnou nema: zluta ve 4 jasech.
const DEFAULT_TABLE: [u8; 8] = [13, 14, 15, 16, 16, 16, 16, 16];

/// Jak se obarvi pixel nadpisu podle vzdalenosti od okraje `v` (1-8). Prvni bajt tabulky stylu
/// muze byt rezim, ktery pracuje s pozadim (c. 3 a 4, `0x6940`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    /// Barvy z tabulky podle vzdalenosti.
    Table([u8; 8]),
    /// `FB`: barvy z tabulky, `0` = pruhledne.
    TableTransparent([u8; 8]),
    /// `FC`: obrys stin pozadi, vnitrek barva 0x22.
    Hollow,
    /// `FD`: jen stin okraje do pozadi.
    EdgeShadow,
    /// `FE`: vyryte do pozadi.
    Engraved,
    /// `FF`: vyrazene do textury.
    Embossed,
}

impl Shading {
    #[must_use]
    pub fn from_table(t: [u8; 8]) -> Self {
        match t[0] {
            0xFF => Self::Embossed,
            0xFE => Self::Engraved,
            0xFD => Self::EdgeShadow,
            0xFC => Self::Hollow,
            0xFB => Self::TableTransparent(t),
            _ => Self::Table(t),
        }
    }

    /// Pismo se sklada z pozadi (FC-FF): jina rutina prehravace s predkreslenymi znaky.
    #[must_use]
    pub fn uses_background(self) -> bool {
        matches!(self, Self::Hollow | Self::EdgeShadow | Self::Engraved | Self::Embossed)
    }

    /// Index palety pro pixel ve vzdalenosti `v` nad pozadim `bg`; `None` = nekreslit.
    #[must_use]
    pub fn color(self, v: u8, bg: u8) -> Option<u8> {
        let i = usize::from(v) - 1;
        match self {
            Self::Embossed => Some(bg.wrapping_add(v).wrapping_sub(6)),
            Self::Engraved => Some(bg.saturating_sub(v).max(0x19)),
            Self::EdgeShadow => (v < 5).then(|| bg.wrapping_sub(v)),
            Self::Hollow => Some(if v < 5 { bg.wrapping_sub(v) } else { 0x22 }),
            Self::TableTransparent(t) => Some(t[i]).filter(|&c| c != 0),
            Self::Table(t) => Some(t[i]),
        }
    }
}

/// Bitova maska textu nadpisu s okrajem [`MARGIN`].
struct Mask {
    w: i32,
    h: i32,
    on: Vec<bool>,
}

impl Mask {
    /// Text pismem `font`, znaky po `advance`. Dole rezerva na celou vysku pisma: ozdobna velka
    /// pismena Bardu (T, S, C) maji kudrlinky hluboko pod uctiari a original je kresli cele.
    fn render(font: &Font, text: &[u8], width: i32, advance: impl Fn(u8) -> i32) -> Self {
        let (w, h) = (width + 2 * MARGIN, 2 * font.height().max(1) + 2 * MARGIN);
        #[allow(clippy::cast_sign_loss)]
        let mut on = vec![false; (w * h) as usize];
        let mut pen = MARGIN;
        for &c in text {
            font.draw_char(c, pen, MARGIN + font.size_over, &mut |px, py, _, _| {
                if (0..w).contains(&px) && (0..h).contains(&py) {
                    #[allow(clippy::cast_sign_loss)]
                    let i = (py * w + px) as usize;
                    on[i] = true;
                }
            });
            pen += advance(c);
        }
        Self { w, h, on }
    }

    #[allow(clippy::cast_sign_loss)]
    fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    fn get(&self, x: i32, y: i32) -> bool {
        self.on[self.idx(x, y)]
    }

    /// Vzdalenost od okraje pro kazdy pixel pisma ("blob" v CiA): 0 mimo, obrys 1, dovnitr az 8.
    fn blob(&self) -> Vec<u8> {
        let mut dist: Vec<u8> = self.on.iter().map(|&b| if b { u8::MAX } else { 0 }).collect();
        for level in 1..BLOB_LEVELS {
            let snapshot = dist.clone();
            for y in 1..self.h - 1 {
                for x in 1..self.w - 1 {
                    let touches = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| snapshot[self.idx(x + dx, y + dy)] < level);
                    if snapshot[self.idx(x, y)] == u8::MAX && touches {
                        dist[self.idx(x, y)] = level;
                    }
                }
            }
        }
        dist.iter().map(|&d| d.min(BLOB_LEVELS)).collect()
    }
}

/// Vysazeny nadpis: levy okraj textu, sirka a vyska radku.
pub struct Placed {
    pub x: i32,
    pub width: i32,
    pub height: i32,
}

impl Layout<'_> {
    fn heading_font(&self, f: HeadFont) -> &Font {
        match f {
            HeadFont::Big => &self.fonts.big,
            HeadFont::BigPul => &self.fonts.big_pul,
            HeadFont::Bard => &self.fonts.bard,
        }
    }

    /// Nadpis stylu `color` (pismeno A=0...) uprostred `mid` na radku `y`.
    pub(super) fn heading(&mut self, color: u8, font: HeadFont, text: &[u8], mid: i32, y: i32) -> Placed {
        let shading = Shading::from_table(self.heading_tables.get(usize::from(color)).copied().unwrap_or(DEFAULT_TABLE));
        let f = self.heading_font(font);
        // Velke pismo jde po `k*(w-1)+1`, kde w je sirka znaku z tabulky prehravace (c. 1 `0x3D06`).
        // Rezimy z pozadi kresli jina rutina s predkreslenymi znaky a sirkami z FN fontu
        // (vyrazene `Uvodnik` c. 3 sedi jen tak). Bard ma sirky vlastni.
        let advance = |c: u8| match font.scale() {
            Some(k) if f.has_widths() && !shading.uses_background() => {
                let w = f.advance(c);
                if w > 0 { k * (w - 1) + 1 } else { 0 }
            }
            Some(_) if f.has_widths() => f.fn_advance(c),
            _ => f.advance(c),
        };
        let width = text.iter().map(|&c| advance(c)).sum::<i32>().max(1);
        let height = f.height().max(1);
        let mask = Mask::render(f, text, width, advance);
        let Some(k) = font.scale() else {
            let x = mid - width / 2;
            self.draw_bard(&mask, color, x, y);
            return Placed { x, width, height };
        };
        let x = self.profile.heading_origin.left(mid, width, k);
        // rezimy FC-FF jsou o dalsi bod vlevo (zmereno na vyrazenem `Uvodnik` c. 3); FB ne
        let x = if shading.uses_background() { x - 1 } else { x };
        self.draw_shaded(&mask, shading, x, y);
        Placed { x, width, height }
    }

    /// Bard (c. 3 a 4): tabulky stylu nepouziva, pismo barvou "cislo pismene + 1" (`c` -> 3,
    /// `r` -> 18), pod kazdym jeho pixelem, pod kterym je volno, 1px odlesk barvou o 1 vyssi
    /// (c. 3 `0x7B76`, c. 4 `0x81E1`: `inc ax; push ax`, kresli `0x6F73`). Svisle o 1 px niz
    /// nez velke nadpisy (zmereno na `games`).
    fn draw_bard(&mut self, mask: &Mask, color: u8, x0: i32, y: i32) {
        let base = usize::from(color) + 1;
        let (fill, shine) = (rgb(self.pal[base.min(255)]), rgb(self.pal[(base + 1).min(255)]));
        for my in 0..mask.h {
            for mx in 0..mask.w {
                let (px, py) = (x0 + mx - MARGIN, y + my - 1);
                if mask.get(mx, my) {
                    self.canvas.put(px, py, fill);
                } else if my > 0 && mask.get(mx, my - 1) {
                    self.canvas.put(px, py, shine);
                }
            }
        }
    }

    /// Velky nadpis: stinovani od okraje podle stylu.
    fn draw_shaded(&mut self, mask: &Mask, shading: Shading, x0: i32, y: i32) {
        let dist = mask.blob();
        for my in 0..mask.h {
            for mx in 0..mask.w {
                let v = dist[mask.idx(mx, my)];
                if v == 0 {
                    continue;
                }
                let (px, py) = (x0 + mx - MARGIN, y + my - MARGIN);
                let bg = crate::par94tex::at(self.texture, px, py);
                if let Some(i) = shading.color(v, bg) {
                    let c = rgb(self.pal[usize::from(i)]);
                    self.canvas.put(px, py, c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rezimy_stylu() {
        assert_eq!(Shading::from_table([0xFF, 0, 0, 0, 0, 0, 0, 0]), Shading::Embossed);
        assert!(Shading::Embossed.uses_background());
        assert!(!Shading::from_table([0xFB, 4, 3, 2, 0, 0, 0, 0]).uses_background());
        // vyrazene: pozadi + vzdalenost - 6
        assert_eq!(Shading::Embossed.color(8, 30), Some(32));
        // FB: nula je pruhledna
        assert_eq!(Shading::from_table([0xFB, 4, 3, 2, 0, 0, 0, 0]).color(5, 30), None);
        assert_eq!(Shading::Hollow.color(6, 30), Some(0x22));
    }
}
