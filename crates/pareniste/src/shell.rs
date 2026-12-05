//! "Shell" Deus ex Machina: obrazovka s tlacitky nalezenych projektu (cisel).
//!
//! Prepsano z `SRC/SUPP.PAS`: `ShowButts` (rozlozeni), `MakeButt` + `Frame` (vzhled tlacitka),
//! `InitMakeButt` (barvy a fonty), `Str2BoxW` v `WRITER1.PAS` (nahled nebo napis v okenku).
//! Obrazovka aspon 640x480 se ctvercovymi body; v okne jineho pomeru stran je sirsi nebo vyssi
//! (Machina pocitala rozlozeni z rozliseni, tlacitka tu maji velikost jako pri 640x480 a vic
//! se jich vejde vedle sebe). V pozadi titulni obrazek `!TITLE.JPG` z `dm.dm`, zvetseny tak,
//! aby pokryl celou plochu bez deformace.

use machina_core::fnfont::Font;

/// Zakladni (nejmensi) obrazovka shellu; z ni velikost tlacitek a listy.
pub const W: i32 = 640;
pub const H: i32 = 480;

/// Platno shellu `w` x `h`.
struct Buf<'a> {
    px: &'a mut [u32],
    w: i32,
    h: i32,
}

/// Logicka velikost shellu pro okno `win_w` x `win_h`: aspon 640x480, ctvercove body,
/// pomer stran jako okno.
#[must_use]
pub fn size_for_window(win_w: u32, win_h: u32) -> (i32, i32) {
    let (ww, wh) = (f64::from(win_w.max(1)), f64::from(win_h.max(1)));
    let scale = (ww / f64::from(W)).min(wh / f64::from(H));
    #[allow(clippy::cast_possible_truncation)]
    ((ww / scale).round().max(f64::from(W)) as i32, (wh / scale).round().max(f64::from(H)) as i32)
}

/// Obrazek 0x00RRGGBB.
#[derive(Clone)]
pub struct Pic {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Pic {
    #[allow(clippy::cast_sign_loss)]
    fn at(&self, x: i32, y: i32) -> u32 {
        self.px[(y * self.w + x) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    System,
    Setup,
    Help,
    DosShell,
    Quit,
    Project(usize),
}

/// Projekt (cislo) v nabidce: `label` = popisek z hlavicky DM (max 5 znaku), `name` = nazev projektu.
pub struct Project {
    pub label: String,
    pub name: String,
    pub thumb: Option<Pic>,
}

struct Button {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    action: Action,
}

/// Barvy z `InitMakeButt` (O = vnejsek, I = okenko, Tx = text, Fr = ramecek).
const BC_O: u32 = 0x00A0A0;
const BC_O_TX_LO: u32 = 0x006868;
const BC_O_TX_HI: u32 = 0x00D4D4;
const BC_O_FR_LO: u32 = 0x00D4D4;
const BC_O_FR_HI: u32 = 0x006868;
const BC_I: u32 = 0x006868;
const BC_I_TX: u32 = 0xC8C800;
const BC_I_FR_LO: u32 = 0x004444;
const BC_I_FR_HI: u32 = 0x00D4D4;
/// `buttram`
const BUTTRAM: f64 = 220.0;

pub struct Shell {
    background: Pic,
    buttons: Vec<Button>,
    pub frame: Vec<u32>,
    w: i32,
    h: i32,
    /// Zvysi se pri kazde zmene `frame` (GPU ho nahrava jen pri zmene).
    pub generation: u64,
}

/// Popisky horni listy z `LANG-MACH/LANG1.INC` (`_setup1/2`, `_help1/2`, `_shell1/2`, `_konec1/2`).
pub struct TopLabels<'a> {
    pub system: (&'a str, &'a str),
    pub thumbs: [Option<Pic>; 5],
}

pub struct Fonts<'a> {
    /// `bard.fn` - napis v okenku
    pub label: &'a Font,
    /// `ChooseFont(640, 480)` = `modern.fn` - nazev pod okenkem
    pub caption: &'a Font,
}

fn put(buf: &mut Buf<'_>, x: i32, y: i32, c: u32) {
    if (0..buf.w).contains(&x) && (0..buf.h).contains(&y) {
        #[allow(clippy::cast_sign_loss)]
        let i = (y * buf.w + x) as usize;
        buf.px[i] = c;
    }
}

fn fill(buf: &mut Buf<'_>, x: i32, y: i32, w: i32, h: i32, c: u32) {
    for yy in y..y + h {
        for xx in x..x + w {
            put(buf, xx, yy, c);
        }
    }
}

/// `Frame`: pravy a spodni okraj `hi`, horni a levy `lo` (poradi jako v originale).
#[allow(clippy::too_many_arguments)]
fn frame(buf: &mut Buf<'_>, x: i32, y: i32, w: i32, h: i32, rw: i32, rh: i32, hi: u32, lo: u32) {
    fill(buf, x + w - rw, y, rw, h, hi);
    fill(buf, x, y, w, rh, lo);
    fill(buf, x, y + h - rh, w, rh, hi);
    fill(buf, x, y, rw, h, lo);
}

/// Napis do okenka (`Str2BoxW` bez obrazku): vystredit, a kdyz se nevejde, `side` rozhodne
/// kterou cast ukazat (0 stred, 2 pravy kraj). Mimo okenko se nekresli.
#[allow(clippy::too_many_arguments)]
fn text_box(buf: &mut Buf<'_>, font: &Font, text: &str, x: i32, y: i32, w: i32, h: i32, side: i32, color: u32, back: u32) {
    fill(buf, x, y, w, h, back);
    let bytes: Vec<u8> = text.chars().map(|c| machina_core::kamenicky::encode_char(c).unwrap_or(b'?')).collect();
    let tw = font.text_width(&bytes);
    let tx = if tw <= w || side == 0 { x + (w - tw) / 2 } else { x + w - tw };
    let base = y + (h - font.height()) / 2 + font.size_over;
    let mut cx = tx;
    for &c in &bytes {
        cx += font.draw_char(c, cx, base, &mut |px, py, _, _| {
            if px >= x && px < x + w && py >= y && py < y + h {
                put(buf, px, py, color);
            }
        });
    }
}

/// Nahled do okenka (`ResizeBtF2Box`, nejblizsi soused).
fn pic_box(buf: &mut Buf<'_>, pic: &Pic, x: i32, y: i32, w: i32, h: i32) {
    for yy in 0..h {
        for xx in 0..w {
            put(buf, x + xx, y + yy, pic.at(xx * pic.w / w.max(1), yy * pic.h / h.max(1)));
        }
    }
}

/// `MakeButt` + `AddButt`.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
fn make_button(buf: &mut Buf<'_>, fonts: &Fonts, x0: i32, y0: i32, w: i32, h: i32, pc1: &str, pic: Option<&Pic>, pc2: &str, highlight: bool) {
    let k = f64::from(w) / f64::from(W) + f64::from(h) / f64::from(H);
    let rw = (k * f64::from(W) / BUTTRAM + 1.0).round() as i32;
    let rh = (k * f64::from(H) / BUTTRAM + 1.0).round() as i32;
    let obtah = 1;
    let botvys = fonts.caption.height().min(h - 2 * rh);
    let (winx, winy) = ((2 + obtah) * rw, (2 + obtah) * rh);
    let winsir = w - (4 + 2 * obtah) * rw;
    let winvys = h - (4 + obtah) * rh - botvys;
    fill(buf, x0, y0, w, h, BC_O);
    frame(buf, x0, y0, w, h, rw, rh, BC_O_FR_HI, BC_O_FR_LO);
    if winvys > 0 {
        frame(buf, x0 + winx - rw, y0 + winy - rh, winsir + 2 * rw, winvys + 2 * rh, rw, rh, BC_I_FR_HI, BC_I_FR_LO);
        if let Some(p) = pic {
            pic_box(buf, p, x0 + winx, y0 + winy, winsir, winvys);
        } else {
            text_box(buf, fonts.label, pc1, x0 + winx, y0 + winy, winsir, winvys, 0, BC_I_TX, BC_I);
        }
    }
    let color = if highlight { BC_O_TX_HI } else { BC_O_TX_LO };
    text_box(buf, fonts.caption, pc2, x0 + rw, y0 + h - rh - botvys, w - 2 * rw, botvys, 2, color, BC_O);
}

impl Shell {
    #[must_use]
    pub fn new(background: Pic) -> Self {
        #[allow(clippy::cast_sign_loss)]
        let frame = vec![0; (W * H) as usize];
        Self { background, buttons: Vec::new(), frame, w: W, h: H, generation: 0 }
    }

    /// Logicka velikost obrazovky shellu.
    #[must_use]
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    /// Prizpusobit velikost oknu; `true` = zmenila se a je treba znovu `layout`.
    pub fn fit_window(&mut self, win_w: u32, win_h: u32) -> bool {
        let s = size_for_window(win_w, win_h);
        if s == (self.w, self.h) {
            return false;
        }
        (self.w, self.h) = s;
        true
    }

    /// `ShowButts` (bez seznamu rozliseni, `buttpics` zapnute). `current` = aktualni projekt.
    pub fn layout(&mut self, fonts: &Fonts, top: &TopLabels, projects: &[Project], current: Option<usize>) {
        let (sw, sh) = (self.w, self.h);
        #[allow(clippy::cast_sign_loss)]
        let mut px = vec![0u32; (sw * sh) as usize];
        let buf = &mut Buf { px: &mut px, w: sw, h: sh };
        // pozadi pres celou plochu bez deformace (prebytek se orizne rovnomerne)
        let bg = &self.background;
        let k = (f64::from(sw) / f64::from(bg.w.max(1))).max(f64::from(sh) / f64::from(bg.h.max(1)));
        #[allow(clippy::cast_possible_truncation)]
        let (cw, ch) = ((f64::from(sw) / k) as i32, (f64::from(sh) / k) as i32);
        let (cx, cy) = ((bg.w - cw) / 2, (bg.h - ch) / 2);
        for y in 0..sh {
            for x in 0..sw {
                let (bx, by) = (cx + x * cw / sw, cy + y * ch / sh);
                put(buf, x, y, bg.at(bx.clamp(0, bg.w - 1), by.clamp(0, bg.h - 1)));
            }
        }
        self.buttons.clear();

        // horni lista: 5 tlacitek, mezi Setup a Help mezera Xres/40
        let topvys = H / 5;
        let mut x = 0;
        let mut zbyva = 5;
        let items: [(Action, &str, &str); 5] = [
            (Action::System, top.system.0, top.system.1),
            (Action::Setup, "set", "Setup"),
            (Action::Help, "help", "MiniHelp"),
            (Action::DosShell, "shell", "DOS shell"),
            (Action::Quit, "bye", "Konec"),
        ];
        for (i, (action, pc1, pc2)) in items.into_iter().enumerate() {
            if i == 2 {
                x += W / 40;
            }
            let w = (sw - x) / zbyva;
            make_button(buf, fonts, x, 0, w, topvys, pc1, top.thumbs[i].as_ref(), pc2, false);
            self.buttons.push(Button { x, y: 0, w, h: topvys, action });
            x += w;
            zbyva -= 1;
        }

        // projekty: ridke vyplnovani (husté az pri velkem poctu, to tu nepotrebujeme)
        let n = i32::try_from(projects.len()).unwrap_or(0);
        if n > 0 {
            let mut y = topvys;
            let (bw, bh) = (W / 6, H / 6);
            let (mx, my) = (W / 36, H / 36);
            let vedlesebe = sw / (bw + mx);
            let lines = (n - 1 + vedlesebe) / vedlesebe;
            y += (sh - y - (lines * (bh + my) - my)) / 2;
            let mut done = 0;
            for i in 1..=lines {
                let perline = (n - done) / (lines + 1 - i);
                let mut x = (sw - (perline * (bw + mx) - mx)) / 2;
                for _ in 0..perline {
                    #[allow(clippy::cast_sign_loss)]
                    let p = &projects[done as usize];
                    #[allow(clippy::cast_sign_loss)]
                    let idx = done as usize;
                    make_button(buf, fonts, x, y, bw, bh, &p.label, p.thumb.as_ref(), &p.name, current == Some(idx));
                    self.buttons.push(Button { x, y, w: bw, h: bh, action: Action::Project(idx) });
                    x += bw + mx;
                    done += 1;
                }
                y += bh + my;
            }
        }
        self.frame = px;
        self.generation += 1;
    }

    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<Action> {
        self.buttons.iter().find(|b| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h).map(|b| b.action)
    }
}
