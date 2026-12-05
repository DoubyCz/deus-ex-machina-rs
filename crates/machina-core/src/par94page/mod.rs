//! Stranky ranych cisel Pareniste a jejich sazba do bitmapy.
//!
//! Zdroj pravdy je Machina, ktera umi stare stranky prevest a pak je kresli, a kod puvodnich
//! prehravacu (overovany v emulaci, `tools/par94emu.py`). Rozdeleni:
//! - [`page`]: zdrojovy text stranky (hlavicka, sloupce, polozky),
//! - [`profile`]: cim se lisi prehravace jednotlivych cisel,
//! - `layout`: stav sazby a sloupec polozku po polozce,
//! - `text`, `heading`, `image`: text, nadpisy, obrazky,
//! - `canvas`: platno a barvy.
//!
//! Souradnice: obrazovka 360x464 (mode X), stranka siroka 512, radek 16 px. Podrobne v `docs/formaty.md`.

mod canvas;
mod heading;
mod image;
mod layout;
mod page;
pub mod profile;
mod text;

use crate::fnfont::Font;
use crate::par94::Issue;
pub use crate::par94tex::{PAGE_W, START_X};
use canvas::Canvas;
use layout::Layout;
pub use page::{Column, HeadFont, Item, Page};
pub use profile::EngineProfile;
pub use text::{justified_gaps, wrap};

pub const SCREEN_W: i32 = 360;
pub const SCREEN_H: i32 = 464;

/// Fonty, ktere stare stranky pouzivaji (v Machine `oldNORMAL` atd.).
pub struct Fonts {
    pub normal: Font,
    pub dabl: Font,
    pub dabl_bold: Font,
    pub big: Font,
    pub big_pul: Font,
    pub bard: Font,
}

/// Klikaci oblast stranky (odkaz nebo zaskrtavatko).
#[derive(Debug, Clone)]
pub struct Link {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub target: String,
}

/// Obdelnik obrazku na strance (body stranky), jak je vysazeny (klik ho zvetsi pres obrazovku).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Vysazena stranka. Pixely 0xFFRRGGBB, `0` = pruhledne (prosvita textura pozadi).
pub struct Rendered {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    pub links: Vec<Link>,
    /// Oblasti zaskrtavatek v poradi na strance (klik prepina).
    pub checkboxes: Vec<Link>,
    /// Obrazky na strance (klik je zvetsi pres obrazovku).
    pub images: Vec<ImageRect>,
    /// Typ prechodu z hlavicky stranky, urcuje barvy textury pozadi.
    pub gradient: u8,
    /// Pocet radku z hlavicky (scroll se podle nej omezuje).
    pub rows: i32,
    /// Pismeno textury pozadi z hlavicky.
    pub texture: u8,
    /// Zesvetleni prechodu z hlavicky.
    pub bright: u8,
}

/// Vysazi stranku do bitmapy sirky [`PAGE_W`] (obrazovka ukazuje 360 z nich).
/// `texture` = textura pozadi z [`crate::par94tex::Textures`], `checked` = stav zaskrtavatek.
#[must_use]
/// Jak kreslit vice obrazku na strance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ImagePalettes {
    /// Kazdy obrazek se svou paletou (v aplikaci: original ji prepinal podle obrazku, ktery
    /// vjizdi na obrazovku, my v plnych barvach muzeme mit vsechny spravne zaroven).
    #[default]
    PerImage,
    /// Cela stranka v jedne palete jako original hned po otevreni stranky (paleta prvniho
    /// obrazku): jen pro porovnani s vypisy emulace (`tools/re/all.sh`).
    AsOpened,
}

pub fn render(page: &Page, issue: &Issue, fonts: &Fonts, texture: &[u8], checked: &[bool]) -> Rendered {
    render_with(page, issue, fonts, texture, checked, ImagePalettes::PerImage)
}

pub fn render_with(page: &Page, issue: &Issue, fonts: &Fonts, texture: &[u8], checked: &[bool], palettes: ImagePalettes) -> Rendered {
    // platno s rezervou: obsah muze pretect pres pocet radku z hlavicky
    let height = (page.rows * 16).max(SCREEN_H) * 2 + 3000;
    let canvas = Canvas::new(PAGE_W, height);
    let mut l = Layout::new(
        issue,
        fonts,
        texture,
        checked,
        issue.page_palette(page.gradient, page.bright),
        image::shared_palette(page, issue),
        canvas,
    );
    l.per_image_palettes = palettes == ImagePalettes::PerImage;

    // pulky[0] = pocatek, pulky[2k-1] = (stred, vrsek) sloupce k, pulky[2k] = (stred, spodek).
    // Souradnice sloupcu jsou vuci obrazovce v pocatecni poloze, ta je 76 px od kraje stranky.
    let mut pulky: Vec<(i32, i32)> = vec![(START_X, 0)];
    let mut max_y = 0;
    for col in &page.columns {
        let (px, py) = pulky.get(col.parent).copied().unwrap_or((0, 0));
        let mid = px + col.dx;
        let top = (py + col.dy).max(0);
        pulky.push((mid, top));
        let bottom = l.column(col, mid, top);
        pulky.push((mid, bottom));
        max_y = max_y.max(bottom);
    }
    // stranka ma presne tolik radku, kolik rika hlavicka (original pro ni tolik pameti alokuje
    // a scroll konci tam); co pretece (napr. zdvojeny obrazek dole na `games` v c. 3), neni videt
    let used_h = if page.rows > 0 { page.rows * 16 } else { max_y }.max(SCREEN_H).min(height);
    Rendered {
        width: PAGE_W,
        height: used_h,
        pixels: l.canvas.into_rows(used_h),
        links: l.links,
        checkboxes: l.checkboxes,
        // obrazky jen v tom, co z nich je videt (stranka konci na `used_h`)
        images: l
            .images
            .into_iter()
            .filter(|r| r.y < used_h)
            .map(|r| ImageRect { h: r.h.min(used_h - r.y), ..r })
            .filter(|r| r.w > 0 && r.h > 0)
            .collect(),
        gradient: page.gradient,
        rows: page.rows,
        texture: page.texture,
        bright: page.bright,
    }
}
