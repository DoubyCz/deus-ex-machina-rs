//! Rana cisla Pareniste (1994, predchudce Machiny, engine verze < 0.31).
//!
//! `PARENIxx.EXE` = MZ prehravac + prilepena data. Popis formatu je v `docs/formaty.md`,
//! sekce "Rane Pareniste 1994". Vse zjisteno z binarky, zdrojaky k teto verzi nejsou.

/// Delka jednoho zaznamu v tabulce souboru.
const RECORD: usize = 29;
/// Prvni radek kurzoru mysi, podle nej se kurzor ve stubu najde.
const CURSOR_SIGNATURE: &[u8] = b"\x0f\x0d\x0d\x00\x00\x00\x00\x00\x0f\x0e\x0e\x0d\x0d\x00";
pub const CURSOR_W: usize = 8;
pub const CURSOR_H: usize = 16;
pub const CHECKBOX_W: usize = 12;
pub const CHECKBOX_H: usize = 16;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    /// 0 = data v .EXE, 1 = v souboru .DAT (c. 3)
    pub file: u8,
    pub offset: usize,
    pub len: usize,
    pub width: u16,
    pub height: u16,
    pub colors: u8,
    pub palette_offset: u16,
}

#[derive(Debug, Clone)]
pub struct Issue {
    data: Vec<u8>,
    base: usize,
    palette_store: Option<usize>,
    pub entries: Vec<Entry>,
    /// Poradi stranek ulozene za tabulkou souboru (pro "dalsi stranka").
    pub page_order: Vec<String>,
    /// Kurzor mysi 8x16, indexy do palety, 0 = pruhledne.
    pub cursor: Option<[u8; CURSOR_W * CURSOR_H]>,
    /// Zaskrtavatko 12x16: [zaskrtnute, prazdne], indexy palety.
    pub checkbox: Option<[[u8; CHECKBOX_W * CHECKBOX_H]; 2]>,
    settings: u8,
    /// Stinovani nadpisu `|X`: tabulka pro pismeno X, vzdalenost od okraje 1..8 -> index palety.
    pub heading_tables: Vec<[u8; 8]>,
    /// Barvy textu `` `a ``-`` `d ``, po dvou indexech palety.
    pub text_colors: Vec<[u8; 2]>,
    /// 6 zakladnich barev (6bit RGB); c. 3 ma jinou zelenou a cervenou nez c. 1 a 2.
    pub base_colors: [[u8; 3]; 6],
    /// Obsah `PARENIxx.DAT` (c. 3 tam ma cast obrazku).
    dat: Option<Vec<u8>>,
    /// Zesvetleni prechodu pozadi je `v * (k + bright_base) / 7` (k z hlavicky stranky):
    /// c. 3 ma 7 (`0x5704`), c. 4 ma 5 (`0x5936`). Hleda se v kodu prehravace.
    bright_base: u8,
}

/// Zakladni barvy prehravace c. 1 a 2 (6bit RGB); v datech lezi hned pred tabulkami stinovani.
const DEFAULT_BASE: [[u8; 3]; 6] = [[30, 30, 63], [30, 63, 30], [63, 30, 30], [63, 63, 0], [63, 63, 63], [0, 63, 63]];
/// Tabulka stinovani nadpisu A, ve vsech cislech stejna (podle ni se najdou ostatni).
const TABLE_A: &[u8] = &[0x0E, 0x0F, 0x03, 0x04, 0x04, 0x04, 0x04, 0x04];

/// Obrazek s indexy do palety a vlastni paletou (8bit RGB, 256 polozek).
#[derive(Debug, Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; 256],
}

/// Zaznam tabulky souboru: string[12] jmeno (13 B), cislo souboru (0 = EXE, 1 = .DAT, od c. 3),
/// u32 offset, u32 delka, u16 sirka, u16 vyska, u8 pocet barev, u16 offset palety.
fn valid_record(d: &[u8], p: usize) -> bool {
    let Some(r) = d.get(p..p + RECORD) else { return false };
    let n = usize::from(r[0]);
    (1..=12).contains(&n)
        && r[1..=n].iter().all(|&b| (0x21..0x7f).contains(&b))
        && r[n + 1..13].iter().all(|&b| b == 0)
        && r[13] <= 1
}

fn u16le(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([d[i], d[i + 1]])
}

fn u32le(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

/// 6bit hodnota DAC na 8 bitu. Hodnoty nad 63 prehravac orezaval na 63.
fn dac(v: u8) -> u8 {
    let v = v.min(63);
    (v << 2) | (v >> 4)
}

impl Issue {
    #[must_use]
    pub fn parse(data: Vec<u8>) -> Option<Self> {
        // tabulka: aspon 5 platnych zaznamu za sebou
        let start = (0..data.len().saturating_sub(RECORD * 5))
            .find(|&p| (0..5).all(|k| valid_record(&data, p + k * RECORD)))?;
        let mut entries = Vec::new();
        let mut p = start;
        while valid_record(&data, p) {
            let n = usize::from(data[p]);
            entries.push(Entry {
                name: String::from_utf8_lossy(&data[p + 1..=p + n]).to_ascii_lowercase(),
                file: data[p + 13],
                offset: usize::try_from(u32le(&data, p + 14)).ok()?,
                len: usize::try_from(u32le(&data, p + 18)).ok()?,
                width: u16le(&data, p + 22),
                height: u16le(&data, p + 24),
                colors: data[p + 26],
                palette_offset: u16le(&data, p + 27),
            });
            p += RECORD;
        }
        // data souboru zacinaji hned za obrazem MZ (u c. 2 je za poslednim souborem jeste neco navic,
        // takze pocitat od konce souboru nejde)
        let end = entries.iter().filter(|e| e.file == 0).map(|e| e.offset + e.len).max()?;
        let mz_end = (data.get(..2) == Some(b"MZ")).then(|| {
            let last = usize::from(u16le(&data, 2));
            let pages = usize::from(u16le(&data, 4));
            pages * 512 - if last == 0 { 0 } else { 512 - last }
        });
        let base = mz_end.filter(|b| b + end <= data.len()).or_else(|| data.len().checked_sub(end))?;

        // za tabulkou (po par nulovych bajtech): string[8] jmena stranek, 9 B na polozku.
        // Pevne poradi, kterym jde leve tlacitko na pozadi (index [0x1B3A] ve stubu c. 1).
        let mut page_order = Vec::new();
        let mut q = p;
        while data.get(q) == Some(&0) && q < p + 16 {
            q += 1;
        }
        while let Some(chunk) = data.get(q..q + 9) {
            let n = usize::from(chunk[0]);
            if n == 0 || n > 8 || !chunk[1..=n].iter().all(u8::is_ascii_graphic) {
                break;
            }
            page_order.push(String::from_utf8_lossy(&chunk[1..=n]).to_ascii_lowercase());
            q += 9;
        }

        // za seznamem: zakladni barvy (6x RGB), tabulky stinovani nadpisu po 8 B (vzdalenost od
        // okraje 1..8 -> index palety, pismeno A.. = tabulka 0..) a dvojice barev textu; konci
        // sablonou stavu stranky, ktera zacina nulou. Najde se podle tabulky A, ktera je ve vsech
        // cislech stejna. C. 1: 10 tabulek + 4 barvy textu, c. 2: 14 + 8, c. 3: 22 + 8.
        let mut heading_tables = Vec::new();
        let mut text_colors = Vec::new();
        let mut base_colors = DEFAULT_BASE;
        if let Some(i) = data[q..].windows(TABLE_A.len()).take(512).position(|w| w == TABLE_A) {
            let a = q + i;
            if let Some(b) = data.get(a - 18..a) {
                base_colors = std::array::from_fn(|k| [b[k * 3], b[k * 3 + 1], b[k * 3 + 2]]);
            }
            let mut groups: Vec<[u8; 8]> = Vec::new();
            let mut t = a;
            while let Some(g) = data.get(t..t + 8).and_then(|s| <[u8; 8]>::try_from(s).ok()) {
                // c. 4 za tabulkami nulu nema, konec se pozna i podle hodnot mimo zakladni paletu
                // (indexy barev 1-40, u c. 3 a 4 navic rezimy FB-FF v prvnim bajtu)
                let plausible = g.iter().skip(1).all(|&v| v <= 40) && (g[0] <= 40 || g[0] >= 0xFB);
                if g[0] == 0 || !plausible || groups.len() >= 32 {
                    break;
                }
                groups.push(g);
                t += 8;
            }
            let text_groups = if groups.len() > 11 { 2 } else { 1 };
            let split = groups.len().saturating_sub(text_groups);
            heading_tables = groups[..split].to_vec();
            text_colors = groups[split..].iter().flat_map(|g| g.chunks(2).map(|c| [c[0], c[1]])).collect();
        }

        // kurzor 8x16: c. 1-3 bajt na pixel; c. 4 dva bajty na pixel (barva, 1 = nepruhledny),
        // stejny obrazek, takze se hleda stejny vzor prolozeny priznaky
        let wide_sig: Vec<u8> = CURSOR_SIGNATURE.iter().flat_map(|&b| [b, u8::from(b != 0)]).collect();
        let (cursor_at, px_size) = match data.windows(CURSOR_SIGNATURE.len()).position(|w| w == CURSOR_SIGNATURE) {
            Some(i) => (Some(i), 1),
            None => (data.windows(wide_sig.len()).position(|w| w == wide_sig.as_slice()), 2),
        };
        let cursor = cursor_at.and_then(|i| data.get(i..i + CURSOR_W * CURSOR_H * px_size)).and_then(|s| {
            let px: Vec<u8> = s.iter().step_by(px_size).copied().collect();
            <[u8; CURSOR_W * CURSOR_H]>::try_from(px).ok()
        });
        // hned za kurzorem: zaskrtavatko 12x16 zaskrtnute (cervena fajfka) a prazdne
        let checkbox = cursor_at.and_then(|i| {
            let a = i + CURSOR_W * CURSOR_H * px_size;
            let on: [u8; CHECKBOX_W * CHECKBOX_H] = data.get(a..a + 192)?.try_into().ok()?;
            let off: [u8; CHECKBOX_W * CHECKBOX_H] = data.get(a + 192..a + 384)?.try_into().ok()?;
            Some([on, off])
        });
        let settings = data.get(0x1A).copied().unwrap_or(0);
        // `mov al,[k]; xor ah,ah; add ax,5; inc ax; inc ax` (c. 3, +7) nebo jen `add ax,5` (c. 4)
        let code = data.get(..base).unwrap_or(&[]);
        let has = |pat: &[u8]| code.windows(pat.len()).any(|w| w == pat);
        let bright_base = if has(&[0x30, 0xE4, 0x05, 0x05, 0x00, 0x40, 0x40]) {
            7
        } else if has(&[0x30, 0xE4, 0x05, 0x05, 0x00, 0x8B, 0xC8]) {
            5
        } else {
            7
        };

        let mut issue = Self {
            data,
            base,
            palette_store: None,
            entries,
            page_order,
            cursor,
            checkbox,
            heading_tables,
            text_colors,
            base_colors,
            settings,
            dat: None,
            bright_base,
        };
        issue.palette_store = issue.find_palette_store();
        Some(issue)
    }

    /// Zasobnik palet obrazku: za paletou kazdeho obrazku je stejny bajt
    /// a vsechny slozky jsou 6bitove. Hleda se jen ve stubu (pred `base`).
    fn find_palette_store(&self) -> Option<usize> {
        let imgs: Vec<&Entry> = self.entries.iter().filter(|e| e.colors > 0).collect();
        let first = imgs.first()?;
        let d = &self.data;
        (0..self.base).find(|&x| {
            let sep = |e: &Entry| d.get(x + usize::from(e.palette_offset) + usize::from(e.colors) * 3).copied();
            let Some(s) = sep(first) else { return false };
            imgs.iter().all(|e| {
                let o = x + usize::from(e.palette_offset);
                sep(e) == Some(s)
                    && d.get(o..o + usize::from(e.colors) * 3).is_some_and(|rgb| rgb.iter().all(|&b| b < 64))
            })
        })
    }

    /// Je ve stubu font 8x16 se stejnymi znaky jako `font`? Stary engine ma vlastni font
    /// (bunky 8x16); FN fonty Machiny jsou jeho prevody. C. 1 ma glyfy posunute o 1 px
    /// doprava (`TLUSTEJ`), c. 2 bez posunu (`TENKEJ`). Overuje se na nekolika znacich.
    #[must_use]
    pub fn uses_font(&self, font: &crate::fnfont::Font) -> bool {
        let stub = &self.data[..self.base.min(self.data.len())];
        (0..2).any(|shift| {
            b"mA8gQ".iter().all(|&c| {
                font.narrow_rows(c).is_some_and(|rows| {
                    let shifted: Vec<u8> = rows.iter().map(|b| b >> shift).collect();
                    stub.windows(shifted.len()).any(|w| w == shifted.as_slice())
                })
            })
        })
    }

    /// Sirky znaku normalniho pisma tak, jak je prehravac pocita pri startu (c. 1 `0x4F1D`,
    /// c. 2-4 napr. `0xA13F`): pro znaky 33-169 z glyfu 8x16 (bajt = radek) v datovem segmentu
    /// `init - 1 - (pocet prazdnych sloupcu zprava)`, mezera pevne, ostatni 0. Adresa pisma,
    /// mezera i `init` se ctou z kodu: c. 1 `mov [x],6; lea si,[0x3E]; ... mov al,9`,
    /// c. 2-4 `lea si,[0x8D0]; ... mov al,5; stosb ... mov al,0Ah`.
    /// FN fonty Machiny maji nektere znaky jinak siroke (mezera, `1`, `4`, `%`, diakritika),
    /// proto se radky lamaly jinde. `heading`: c. 2-4 maji pro velke nadpisy jine pismo
    /// (`lea si,[0x8D0]`, druhe volani) nez pro text (`lea si,[0x30]`, prvni volani); c. 1 jedno.
    /// `None`, kdyz se kod nenajde.
    #[must_use]
    pub fn text_widths(&self, heading: bool) -> Option<[i32; 256]> {
        let hdr = usize::from(u16::from_le_bytes([*self.data.get(8)?, *self.data.get(9)?])) * 16;
        let code = self.data.get(hdr..self.base)?;
        let find = |pat: &[Option<u8>]| {
            code.windows(pat.len()).position(|w| w.iter().zip(pat).all(|(b, p)| p.is_none_or(|p| p == *b)))
        };
        let u16_at = |i: usize| usize::from(u16::from_le_bytes([code[i], code[i + 1]]));
        let (o, x) = (Some, None::<u8>);
        // datovy segment: `mov dx,DS; mov ds,dx; mov [..],es`
        let ds = find(&[o(0xBA), x, x, o(0x8E), o(0xDA), o(0x8C), o(0x06)]).map(|i| u16_at(i + 1))?;
        let (si, space) = if let Some(i) = find(&[o(0xC6), o(0x06), x, x, x, o(0x8D), o(0x36), x, x, o(0x8D), o(0x3E)]) {
            (u16_at(i + 7), code[i + 4])
        } else {
            // `lea si,[text]; lea di,..; call; lea si,[nadpisy]; lea di,..; call; jmp; mov al,mezera; stosb`
            let i = find(&[
                o(0x8D), o(0x36), x, x, o(0x8D), o(0x3E), x, x, o(0xE8), o(0x0D), o(0x00),
                o(0x8D), o(0x36), x, x, o(0x8D), o(0x3E), x, x, o(0xE8), o(0x02), o(0x00), o(0xEB), x, o(0xB0), x, o(0xAA),
            ])?;
            (u16_at(if heading { i + 13 } else { i + 2 }), code[i + 25])
        };
        let init = find(&[o(0xB0), x, o(0xFE), o(0xC8), o(0xD0), o(0xEC)])
            .or_else(|| find(&[o(0xB0), x, o(0x80), o(0xFC), o(0x00)]))
            .map(|i| i32::from(code[i + 1]))?;
        let font = code.get(ds * 16 + si..ds * 16 + si + 137 * 16)?;
        let mut w = [0i32; 256];
        w[32] = i32::from(space);
        for (k, cell) in font.as_chunks::<16>().0.iter().enumerate() {
            let or = cell.iter().fold(0u8, |a, &b| a | b);
            if or != 0 {
                w[33 + k] = init - 1 - i32::try_from(or.trailing_zeros()).unwrap_or(0);
            }
        }
        Some(w)
    }

    /// Verze enginu podle toho, co cislo umi.
    /// Vyznam nastaveni a stranky `setup` se mezi verzemi lisi.
    #[must_use]
    pub fn version(&self) -> u8 {
        // c. 1: 10 tabulek nadpisu a 4 barvy textu, c. 2: 14 a 8, c. 3: 22 a 8;
        // c. 4 ma tabulky jako c. 3, pozna se podle jineho zesvetleni pozadi v kodu (`bright_base`)
        if self.heading_tables.len() > 14 && self.bright_base == 5 {
            4
        } else if self.heading_tables.len() > 14 {
            3
        } else if self.text_colors.len() > 4 {
            2
        } else {
            1
        }
    }

    /// Nastaveni ze stranky `setup`, puvodne ulozene v hlavicce MZ (e_ovno, offset 0x1A),
    /// tady jen v pameti. Bit 1 = neptat se znovu (setup se preskoci).
    /// Bit 0: v c. 1 = rezim menu, v c. 2 = rada stranek (opacne!). C. 2 bit 2 = oprava
    /// trhaneho scrollu do stran.
    #[must_use]
    pub fn settings(&self) -> u8 {
        self.settings
    }

    pub fn set_settings(&mut self, v: u8) {
        self.settings = v;
    }

    /// "System prohlizeni": true = menu (jen odkazy), false = rada stranek.
    #[must_use]
    pub fn menu_mode(&self) -> bool {
        let bit0 = self.settings & 1 != 0;
        match self.version() {
            1 => bit0,
            2 => !bit0,
            // c. 3 "radu stranek" nema, jen menu
            _ => true,
        }
    }

    /// Ma se po startu nejdriv ukazat stranka `setup`?
    #[must_use]
    pub fn ask_setup(&self) -> bool {
        self.settings & 2 == 0 && self.find("setup").is_some()
    }

    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Potrebuje cislo soubor `.DAT` (cast souboru je v nem, c. 3)?
    #[must_use]
    pub fn needs_dat(&self) -> bool {
        self.entries.iter().any(|e| e.file == 1)
    }

    /// Co je spatne s `.DAT` (chybi, nebo je kratsi, nez tabulka souboru v EXE potrebuje),
    /// `None` = v poradku nebo ho cislo nepotrebuje.
    #[must_use]
    pub fn dat_problem(&self) -> Option<&'static str> {
        let need = self.entries.iter().filter(|e| e.file == 1).map(|e| e.offset + e.len).max()?;
        match &self.dat {
            None => Some("číslo potřebuje i soubor .DAT, ten chybí"),
            Some(d) if d.len() < need => Some("soubor .DAT je kratší, než číslo potřebuje (poškozený, nebo z jiného čísla)"),
            Some(_) => None,
        }
    }

    /// Pripoji obsah `PARENIxx.DAT` (c. 3).
    pub fn attach_dat(&mut self, dat: Vec<u8>) {
        self.dat = Some(dat);
    }

    #[must_use]
    pub fn file(&self, e: &Entry) -> &[u8] {
        if e.file == 1 {
            return self.dat.as_deref().and_then(|d| d.get(e.offset..e.offset + e.len)).unwrap_or(&[]);
        }
        &self.data[self.base + e.offset..self.base + e.offset + e.len]
    }

    /// Je to textova stranka (soubor bez pripony)?
    #[must_use]
    pub fn is_page(e: &Entry) -> bool {
        !e.name.contains('.')
    }

    /// Zakladni paleta prehravace pro stranku s danym typem prechodu (0-3).
    /// Prepsano z inicializace na `0x4E9C` a funkce na `0x1FE7` ve stubu c. 1.
    #[must_use]
    pub fn base_palette(gradient: u8) -> [[u8; 3]; 256] {
        Self::palette_with(&DEFAULT_BASE, gradient, 7)
    }

    /// Paleta tohoto cisla (jeho zakladni barvy) pro dany typ prechodu.
    #[must_use]
    pub fn palette(&self, gradient: u8) -> [[u8; 3]; 256] {
        Self::palette_with(&self.base_colors, gradient, 7)
    }

    /// Paleta pro stranku: c. 3 navic prechod zesvetli podle 12. znaku hlavicky `k`
    /// (fce `0x5704` ve stubu c. 3: kazda slozka `v * (k + 7) / 7`, nejvys 63). U c. 1 a 2 je `k` 0.
    #[must_use]
    pub fn page_palette(&self, gradient: u8, bright: u8) -> [[u8; 3]; 256] {
        // c. 1 a 2: k = 0 a zaklad 7 -> beze zmeny; c. 4 s k = 0 prechod naopak ztmavi (5/7)
        Self::palette_with(&self.base_colors, gradient, bright + self.bright_base)
    }

    /// `num` = citatel zesvetleni prechodu (`v * num / 7`, nejvys 63); 7 = beze zmeny.
    fn palette_with(base: &[[u8; 3]; 6], gradient: u8, num: u8) -> [[u8; 3]; 256] {
        // 6 zakladnich barev, kazda ve 4 jasech -> indexy 1..=24
        let mut raw = [[0u8; 3]; 256];
        let mut idx = 1;
        for &c in base {
            for k in 1..=4u16 {
                raw[idx] = c.map(|v| u8::try_from(u16::from(v) * k / 4).unwrap_or(63));
                idx += 1;
            }
        }
        // 16barevny prechod -> indexy 25..=40, 48 bajtu po kanalech (i mod 3 = kanal R, G, B)
        for i in 0..48u16 {
            let lin = i / 3 + 3;
            let v: u16 = match gradient {
                // c. 1 i 2 (fce 0x1FE7 / 0x256C)
                0 => i / 5 + 9,
                1 => u16::from(i % 3 == 0) * 40u16.abs_diff(i) + lin,
                2 => u16::from(i % 3 == 1).wrapping_mul(40u16.wrapping_sub(i)).wrapping_add(lin),
                3 => u16::from(i % 3 == 2) * 40u16.abs_diff(i) + lin,
                // pridano v c. 2 (fce 0x256C, bloky od 0x26E6)
                4 => (((i + 2) % 3) >> 1) * 35u16.abs_diff(i) + (i / 3) * (((i + 1) % 3) >> 1) + 3,
                5 => ((i + 2) % 3) * 30u16.abs_diff(i) + (i / 3) * (((i + 1) % 3) >> 1) + 3,
                6 => ((i + 2) % 3) * 30u16.abs_diff(i) + (i / 3) * ((i % 3) >> 1) + 3,
                7 => ((((i + 2) % 3) * 3) >> 2) * 35u16.abs_diff(i) + (i >> 2) * (i % 3) + 3,
                _ => continue,
            };
            let v = (v & 0xff) * u16::from(num) / 7;
            raw[25 + usize::from(i / 3)][usize::from(i % 3)] = u8::try_from(v.min(63)).unwrap_or(63);
        }
        raw.map(|c| c.map(dac))
    }

    /// Zvuk ze souboru cisla. C. 2: `*.s` = 8 bit bez znamenka, 8000 Hz (prehrava je fce
    /// `0x2BAB` s `push 0x1F40`). Jmeno se hleda bez ohledu na priponu a velikost pismen,
    /// `prefix` staci zacatek jmena (napr. `goback` najde `goback2.s` i `goback.raw`).
    #[must_use]
    pub fn sample(&self, prefix: &str) -> Option<crate::sound::Sample> {
        let e = self.entries.iter().find(|e| {
            e.name.starts_with(prefix) && (e.name.ends_with(".s") || e.name.ends_with(".raw"))
        })?;
        let data = self.file(e).iter().map(|&b| (f32::from(b) - 128.0) / 128.0).collect();
        // c. 3 `*.raw`: tataz nahravka "go back" jako v c. 2, ale s dvojnasobnym poctem vzorku
        // (korelace 0,41 pri pomeru 2:1, 0,09 pri 1:1) -> priblizne 16000 Hz (presne z kodu neovereno)
        let rate = if e.name.ends_with(".raw") { 16000 } else { 8000 };
        Some(crate::sound::Sample { rate, data })
    }

    /// Obrazek `.x`: nekomprimovane pixely, horni cast palety z zasobniku.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<Image> {
        let e = self.find(name)?;
        let (w, h) = (usize::from(e.width), usize::from(e.height));
        let data = self.file(e);
        // c. 1-3 nekomprimovane, c. 4 RLE (`ximg::decode_rle_p4`)
        let pixels = if data.len() >= w * h {
            data[..w * h].to_vec()
        } else {
            crate::ximg::decode_rle_p4(data, w * h)
        };
        let mut palette = self.palette(0);
        if let Some(store) = self.palette_store {
            let n = usize::from(e.colors);
            let o = store + usize::from(e.palette_offset);
            for k in 0..n {
                let rgb = &self.data[o + k * 3..o + k * 3 + 3];
                palette[256 - n + k] = [dac(rgb[0]), dac(rgb[1]), dac(rgb[2])];
            }
        }
        Some(Image { width: w, height: h, pixels, palette })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hodnoty, ktere spocitala puvodni funkce prechodu c. 2 (0x256C) spustena v emulaci
    /// procesoru (Unicorn): 48 bajtu (16 barev x RGB) pro typ 0..7. Typy 0-3 ma stejne i c. 1.
    const ORIGINAL: [[u8; 48]; 8] = [
        [9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 11, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 16, 16, 16, 16, 16, 17, 17, 17, 17, 17, 18, 18, 18],
        [43, 3, 3, 41, 4, 4, 39, 5, 5, 37, 6, 6, 35, 7, 7, 33, 8, 8, 31, 9, 9, 29, 10, 10, 27, 11, 11, 25, 12, 12, 23, 13, 13, 21, 14, 14, 19, 15, 15, 17, 16, 16, 19, 17, 17, 23, 18, 18],
        [3, 42, 3, 4, 40, 4, 5, 38, 5, 6, 36, 6, 7, 34, 7, 8, 32, 8, 9, 30, 9, 10, 28, 10, 11, 26, 11, 12, 24, 12, 13, 22, 13, 14, 20, 14, 15, 18, 15, 16, 16, 16, 17, 14, 17, 18, 12, 18],
        [3, 3, 41, 4, 4, 39, 5, 5, 37, 6, 6, 35, 7, 7, 33, 8, 8, 31, 9, 9, 29, 10, 10, 27, 11, 11, 25, 12, 12, 23, 13, 13, 21, 14, 14, 19, 15, 15, 17, 16, 16, 17, 17, 17, 21, 18, 18, 25],
        [38, 3, 3, 35, 4, 3, 32, 5, 3, 29, 6, 3, 26, 7, 3, 23, 8, 3, 20, 9, 3, 17, 10, 3, 14, 11, 3, 11, 12, 3, 8, 13, 3, 5, 14, 3, 4, 15, 3, 7, 16, 3, 10, 17, 3, 13, 18, 3],
        [63, 3, 31, 57, 4, 28, 51, 5, 25, 45, 6, 22, 39, 7, 19, 33, 8, 16, 27, 9, 13, 21, 10, 10, 15, 11, 7, 9, 12, 4, 3, 13, 5, 9, 14, 8, 15, 15, 11, 21, 16, 14, 27, 17, 17, 33, 18, 20],
        [63, 3, 31, 57, 3, 29, 51, 3, 27, 45, 3, 25, 39, 3, 23, 33, 3, 21, 27, 3, 19, 21, 3, 17, 15, 3, 15, 9, 3, 13, 3, 3, 15, 9, 3, 19, 15, 3, 23, 21, 3, 27, 27, 3, 31, 33, 3, 35],
        [38, 3, 3, 35, 4, 5, 32, 4, 7, 29, 5, 7, 26, 6, 9, 23, 7, 11, 20, 7, 13, 17, 8, 13, 14, 9, 15, 11, 10, 17, 8, 10, 19, 5, 11, 19, 4, 12, 21, 7, 13, 23, 10, 13, 25, 13, 14, 25],
    ];

    /// C. 3: prechod zesvetleny podle hlavicky (paleta z emulace: `uvodnik` typ 4 se
    /// zesvetlenim 6, `menu` typ 7 se zesvetlenim 3).
    #[test]
    fn zesvetleni_c3() {
        let uvodnik: [u8; 48] = [63, 5, 5, 63, 7, 5, 59, 9, 5, 53, 11, 5, 48, 13, 5, 42, 14, 5, 37, 16, 5, 31, 18, 5, 26, 20, 5, 20, 22, 5, 14, 24, 5, 9, 26, 5, 7, 27, 5, 13, 29, 5, 18, 31, 5, 24, 33, 5];
        let menu: [u8; 48] = [54, 4, 4, 50, 5, 7, 45, 5, 10, 41, 7, 10, 37, 8, 12, 32, 10, 15, 28, 10, 18, 24, 11, 18, 20, 12, 21, 15, 14, 24, 11, 14, 27, 7, 15, 27, 5, 17, 30, 10, 18, 32, 14, 18, 35, 18, 20, 35];
        for (typ, bright, expected) in [(4, 6, uvodnik), (7, 3, menu)] {
            let pal = Issue::palette_with(&DEFAULT_BASE, typ, bright + 7);
            for (i, &v) in expected.iter().enumerate() {
                assert_eq!(pal[25 + i / 3][i % 3], dac(v), "typ {typ}, bajt {i}");
            }
        }
    }

    #[test]
    fn prechody_jako_original() {
        for (typ, expected) in ORIGINAL.iter().enumerate() {
            let pal = Issue::base_palette(u8::try_from(typ).unwrap());
            for (i, &v) in expected.iter().enumerate() {
                assert_eq!(pal[25 + i / 3][i % 3], dac(v), "typ {typ}, bajt {i}");
            }
        }
    }
}
