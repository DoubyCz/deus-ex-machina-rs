//! Obrazky `.X` z CiA (`CIA/LDX.PAS`, `LDUTIL.PAS`), napr. kurzor `!MOUSE.X` v `dm.dm`.
//!
//! Hlavicka `u16 sirka, u16 vyska, u8 pocet_barev`, pak `pocet_barev * 3` 6bit RGB pro
//! horni cast palety (indexy `256 - pocet .. 255`), pak RLE:
//! bajt > 2 = pixel; 0 = pruhledny pixel; 1, n, b = n-krat b; 2, n16, b = n16-krat b.

#[derive(Debug, Clone)]
pub struct XImage {
    pub width: usize,
    pub height: usize,
    /// Indexy palety, 0 = pruhledne.
    pub pixels: Vec<u8>,
    /// 8bit RGB pro vsech 256 indexu (nedefinovane cerne).
    pub palette: [[u8; 3]; 256],
}

#[must_use]
pub fn decode(d: &[u8]) -> Option<XImage> {
    let width = usize::from(u16::from_le_bytes([*d.first()?, *d.get(1)?]));
    let height = usize::from(u16::from_le_bytes([*d.get(2)?, *d.get(3)?]));
    let used = usize::from(*d.get(4)?);
    if width == 0 || height == 0 || width >= 2000 || height >= 2000 {
        return None;
    }
    let mut palette = [[0u8; 3]; 256];
    let pal = d.get(5..5 + used * 3)?;
    for k in 0..used {
        let c = &pal[k * 3..k * 3 + 3];
        palette[256 - used + k] = [c[0], c[1], c[2]].map(|v| (v.min(63) << 2) | (v.min(63) >> 4));
    }
    let total = width * height;
    let mut pixels = Vec::with_capacity(total);
    let mut i = 5 + used * 3;
    while pixels.len() < total {
        let b = *d.get(i)?;
        i += 1;
        match b {
            0 => pixels.push(0),
            1 => {
                let (n, v) = (usize::from(*d.get(i)?), *d.get(i + 1)?);
                i += 2;
                pixels.extend(std::iter::repeat_n(v, n));
            }
            2 => {
                let n = usize::from(u16::from_le_bytes([*d.get(i)?, *d.get(i + 1)?]));
                let v = *d.get(i + 2)?;
                i += 3;
                pixels.extend(std::iter::repeat_n(v, n));
            }
            _ => pixels.push(b),
        }
    }
    pixels.truncate(total);
    Some(XImage { width, height, pixels, palette })
}

/// RLE obrazku Pareniste 4 (`*.x` v tabulce souboru, bez hlavicky; rozmery a paleta jsou v tabulce).
/// Jiny nez v Machine: `1, n, b` = (n - 1)x b, `2, n, b` = (n + 255)x b, jinak bajt = pixel
/// (0 = pruhledny). Overeno v emulaci na `landing.x` (titulka c. 4) a na delce dat u vsech 45
/// obrazku. U peti obrazku data dojdou driv (chybi par set pixelu na konci), zbytek je pruhledny.
#[must_use]
pub fn decode_rle_p4(d: &[u8], total: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(total);
    let mut it = d.iter().copied();
    while px.len() < total {
        let Some(b) = it.next() else { break };
        let run = match b {
            1 => it.next().map(|n| usize::from(n).saturating_sub(1)),
            2 => it.next().map(|n| usize::from(n) + 255),
            _ => {
                px.push(b);
                continue;
            }
        };
        let (Some(n), Some(v)) = (run, it.next()) else { break };
        px.extend(std::iter::repeat_n(v, n));
    }
    px.resize(total, 0);
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dm::Archive;

    #[test]
    fn kurzor_machiny() {
        let data = include_bytes!("../../../data/dm.dm");
        let a = Archive::parse(data).unwrap();
        let x = decode(a.file(data, a.find("!MOUSE.X").unwrap())).unwrap();
        assert_eq!((x.width, x.height), (50, 70));
        assert!(x.pixels.iter().any(|&p| p != 0));
    }
}
