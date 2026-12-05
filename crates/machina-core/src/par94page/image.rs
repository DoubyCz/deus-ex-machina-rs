//! Obrazky na strance a dve chovani originalu, ktera jsou videt a zamerne je opakujeme.

use super::canvas::{rgb, Palette};
use super::layout::Layout;
use super::page::{Item, Page};
use crate::par94::{Image, Issue};

/// Hodnota pixelu obrazku, ktera se nekresli.
const TRANSPARENT: u8 = 0;

/// Spolecny zaklad palety obrazku stranky (dolni indexy). Obrazovka originalu mela jen jednu
/// paletu: kazdy obrazek ma vlastni horni cast (`colors` barev od 256 - colors), pri sestaveni
/// stranky plati paleta prvniho obrazku a dalsi barvy dolu doplni dalsi obrazky.
///
/// Pri posouvani original paletu prepina (c. 4 `0x626e`, volano z `0x88d6` / `0x8959`): kdyz
/// poloha prekroci hranici obrazku (horni okraj - 464 pri jizde dolu, spodni okraj pri jizde
/// nahoru), zapise do DAC horni barvy obrazku, ktery prave vjizdi na obrazovku. Videny obrazek
/// mel tedy vzdy sve barvy; rozbity byl jen predchozi, dokud byl jeste videt. Dnes kreslime
/// v plnych barvach, takze kazdy obrazek ma svou paletu natrvalo ([`Layout::image`]), i kdyz
/// jsou na obrazovce dva. (Starsi mereni "paleta se pri posouvani neprepina" bylo chybne:
/// emulator nesledoval DAC a poloha se mu prepisovala primo, bez prekroceni hranice.)
#[must_use]
pub fn shared_palette(page: &Page, issue: &Issue) -> Option<Palette> {
    let mut pal: Option<Palette> = None;
    // od tohoto indexu nahoru uz barvy patri drivejsimu obrazku
    let mut taken_from = 256usize;
    let images = page.columns.iter().flat_map(|c| &c.items).filter_map(|i| match i {
        Item::Image { name, .. } => Some(name),
        _ => None,
    });
    for name in images {
        let Some(img) = issue.image(name) else { continue };
        let first = 256 - issue.find(name).map_or(0, |e| usize::from(e.colors)).min(256);
        let p = pal.get_or_insert(img.palette);
        for (i, c) in p.iter_mut().enumerate().take(taken_from).skip(first) {
            *c = img.palette[i];
        }
        taken_from = taken_from.min(first);
    }
    pal
}

/// Chovani originalu c. 1-3 (`0x3B3B`, `0x45AF`, `0x7A5C`): obrazek se cte po kusech
/// `(65535 / sirka) & !7` radku a po kazdem kusu se vyska stranky posune jen o cele bloky
/// 16 radku (`(radky*k) >> 4`). Dalsi kus tak prepise konec predchoziho: u polovicniho meritka
/// (`ukm04.x` 427 px: kusy po 152 radcich) chybi v kazdem kusu 8 radku; u zdvojenych obrazku
/// vychazi posun "jen po celych radcich" (`pareni.x` 260 x2 = 520 -> 512).
#[must_use]
pub fn chunk_rows(image_width: i32) -> i32 {
    ((65535 / image_width.max(1)) & !7).max(8)
}

impl Layout<'_> {
    /// Obrazek uprostred `mid` od radku `y`; `half` = polovicni sirka, `double` = svisle 2x.
    /// Vraci radek, kde pokracuje sloupec.
    /// Paleta: spolecny zaklad stranky a nad nim vlastnich `colors` hornich barev obrazku
    /// (to, co original zapise do DAC, kdyz obrazek vjede na obrazovku).
    pub(super) fn image(&mut self, img: &Image, colors: usize, mid: i32, y: i32, half: bool, double: bool) -> i32 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let (iw, ih) = (img.width as i32, img.height as i32);
        let dw = if half { iw / 2 } else { iw };
        let k = if double { 2 } else { 1 };
        // jako `PrintPic` v Machine: levy okraj nejvys na kraj stranky (512 siroke)
        let x = (mid - dw / 2).max(0);
        let chunk = if self.profile.chunked_images { chunk_rows(iw) } else { ih };
        let mut pal = *self.img_pal.as_ref().unwrap_or(&img.palette);
        if self.per_image_palettes {
            let own = 256 - colors.min(256);
            pal[own..].copy_from_slice(&img.palette[own..]);
        }
        let mut page_y = y;
        let mut src = 0;
        let mut bottom = y;
        while src < ih {
            let rows = chunk.min(ih - src);
            bottom = bottom.max(page_y + rows * k);
            for yy in 0..rows * k {
                for xx in 0..dw {
                    #[allow(clippy::cast_sign_loss)]
                    let p = img.pixels[((src + yy / k) * iw + xx * iw / dw) as usize];
                    if p != TRANSPARENT {
                        self.canvas.put(x + xx, page_y + yy, rgb(pal[usize::from(p)]));
                    }
                }
            }
            page_y += rows * k / 16 * 16;
            src += rows;
        }
        self.images.push(super::ImageRect { x, y, w: dw.min(super::PAGE_W - x), h: bottom - y });
        page_y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kusy_jako_original() {
        // zmereno v emulaci c. 3: `ukm04.x` po 64904 B (152 radku), `c_the_du.x` po 61712 B (112)
        assert_eq!(chunk_rows(427), 152);
        assert_eq!(chunk_rows(551), 112);
        assert_eq!(chunk_rows(640), 96);
    }
}
