//! Archiv `.DM` ("Dement's MagZine Format").
//!
//! Prepsano podle `LoadDM` v `SRC/DMFILE.PAS`. Struktura souboru:
//!
//! ```text
//! "Dement's MagZine Format 352 \xFE Root \"jmeno projektu\"\r\n\r\n\0"
//!   (addon: ... AddOn "jmeno" for "root1*root2")
//! u16 firstfileofs   - kde zacinaji data prvniho souboru
//! u16 flags
//! u16 fajlu          - pocet souboru
//! u8 + bajty popisek - Pascal string, max 5 znaku
//! seznam souboru     - zamaskovany, az do firstfileofs
//! data souboru       - za sebou, bez mezer, v poradi seznamu
//! ```
//!
//! Zamaskovani seznamu: `out[i] = (in[i] - 39) xor in[i-1]`, prvni bajt
//! je jen "seminko". Kazda polozka je Pascal string (jmeno, max 13 znaku)
//! a 3 bajty delky. Pozor, delka je big-endian: Borland Pascal vyhodnotil
//! `getbyte + getbyte shl 8 + getbyte shl 16` zprava doleva.

use std::fmt;

const HEAD_FIRST: &[u8] = b"Dement's MagZine Format ";
const HEAD_BREAK: &[u8] = b" \xFE ";
/// Nejvyssi verze, kterou umi Machina 3.52 (`compatto` v `DATA.INC`).
pub const COMPAT_TO: u16 = 359;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Root,
    /// Addon k projektum, jejichz jmena odpovidaji masce (hvezdickova konvence).
    AddOn { for_projects: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub offset: usize,
    pub len: usize,
}

#[derive(Debug, Clone)]
pub struct Archive {
    pub version: u16,
    pub project: String,
    pub kind: Kind,
    pub flags: u16,
    pub label: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotDm,
    UnsupportedVersion(u16),
    Truncated,
    Corrupt(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDm => write!(f, "neni to DM soubor"),
            Self::UnsupportedVersion(v) => write!(f, "nepodporovana verze DM {v}"),
            Self::Truncated => write!(f, "soubor je useknuty"),
            Self::Corrupt(what) => write!(f, "poskozeny DM: {what}"),
        }
    }
}

impl std::error::Error for Error {}

fn u16_at(d: &[u8], i: usize) -> Result<u16, Error> {
    d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(Error::Truncated)
}

/// Retezce mezi uvozovkami v hlavicce.
fn quoted(head: &[u8]) -> Vec<String> {
    head.split(|&b| b == b'"').skip(1).step_by(2).map(crate::kamenicky::decode).collect()
}

impl Archive {
    /// Precte hlavicku a seznam souboru. Data souboru se nekopiruji,
    /// ziskaji se pres [`Archive::file`] z tehoz bufferu.
    pub fn parse(d: &[u8]) -> Result<Self, Error> {
        if !d.starts_with(HEAD_FIRST) {
            return Err(Error::NotDm);
        }
        let zero = d.iter().take(255).position(|&b| b == 0).ok_or(Error::Corrupt("hlavicka bez nuly"))?;
        let head = &d[..zero];

        let ver_txt = head.get(HEAD_FIRST.len()..HEAD_FIRST.len() + 3).ok_or(Error::Truncated)?;
        let version: u16 = std::str::from_utf8(ver_txt)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or(Error::Corrupt("verze"))?;
        if version > COMPAT_TO {
            return Err(Error::UnsupportedVersion(version));
        }

        let rest = &head[HEAD_FIRST.len() + 3..];
        let rest = rest.strip_prefix(HEAD_BREAK).ok_or(Error::Corrupt("oddelovac"))?;
        let q = quoted(head);
        let (kind, project) = if rest.starts_with(b"Root") {
            let [p] = q.as_slice() else { return Err(Error::Corrupt("uvozovky u Root")) };
            (Kind::Root, p.clone())
        } else if rest.starts_with(b"AddOn") {
            let [p, f] = q.as_slice() else { return Err(Error::Corrupt("uvozovky u AddOn")) };
            (Kind::AddOn { for_projects: f.clone() }, p.clone())
        } else {
            return Err(Error::Corrupt("ani Root ani AddOn"));
        };

        let mut i = zero + 1;
        let first_file = usize::from(u16_at(d, i)?);
        let flags = u16_at(d, i + 2)?;
        let count = usize::from(u16_at(d, i + 4)?);
        i += 6;
        let label_len = usize::from(*d.get(i).ok_or(Error::Truncated)?);
        let label = crate::kamenicky::decode(d.get(i + 1..i + 1 + label_len).ok_or(Error::Truncated)?);
        i += 1 + label_len;
        if count == 0 {
            return Err(Error::Corrupt("zadne soubory"));
        }

        let table = d.get(i..first_file).ok_or(Error::Truncated)?;
        let mut pos = 1;
        let mut next = || -> Result<u8, Error> {
            let cur = *table.get(pos).ok_or(Error::Corrupt("seznam souboru"))?;
            pos += 1;
            Ok(cur.wrapping_sub(39) ^ table[pos - 2])
        };

        let mut entries = Vec::with_capacity(count);
        let mut offset = first_file;
        for _ in 0..count {
            let n = usize::from(next()?);
            let name: Vec<u8> = (0..n).map(|_| next()).collect::<Result<_, _>>()?;
            let (a, b, c) = (next()?, next()?, next()?);
            let len = usize::from(c) | usize::from(b) << 8 | usize::from(a) << 16;
            entries.push(Entry { name: crate::kamenicky::decode(&name), offset, len });
            offset += len;
        }
        if offset > d.len() {
            return Err(Error::Truncated);
        }

        Ok(Self { version, project, kind, flags, label, entries })
    }

    /// Najde soubor podle jmena; Machina jmena porovnava bez ohledu na velikost pismen.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Data souboru z bufferu, ze ktereho byl archiv nacten.
    #[must_use]
    pub fn file<'a>(&self, data: &'a [u8], entry: &Entry) -> &'a [u8] {
        &data[entry.offset..entry.offset + entry.len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM_DM: &[u8] = include_bytes!("../../../data/dm.dm");

    #[test]
    fn systemovy_dm() {
        let a = Archive::parse(SYSTEM_DM).unwrap();
        assert_eq!(a.version, 352);
        assert_eq!(a.kind, Kind::Root);
        assert_eq!(a.project, "DM 3.52");
        assert_eq!(a.label, "doc");
        assert_eq!(a.entries.len(), 122);
        // posledni soubor konci presne na konci archivu
        let last = a.entries.last().unwrap();
        assert_eq!(last.offset + last.len, SYSTEM_DM.len());
    }

    #[test]
    fn obsah_souboru() {
        let a = Archive::parse(SYSTEM_DM).unwrap();
        let png = a.find("!help.png").unwrap();
        assert!(a.file(SYSTEM_DM, png).starts_with(b"\x89PNG"));
        let page = a.file(SYSTEM_DM, a.find("!PROJECT.CZ").unwrap());
        assert!(crate::kamenicky::decode(page).contains("Systém řazení stránek"));
    }

    #[test]
    fn neni_dm() {
        assert_eq!(Archive::parse(b"\x89PNG").unwrap_err(), Error::NotDm);
    }
}
