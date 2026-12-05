//! Zvukove samply: IFF 8SVX (napr. `!naraz.iff` v `dm.dm`).

/// Mono sampl, hodnoty -1.0..1.0.
#[derive(Debug, Clone)]
pub struct Sample {
    pub rate: u32,
    pub data: Vec<f32>,
}

/// IFF 8SVX: `FORM....8SVX`, chunky `VHDR` (frekvence na offsetu 12, u16 BE) a `BODY` (i8).
#[must_use]
pub fn parse_8svx(d: &[u8]) -> Option<Sample> {
    if d.get(..4)? != b"FORM" || d.get(8..12)? != b"8SVX" {
        return None;
    }
    let mut i = 12;
    let mut rate = 8000;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let len = usize::try_from(u32::from_be_bytes(d[i + 4..i + 8].try_into().ok()?)).ok()?;
        let body = d.get(i + 8..(i + 8 + len).min(d.len()))?;
        match id {
            b"VHDR" => rate = u32::from(u16::from_be_bytes(body.get(12..14)?.try_into().ok()?)),
            b"BODY" => {
                let data = body.iter().map(|&b| f32::from(b.cast_signed()) / 128.0).collect();
                return Some(Sample { rate: rate.max(1000), data });
            }
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    None
}

/// WAV (RIFF PCM 8 nebo 16 bit, mono nebo stereo -> mono).
#[must_use]
pub fn parse_wav(d: &[u8]) -> Option<Sample> {
    if d.get(..4)? != b"RIFF" || d.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut rate, mut channels, mut bits) = (0u32, 1usize, 8u16);
    let mut i = 12;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let len = usize::try_from(u32::from_le_bytes(d[i + 4..i + 8].try_into().ok()?)).ok()?;
        let body = d.get(i + 8..(i + 8 + len).min(d.len()))?;
        match id {
            b"fmt " => {
                channels = usize::from(u16::from_le_bytes(body.get(2..4)?.try_into().ok()?)).max(1);
                rate = u32::from_le_bytes(body.get(4..8)?.try_into().ok()?);
                bits = u16::from_le_bytes(body.get(14..16)?.try_into().ok()?);
            }
            b"data" => {
                let frame = channels * usize::from(bits / 8).max(1);
                let data = body
                    .chunks_exact(frame)
                    .map(|f| {
                        if bits == 16 {
                            f32::from(i16::from_le_bytes([f[0], f[1]])) / 32768.0
                        } else {
                            (f32::from(f[0]) - 128.0) / 128.0
                        }
                    })
                    .collect();
                return Some(Sample { rate: rate.max(1000), data });
            }
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    None
}

/// IFF 8SVX nebo WAV podle hlavicky.
#[must_use]
pub fn parse_any(d: &[u8]) -> Option<Sample> {
    parse_8svx(d).or_else(|| parse_wav(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dm::Archive;

    #[test]
    fn naraz() {
        let data = include_bytes!("../../../data/dm.dm");
        let a = Archive::parse(data).unwrap();
        let s = parse_8svx(a.file(data, a.find("!NARAZ.IFF").unwrap())).unwrap();
        assert!(s.rate >= 4000 && !s.data.is_empty());
        let w = parse_any(a.file(data, a.find("!GOODBYE.WAV").unwrap())).unwrap();
        assert_eq!(w.rate, 11025);
        assert!(!w.data.is_empty());
    }
}
