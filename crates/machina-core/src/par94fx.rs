//! Efekty Rust verze nad obrazem originalu, spolecne pro Linux (CPU i GPU cesta) a web:
//! polohy posunu v pevne radove carce, michani barev, paralaxa a strankove prolinani.
//!
//! Vse celociselne a deterministicke, aby GPU shader (`machina-present/src/shader.wgsl`)
//! a CPU cesty davaly bit po bitu stejny obraz.

use crate::par94tex;

/// Prolinani trva pres zhasnuti stare i rozsviceni nove stranky (2x 180 ms).
pub const SWEEP_MS: f64 = 360.0;
/// Nejdelsi rozmazani pohybu (body).
pub const MAX_BLUR: f64 = 48.0;

/// Poloha posunu v pevne radove carce 1/256 bodu (jak ji dostane shader).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn fixed(v: f64) -> i32 {
    (v * 256.0).floor() as i32
}

/// Bod stranky (nebo pozadi) pro bod obrazovky `si` se zlomkem `rem / den` a polohou posunu `s`
/// (v bodech): `floor(si + rem/den + s)` celociselne v 1/256 bodu, presne jako shader (`point`).
#[must_use]
pub fn fixed_point(si: i64, rem: i64, den: i64, s: f64) -> i32 {
    let s = i64::from(fixed(s));
    #[allow(clippy::cast_possible_truncation)]
    let p = si + (s >> 8) + (rem * 256 + (s & 255) * den) / (den * 256);
    p as i32
}

/// Smichani dvou barev 0x00RRGGBB po kanalech: `w` = vaha druhe 0..=256 (celociselne jako shader).
#[must_use]
pub fn mix(a: u32, b: u32, w: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |acc, &s| acc | ((((a >> s & 0xFF) * (256 - w) + (b >> s & 0xFF) * w) / 256) << s))
}

/// Pozadi v bodu (x, y) s vodorovnym rozmazanim: prumer 8 vzorku pres `blur` bodu (jako shader).
#[must_use]
pub fn bg_blur(tex: &[u8], pal: &[u32; 256], x: i32, y: i32, blur: i32) -> u32 {
    let px = |x: i32| pal[usize::from(par94tex::at(tex, x, y))] & 0x00FF_FFFF;
    if blur <= 0 {
        return px(x);
    }
    let mut sum = [0u32; 3];
    for i in 0..8 {
        let c = px(x + (i * blur) / 8 - blur / 2);
        for (k, s) in [16, 8, 0].iter().enumerate() {
            sum[k] += c >> s & 0xFF;
        }
    }
    ((sum[0] / 8) << 16) | ((sum[1] / 8) << 8) | (sum[2] / 8)
}

/// Poloha textury pozadi pro polohu obsahu `(x, y)`: s paralaxou `k` jede pozadi `k` krat
/// rychlosti obsahu, merene od pocatecni polohy stranky (`x0`, 0), at je po otevreni stranky
/// pozadi stejne jako v originale. `None` = bez paralaxy.
#[must_use]
pub fn parallax_scroll(parallax: Option<f64>, x0: f64, (x, y): (f64, f64)) -> (f64, f64) {
    match parallax {
        None => (x, y),
        Some(k) => (x0 + (x - x0) * k, y * k),
    }
}

/// Strankove prolinani pro jeden snimek: druhe pozadi (stranka, ktera odjizdi nebo prijizdi).
/// Obe pozadi pokryvaji celou obrazovku, posouvaji se do stran a prolinaji se.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SweepFrame {
    /// Poloha druheho pozadi (body stranky).
    pub other_bg_scroll: (f64, f64),
    /// Vaha druheho pozadi v prolnuti 0..=256.
    pub other_weight: i32,
    /// Delka vodorovneho rozmazani pohybu (body), 0 = bez rozmazani.
    pub blur: i32,
}

/// Zvetseny obrazek pro jeden snimek: obdelnik obrazku na strance (`src`, body stranky) se
/// kresli do obdelniku v okne (`dst`, pixely) nejblizsim sousedem, zbytek obrazu je ztmaveny
/// na `dim` 0..=256 (256 = beze zmeny).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoomFrame {
    pub src: (i32, i32, i32, i32),
    pub dst: (i32, i32, i32, i32),
    pub dim: i32,
}

impl ZoomFrame {
    /// Bod stranky pro pixel okna `(x, y)` uvnitr `dst` (celociselne jako shader), jinak `None`.
    #[must_use]
    pub fn source(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let (dx, dy, dw, dh) = self.dst;
        if x < dx || y < dy || x >= dx + dw || y >= dy + dh {
            return None;
        }
        let (sx, sy, sw, sh) = self.src;
        Some((sx + (x - dx) * sw / dw, sy + (y - dy) * sh / dh))
    }
}

/// Strankove prolinani v jednom okamziku.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepAt {
    /// Posun aktualniho pozadi (body).
    pub current_offset: f64,
    /// Posun druheho pozadi (body).
    pub other_offset: f64,
    /// Vaha druheho pozadi v prolnuti 0..=256.
    pub other_weight: i32,
    /// Delka vodorovneho rozmazani (body).
    pub blur: i32,
}

/// Prolinani v case `k` 0..1 od zacatku prechodu: pozadi stare stranky odjizdi (vpred doleva,
/// zpet doprava) a prolina se s pozadim nove stranky, ktere prijizdi z druhe strany. Pohyb se
/// rozjede a zpomali (smoothstep), obe pozadi ujedou `span` bodu (sirka okna), rozmazani =
/// posun za snimek 60 Hz. `before_switch` = aktualni stranka je jeste stara.
#[must_use]
pub fn sweep_at(k: f64, forward: bool, before_switch: bool, span: f64) -> SweepAt {
    let k = k.clamp(0.0, 1.0);
    let p = k * k * (3.0 - 2.0 * k);
    let dir = if forward { 1.0 } else { -1.0 };
    let (old_off, new_off) = (dir * p * span, -dir * (1.0 - p) * span);
    let (current_offset, other_offset, other_w) = if before_switch { (old_off, new_off, p) } else { (new_off, old_off, 1.0 - p) };
    let per_frame = 6.0 * k * (1.0 - k) / (SWEEP_MS / 1000.0 * 60.0) * span;
    #[allow(clippy::cast_possible_truncation)]
    SweepAt { current_offset, other_offset, other_weight: (other_w * 256.0).round() as i32, blur: per_frame.round().min(MAX_BLUR) as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Na zacatku prechodu je obraz jako v klidu, pri prepnuti stranky prolinani navazuje.
    #[test]
    fn prolinani_navazuje() {
        let z = sweep_at(0.0, true, true, 400.0);
        assert_eq!((z.current_offset, z.other_weight, z.blur), (0.0, 0, 0));
        let pred = sweep_at(0.5, true, true, 400.0);
        let po = sweep_at(0.5, true, false, 400.0);
        assert!((pred.current_offset - po.other_offset).abs() < 1e-9, "stare pozadi pokracuje");
        assert!((pred.other_offset - po.current_offset).abs() < 1e-9, "nove pozadi pokracuje");
        assert_eq!(pred.other_weight + po.other_weight, 256);
        let zpet = sweep_at(0.3, false, true, 400.0);
        assert!(zpet.current_offset < 0.0, "zpet odjizdi stare pozadi doprava");
    }

    #[test]
    fn pevna_radova_carka() {
        assert_eq!(fixed_point(10, 0, 3, 0.0), 10);
        assert_eq!(fixed_point(10, 2, 3, 0.5), 11);
        // floor(-1 + 1/3 - 0,25) = floor(-0,92)
        assert_eq!(fixed_point(-1, 1, 3, -0.25), -1);
        assert_eq!(fixed_point(-1, 0, 3, -0.25), -2);
        assert_eq!(mix(0x00FF_0000, 0x0000_00FF, 128), 0x007F_007F);
    }
}
