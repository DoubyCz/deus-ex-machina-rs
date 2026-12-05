//! Dialog "MiniHelp" Deus ex Machina (tlacitko help v shellu, klavesa F1).
//!
//! Prepsano z `SRC/SUPP.PAS` (`Menu_Help`) a CiA `CIA/DIALOGY.PAS` (`dlgMenu`, `dlgMenuKod`),
//! `CIA/DIALOG.PAS` (`TDialog.Init`, `Frame`, `WriXY`, `PutButton`, barvy `framein`, `textlo`,
//! `textbut`) a `VGA.PAS` (`attrCol` = barvy textoveho rezimu). Font `!14.FN` vybira Machina
//! pro obrazovky 401-480 radku (`my_dlgPreInit`).

use machina_core::fnfont::Font;

/// Barvy textoveho rezimu (`attrCol`).
const ATTR: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAAAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55,
    0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];
const FRAMEIN: u8 = 0x30;
const TEXTBUT: u8 = 0x1F;
const TEXTLO: u8 = 8 + FRAMEIN;
/// Sirka polozky `LeftRight(..., msir)` v `Menu_Help`.
const MSIR: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpKey {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    /// Paralaxa pozadi (pridano, Machina F9 nepouzivala).
    F9,
    F12,
    Esc,
}

/// Obrazovka, do ktere se dialog kresli.
struct Scr<'a> {
    buf: &'a mut [u32],
    w: i32,
    h: i32,
}

impl Scr<'_> {
    #[allow(clippy::cast_sign_loss)]
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.buf[(yy * self.w + xx) as usize] = c;
            }
        }
    }
}

pub struct MenuDialog {
    title: String,
    items: Vec<(String, HelpKey)>,
    /// Vybrana polozka (`buttK`), od 0.
    pub selected: usize,
    // umisteni v pixelech obrazovky
    x1: i32,
    y1: i32,
    mul_x: i32,
    mul_y: i32,
    chr_x: i32,
    chr_y: i32,
}

/// `LeftRight(levy, pravy, len)`: levy text vlevo, pravy vpravo, mezi nimi mezery.
fn left_right(l: &str, r: &str, len: usize) -> String {
    // aspon jedna mezera (dlouha polozka Rust verze by jinak splynula s klavesou)
    let pad = len.saturating_sub(l.chars().count() + r.chars().count()).max(1);
    format!("{l}{}{r}", " ".repeat(pad))
}

/// Polozky `Menu_Help` (texty z `LANG-MACH/LANG1.INC`). Hudba (F8) jen s RAIN, tu nemame.
fn help_items(effects: bool) -> Vec<(String, HelpKey)> {
    let effects = if effects { "Paralaxa a animované přechody: zap." } else { "Paralaxa a animované přechody: vyp." };
    [
        ("Toto menu.", "(F1)", HelpKey::F1),
        ("Setup.", "(F2)", HelpKey::F2),
        ("Stránky podle autorů.", "(F3)", HelpKey::F3),
        ("Volba projektu.", "(F4)", HelpKey::F4),
        // Machina: "Volba rozliseni."; rozliseni se tu prizpusobuje oknu
        ("Celá obrazovka / okno.", "(F5)", HelpKey::F5),
        ("Volba jazyka.", "(F6)", HelpKey::F6),
        ("Export stránky.", "(F7)", HelpKey::F7),
        // funkce Rust verze: paralaxa pozadi a animovane prechody stranek (prolinani) spolecne
        (effects, "(F9)", HelpKey::F9),
        ("Náhlá smrt.", "(F12)", HelpKey::F12),
        // "Editor palety" (mezernik) jen nad strankami, ktere nejsou obrazkem; nemame ho
        ("Hlavní menu.", "(Esc)", HelpKey::Esc),
    ]
    .into_iter()
    .map(|(l, r, k)| (left_right(l, r, MSIR), k))
    .collect()
}

/// `AvgSir`: prumerna sirka velkych pismen A-Z (zaokrouhleno nahoru).
fn avg_width(font: &Font) -> i32 {
    let ws: Vec<i32> = (b'A'..=b'Z').map(|c| font.advance(c) - font.add_space).filter(|&w| w > 0).collect();
    if ws.is_empty() {
        return font.height() / 2;
    }
    let n = i32::try_from(ws.len()).unwrap_or(1);
    (ws.iter().sum::<i32>() + n - 1) / n
}

impl MenuDialog {
    /// MiniHelp vystredeny na obrazovce `sw` x `sh`. `preselect` = posledni vybrana polozka.
    /// `effects` = paralaxa pozadi a animovane prechody (polozka F9 ukazuje stav).
    pub fn help(font: &Font, sw: i32, sh: i32, preselect: usize, effects: bool) -> Self {
        Self::new(font, sw, sh, format!("Deus ex Machina {}", "3.52"), help_items(effects), preselect)
    }

    fn new(font: &Font, sw: i32, sh: i32, title: String, items: Vec<(String, HelpKey)>, preselect: usize) -> Self {
        let nadpis = 2;
        let le = items.iter().map(|(s, _)| s.chars().count()).max().unwrap_or(0).max(title.chars().count());
        let chr_x = i32::try_from(le).unwrap_or(36) + 4;
        let chr_y = i32::try_from(items.len()).unwrap_or(0) + 2 + nadpis;
        let mul_x = avg_width(font);
        let mul_y = font.height();
        Self {
            title,
            selected: preselect.min(items.len() - 1),
            items,
            x1: (sw - chr_x * mul_x) / 2,
            y1: (sh - chr_y * mul_y) / 2,
            mul_x,
            mul_y,
            chr_x,
            chr_y,
        }
    }

    pub fn key(&self) -> HelpKey {
        self.items[self.selected].1
    }

    pub fn up(&mut self) {
        let n = self.items.len();
        self.selected = (self.selected + n - 1) % n;
    }

    pub fn down(&mut self) {
        self.selected = (self.selected + 1) % self.items.len();
    }

    pub fn home(&mut self) {
        self.selected = 0;
    }

    pub fn end(&mut self) {
        self.selected = self.items.len() - 1;
    }

    /// Polozka pod mysi (`ButtUnder`: radek tlacitka a sirka jeho textu), od 0.
    pub fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        let cx = (x - self.x1).div_euclid(self.mul_x);
        let cy = (y - self.y1).div_euclid(self.mul_y);
        let i = usize::try_from(cy - 1 - 2).ok()?;
        let len = i32::try_from(self.items.get(i)?.0.chars().count()).ok()? + 2;
        (cx >= 1 && cx < 1 + len).then_some(i)
    }

    /// `WriXY`: pozadi bunek barvou atributu, text pismem v pevnych bunkach `mulX`.
    fn wrixy(&self, scr: &mut Scr, font: &Font, attr: u8, (cx, cy): (i32, i32), text: &str) {
        let (fore, back) = (ATTR[usize::from(attr % 16)], ATTR[usize::from(attr / 16)]);
        let n = i32::try_from(text.chars().count()).unwrap_or(0);
        let (px, py) = (self.x1 + cx * self.mul_x, self.y1 + cy * self.mul_y);
        scr.fill(px, py, n * self.mul_x, self.mul_y, back);
        let (sw, sh) = (scr.w, scr.h);
        for (k, ch) in text.chars().enumerate() {
            let b = if ch == '─' { 0xC4 } else { machina_core::kamenicky::encode_char(ch).unwrap_or(b'?') };
            let x = px + i32::try_from(k).unwrap_or(0) * self.mul_x;
            font.draw_char(b, x, py + font.size_over, &mut |gx, gy, _, _| {
                if (0..sw).contains(&gx) && (0..sh).contains(&gy) {
                    #[allow(clippy::cast_sign_loss)]
                    let i = (gy * sw + gx) as usize;
                    scr.buf[i] = fore;
                }
            });
        }
    }

    /// Vykresli dialog do obrazovky `sw` x `sh`.
    /// Otisk vseho, co ovlivnuje vzhled (GPU nahrava dialog jen pri zmene).
    pub fn state_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.title, self.selected, self.x1, self.y1, self.mul_x, self.mul_y, self.chr_x, self.chr_y).hash(&mut h);
        for (t, _) in &self.items {
            t.hash(&mut h);
        }
        h.finish()
    }

    pub fn draw(&self, buf: &mut [u32], sw: i32, sh: i32, font: &Font) {
        let scr = &mut Scr { buf, w: sw, h: sh };
        let (w, h) = (self.chr_x * self.mul_x, self.chr_y * self.mul_y);
        // `Frame`: 10 vnorenych obdelniku sedych (stred ramecku plochy), uvnitr framein (tyrkys)
        const COLS: i32 = 9;
        for i in 0..=COLS {
            let x = i * self.mul_x / COLS;
            let y = i * self.mul_x * sh * 4 / (sw * COLS * 3);
            let c = if i == COLS {
                ATTR[usize::from(FRAMEIN / 16)]
            } else {
                let j = if (2..=COLS - 1 - 2).contains(&i) { COLS / 2 } else { i };
                let v = u32::try_from(255 * (j + 3) / (COLS + 1)).unwrap_or(255);
                (v << 16) | (v << 8) | v
            };
            scr.fill(self.x1 + x, self.y1 + y, w - 2 * x, h - 2 * y, c);
        }
        self.wrixy(scr, font, TEXTLO, (1, 1), &format!(" {}", self.title));
        let le = self.chr_x - 4;
        self.wrixy(scr, font, FRAMEIN, (1, 2), &"─".repeat(usize::try_from(le + 2).unwrap_or(0)));
        for (i, (text, _)) in self.items.iter().enumerate() {
            let attr = if i == self.selected { TEXTBUT } else { TEXTLO };
            let cy = i32::try_from(i).unwrap_or(0) + 3;
            self.wrixy(scr, font, attr, (1, cy), &format!(" {text} "));
        }
    }
}
