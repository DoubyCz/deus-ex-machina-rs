//! Zdrojovy text stranky ranych cisel: hlavicka, sloupce a polozky.
//!
//! Prevod sloupcu podle Machiny: `SRC/DMTEXT.PAS` (`TransNewslpHeaders`, `TransOthers`,
//! `TransChgfnts`), umisteni `SRC/DMWRITER.PAS` (`cmdNEWSLP`, pole `pulky`).

use super::SCREEN_W;

#[derive(Debug, Clone)]
pub enum Item {
    Text(Vec<u8>),
    Heading { color: u8, font: HeadFont, text: Vec<u8>, link: Option<String> },
    Image { name: String, half_width: bool, double_height: bool },
    /// `\xC4` vodorovna cara pres celou sirku sloupce na horni hrane radku (bez posunu).
    Rule,
    /// `\xB3` zacatek / konec svislych car po stranach sloupce (ramecek).
    VLine,
    /// `\xFE` zaskrtavatko s popisem (stranka `setup`, ankety).
    Checkbox(Vec<u8>),
    Marble(Vec<u8>),
    TableStart,
}

/// Pismo nadpisu: velke (`|A`), polovicni (`|a`) a Bard (`|a-`, c. 3 a 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadFont {
    Big,
    BigPul,
    Bard,
}

impl HeadFont {
    /// Zvetseni normalniho pisma (velky nadpis = normalni pismo k-krat), Bard ma vlastni pismo.
    #[must_use]
    pub fn scale(self) -> Option<i32> {
        match self {
            Self::Big => Some(8),
            Self::BigPul => Some(4),
            Self::Bard => None,
        }
    }

    /// Pismo a delka predpony podle znaku za `|` / `\x7F`: `X-` Bard, velke pismeno velky, male polovicni.
    fn from_markup(line: &[u8]) -> (Self, usize) {
        if line.get(2) == Some(&b'-') {
            (Self::Bard, 3)
        } else if line[1].is_ascii_uppercase() {
            (Self::Big, 2)
        } else {
            (Self::BigPul, 2)
        }
    }
}

/// Sloupec po prevodu do souradnic Machiny: `parent` je index "pulky"
/// (0 = pocatek, 2k-1 = zacatek sloupce k, 2k = konec sloupce k),
/// `dx`/`dy` posun stredu a vrsku vuci ni, `width` sirka.
#[derive(Debug, Clone)]
pub struct Column {
    pub parent: usize,
    pub dx: i32,
    pub dy: i32,
    pub width: i32,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub struct Page {
    pub rows: i32,
    pub gradient: u8,
    /// Pismeno textury pozadi (c. 3: `a`, `b`, `z`; drivejsi cisla ho nemaji, bere se `a`).
    pub texture: u8,
    /// Zesvetleni prechodu pozadi (c. 3: 12. znak hlavicky, 0-9; drivejsi cisla 0).
    pub bright: u8,
    pub columns: Vec<Column>,
}

/// Trojmistne cislo se znamenkem modulo 1000 (`977` = -23).
pub(super) fn int3(b: &[u8]) -> i32 {
    let n = b.iter().fold(0, |a, &c| a * 10 + i32::from(c.wrapping_sub(b'0') % 10));
    if n >= 500 { n - 1000 } else { n }
}

/// Hlavicka stranky. C. 1, 2: `RRRG` (radky, typ prechodu). C. 3 a dal: 18 znaku jako Machina
/// "verze 43" (`TransPageHeader`: radky, typ prechodu, pismeno textury, visx, visy, taby,
/// priznaky, nuly); typ prechodu je ve 4. znaku ve vsech cislech (menu c. 3: `0967a...` = typ 7).
struct Header {
    rows: i32,
    gradient: u8,
    texture: u8,
    bright: u8,
}

impl Header {
    fn parse(head: &[u8]) -> Self {
        let rows = int3(head.get(..3).unwrap_or(b"030"));
        let gradient = head.get(3).map_or(3, |c| c.wrapping_sub(b'0'));
        if head.len() >= 18 {
            // c. 3 ma stranku o 2 radky kratsi, nez rika hlavicka (zmereno v emulaci: `title` 52 -> 50,
            // `menu` 96 -> 94, `games` 90 -> 88); c. 1 a 2 presne podle hlavicky
            Self { rows: (rows - 2).max(0), gradient, texture: head[4], bright: head[11].wrapping_sub(b'0') % 10 }
        } else {
            Self { rows, gradient, texture: b'a', bright: 0 }
        }
    }
}

/// Radek `^SXXXYYYZZZ` zaklada sloupec.
fn is_column_line(line: &[u8]) -> bool {
    line.len() == 11 && line[0] == b'^'
}

impl Page {
    #[must_use]
    pub fn parse(src: &[u8]) -> Self {
        let mut lines: Vec<&[u8]> = src.split(|&b| b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
        let head = if lines.is_empty() { &b""[..] } else { lines.remove(0) };
        let header = Header::parse(head);

        // sirky sloupcu v poradi v souboru (sir[0] = 0 je cela stranka)
        let mut widths = vec![0];
        widths.extend(lines.iter().filter(|l| is_column_line(l)).map(|l| int3(&l[8..11])));

        // text pred prvnim ^ patri do sloupce, ktery Machina zaklada pro stranky bez sloupcu
        let mut columns = vec![Column { parent: 0, dx: SCREEN_W / 2, dy: 0, width: SCREEN_W * 4 / 5, items: Vec::new() }];
        // tlacitko `\x7F` ma cil odkazu na dalsim radku
        let mut pending_button: Option<(u8, HeadFont, Vec<u8>)> = None;
        for line in lines {
            if let Some((color, font, text)) = pending_button.take() {
                let target = crate::kamenicky::decode(line).trim().to_ascii_lowercase();
                let col = columns.last_mut().expect("sloupec");
                col.items.push(Item::Heading { color, font, text, link: Some(target) });
                continue;
            }
            if is_column_line(line) {
                columns.push(Self::column(line, &widths));
                continue;
            }
            let col = columns.last_mut().expect("sloupec");
            match line.first() {
                Some(b'|') if line.len() >= 2 => {
                    let (font, skip) = HeadFont::from_markup(line);
                    let color = line[1].to_ascii_uppercase().wrapping_sub(b'A');
                    col.items.push(Item::Heading { color, font, text: line[skip..].to_vec(), link: None });
                }
                Some(0x7f) if line.len() >= 2 => {
                    // tlacitko ma velikost podle pismene stejne jako nadpis `|` (TransOthers)
                    let (font, skip) = HeadFont::from_markup(line);
                    pending_button = Some((line[1].to_ascii_uppercase().wrapping_sub(b'A'), font, line[skip..].to_vec()));
                }
                Some(b'~') => col.items.push(Self::image(&line[1..])),
                Some(0xC4 | 0xB3) => {
                    // cary na zacatku radku (napr. "\xB3\xC4" = roh ramecku), zbytek je text radku
                    let n = line.iter().take_while(|&&c| c == 0xC4 || c == 0xB3).count();
                    col.items.extend(line[..n].iter().map(|&c| if c == 0xC4 { Item::Rule } else { Item::VLine }));
                    col.items.push(Item::Text(line[n..].to_vec()));
                }
                Some(0xFE) => col.items.push(Item::Checkbox(line[1..].to_vec())),
                Some(0xA7) => col.items.push(Item::Marble(line[1..].to_vec())),
                Some(0x93) => {
                    col.items.push(Item::TableStart);
                    if line.len() > 1 {
                        col.items.push(Item::Text(line[1..].to_vec()));
                    }
                }
                _ => col.items.push(Item::Text(line.to_vec())),
            }
        }
        if columns[0].items.is_empty() && columns.len() > 1 {
            columns.remove(0);
        }
        Self { rows: header.rows, gradient: header.gradient, texture: header.texture, bright: header.bright, columns }
    }

    /// `^SXXXYYYZZZ` podle `TransNewslpHeaders`: rodic = pulka S, slp = (S+1) div 2,
    /// x' = x + (z - sir[slp]) div 2 (u slp 0 navic x - 76), y' = y*16.
    fn column(line: &[u8], widths: &[i32]) -> Column {
        let s = usize::from(line[1].wrapping_sub(b'0') % 10);
        let slp = s.div_ceil(2);
        let (mut x, y, z) = (int3(&line[2..5]), int3(&line[5..8]), int3(&line[8..11]));
        if slp == 0 {
            x -= 76;
        }
        let parent_w = widths.get(slp).copied().unwrap_or(0);
        Column { parent: s, dx: x + (z - parent_w) / 2, dy: y * 16, width: z, items: Vec::new() }
    }

    /// `~jmeno`: `.` = polovicni meritko (pulka sirky, vyska nezdvojena; c. 3 `~.ukm04.x`
    /// 427x318 -> 213x318), `-` = bez svisleho zdvojeni, jinak zdvojeny.
    fn image(spec: &[u8]) -> Item {
        let half_width = spec.first() == Some(&b'.');
        let no_double = spec.first() == Some(&b'-');
        let name = if half_width || no_double { &spec[1..] } else { spec };
        let name = String::from_utf8_lossy(name).split('(').next().unwrap_or("").trim().to_ascii_lowercase();
        Item::Image { name, half_width, double_height: !no_double && !half_width }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cisla_se_znamenkem() {
        assert_eq!(int3(b"977"), -23);
        assert_eq!(int3(b"969"), -31);
        assert_eq!(int3(b"057"), 57);
    }

    #[test]
    fn sloupce_titulni_stranky() {
        // mainpage z c. 1: titulek + obrazek, "1. cislo" pres monitor, text pod obrazkem
        let src = b"0653\r\n^0095000310\r\n|BX\r\n^2977969184\r\n|B1.\r\n^2057000196\r\nText\r\n";
        let p = Page::parse(src);
        assert_eq!(p.columns.len(), 3);
        // stred prvniho sloupce: 95 - 76 + 310/2 = 174
        assert_eq!(p.columns[0].dx, 174);
        // druhy: -23 + (184 - 310)/2 = -86 vuci konci prvniho
        assert_eq!((p.columns[1].parent, p.columns[1].dx, p.columns[1].dy), (2, -86, -31 * 16));
        // treti: 57 + (196 - 310)/2 = 0 vuci konci prvniho
        assert_eq!((p.columns[2].parent, p.columns[2].dx, p.columns[2].dy), (2, 0, 0));
    }

    #[test]
    fn hlavicka_c3() {
        let p = Page::parse(b"0624b0760006000000\r\n");
        assert_eq!((p.rows, p.gradient, p.texture, p.bright), (60, 4, b'b', 6));
        let p = Page::parse(b"0653\r\n");
        assert_eq!((p.rows, p.gradient, p.texture, p.bright), (65, 3, b'a', 0));
    }
}
