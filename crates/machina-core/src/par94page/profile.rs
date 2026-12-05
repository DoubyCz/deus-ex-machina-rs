//! Cim se lisi sazeci stroje jednotlivych cisel (kazde cislo ma vlastni prehravac).
//!
//! Vsechny rozdily ve vykreslovani na jednom miste a pojmenovane; zbytek kodu se pta profilu
//! a neporovnava cisla verzi. Hodnoty jsou overene v emulaci originalu (`tools/par94emu.py`)
//! a v kodu prehravace, adresy jsou u jednotlivych poli.

use crate::par94::Issue;

/// Jak prehravac umisti levy okraj velkeho nadpisu (`|A`, `|a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadingOrigin {
    /// C. 1 (`0x3C3C`): `x = stred - (tw - k + 1)/2 - 3k/2`, pismo v bunce o `2k - 1` dal.
    Issue1,
    /// C. 2-4 (`0x46B0`, `0x7BBE`): `x = stred - tw/2 - k`, pismo v bunce o `k - 1` dal.
    Later,
}

impl HeadingOrigin {
    /// Levy okraj masky nadpisu (pro pero FN fontu) pri sirce `tw` a zvetseni `k`.
    #[must_use]
    pub fn left(self, mid: i32, tw: i32, k: i32) -> i32 {
        match self {
            Self::Issue1 => mid - (tw - k + 1).div_euclid(2) + k / 2 - 1,
            Self::Later => mid - tw / 2 - 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineProfile {
    pub heading_origin: HeadingOrigin,
    /// O kolik bodu doprava jde odstavec do bloku (c. 1 ma glyfy v bunce posunute o bod).
    pub paragraph_shift: i32,
    /// Sila vodorovne cary `\xC4` (c. 3 a dal 2 body, `menu`).
    pub rule_thickness: i32,
    /// `\xB3` prepne barvu car na aktualni barvu textu (c. 3 `[0x395F]`, c. 4 `[0x3CC1]`).
    pub frame_takes_text_color: bool,
    /// Obrazky se ctou po kusech a vyska se posouva po celych blocich 16 radku
    /// (c. 1-3 `0x3B3B`/`0x45AF`/`0x7A5C`, viz [`super::image::chunk_rows`]); c. 4 (RLE) ne.
    pub chunked_images: bool,
}

impl EngineProfile {
    /// Profil pro cislo (verze se pozna z dat a kodu prehravace, viz [`Issue::version`]).
    #[must_use]
    pub fn of(issue: &Issue) -> Self {
        Self::for_version(issue.version())
    }

    #[must_use]
    pub fn for_version(version: u8) -> Self {
        Self {
            heading_origin: if version == 1 { HeadingOrigin::Issue1 } else { HeadingOrigin::Later },
            paragraph_shift: i32::from(version == 1),
            rule_thickness: if version >= 3 { 2 } else { 1 },
            frame_takes_text_color: version >= 3,
            chunked_images: version <= 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Levy okraj nadpisu zmereny v emulaci titulky c. 1 (`PARENISTE` 80, `1.` 158, `cislo` 125).
    #[test]
    fn nadpisy_c1() {
        let o = HeadingOrigin::Issue1;
        assert_eq!(o.left(250, 353, 8), 80);
        assert_eq!(o.left(164, 26, 8), 158);
    }
}
