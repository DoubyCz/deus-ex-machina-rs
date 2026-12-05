//! Plynuly scroll se setrvacnosti a odrazem, prepsany z CiA (`CIA/SCROL.PAS`:
//! `Smoothin`, `Haha`, `TScrolScreen.SyncSpocitej`, `KeyboardRescan`).
//!
//! Original pocita jeden krok za snimek obrazovky (70 Hz). Mysi kolecko tehdy nebylo:
//! stranka jede sama, kdyz je kurzor v hornich / dolnich 15 % obrazovky, tim rychleji,
//! cim bliz okraji. Na kraji stranky se pohyb odrazi a hraje zvuk narazu.

/// Snimkova frekvence, pro kterou jsou konstanty v CiA spocitane.
pub const FREQ: f64 = 70.0;
/// `autoscrolprocent`
const AUTOSCROL_PROCENT: i32 = 15;
/// `autoscrolspeed` (vychozi hodnota v CiA)
const AUTOSCROL_SPEED: i64 = 30;
/// `CitlivostSipek` (vychozi hodnota v CiA)
const CITLIVOST_SIPEK: f64 = 30.0;

#[derive(Debug, Clone, Default)]
pub struct Scroller {
    /// Aktualni pozice (`posNext.Y`).
    pub now: i32,
    /// Cil (`posCil.Y`).
    pub cil: i32,
    speed: i32,
    crash: u32,
}

/// Svisla sila autoscrolu podle pozice mysi 0..range (`Haha(HahaDiv(...))`).
fn haha(mouse: i32, range: i32) -> i64 {
    let range = i64::from(range.max(1));
    let rel = (i64::from(mouse.clamp(0, i32::try_from(range).unwrap_or(1) - 1)) * 65536 / range) & 0xFFFF;
    // HahaDiv vraci word, Haha s nim pocita jako se signed integer
    let i = if rel >= 32768 { rel - 65536 } else { rel };
    let mez = 65536 * i64::from(AUTOSCROL_PROCENT) / 100;
    let i = if (0..mez).contains(&i) {
        mez - i
    } else if (-mez..0).contains(&i) {
        -mez - 1 - i
    } else {
        0
    };
    -i * AUTOSCROL_SPEED * 10 / mez
}

impl Scroller {
    /// Jeden snimek. `mouse_y` = poloha kurzoru na obrazovce (nebo `None`, kdyz je mimo),
    /// `screen_h` = vyska obrazovky, `max` = nejvetsi pozice (vyska stranky - obrazovka),
    /// `up`/`down` = drzene sipky.
    pub fn step(&mut self, mouse_y: Option<i32>, screen_h: i32, max: i32, up: bool, down: bool) {
        let fast = mouse_y.map_or(0, |m| {
            let f = haha(m, screen_h) * i64::from(screen_h) / 70 / (480 * 25 / 70);
            i32::try_from(f).unwrap_or(0)
        });
        let arrow = (CITLIVOST_SIPEK * f64::from(screen_h) / FREQ.sqrt() / 60.0).round();
        #[allow(clippy::cast_possible_truncation)]
        let arrow = arrow as i32;
        if up {
            self.cil -= arrow;
        }
        if down {
            self.cil += arrow;
        }
        self.smoothin(fast, max);
    }

    /// PgUp / PgDn: o 94 % obrazovky.
    pub fn page(&mut self, dir: i32, screen_h: i32) {
        #[allow(clippy::cast_possible_truncation)]
        let d = (f64::from(screen_h) * 0.94).round() as i32;
        self.cil += dir * d;
    }

    pub fn jump(&mut self, to: i32) {
        self.cil = to;
    }

    /// Sila narazu od posledniho zavolani (`GetCrashLevel`), pak se nuluje.
    pub fn take_crash(&mut self) -> u32 {
        std::mem::take(&mut self.crash)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[allow(clippy::cast_possible_truncation)]
    fn smoothin(&mut self, fast: i32, max: i32) {
        let old = self.now;
        self.now += fast;
        self.cil += fast;
        let max = max.max(0);
        let mut setrv = 1.0 - 0.2 * 8.0 / FREQ.sqrt();
        let work = 0.2 * 70.0 / FREQ;
        let spin = if self.cil <= self.now { -1 } else { 1 };
        if (self.speed > 0) ^ (spin > 0) {
            setrv /= 2.0; // brzdi tik-tak perpetuum
        }
        self.speed = (f64::from(self.speed) * setrv + f64::from(spin) * f64::from((self.now - self.cil).abs()).sqrt() * work).round() as i32;
        self.now += self.speed;
        if self.now <= 0 {
            self.now = 0;
        } else if self.now >= max {
            self.now = max;
        } else {
            return;
        }
        // naraz do kraje: odraz poloviční rychlostí
        self.cil = self.now;
        self.speed = -self.speed / 2;
        // `maxW(3, (Xres + Yres) div 200)`; pro 360x464 vyjde 4
        let limit = (360 + 464) / 200;
        if self.speed.abs() < limit {
            self.speed = 0;
        }
        if self.now != old {
            self.crash += self.speed.unsigned_abs() + fast.unsigned_abs();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoscroll_zony() {
        assert!(haha(0, 464) < 0, "nahore jede nahoru");
        assert!(haha(463, 464) > 0, "dole jede dolu");
        assert_eq!(haha(232, 464), 0, "uprostred stoji");
        assert!(haha(0, 464).abs() > haha(50, 464).abs(), "u kraje rychleji");
    }

    #[test]
    fn dojede_a_odrazi_se() {
        let mut s = Scroller::default();
        s.page(1, 464);
        for _ in 0..200 {
            s.step(None, 464, 1000, false, false);
        }
        // jako v originale: pod ~6 px zbytku se krok zaokrouhli na nulu a zastavi
        assert!((s.now - 436).abs() <= 6, "{}", s.now);
        // narazit dolu
        s.jump(5000);
        let mut crashed = 0;
        for _ in 0..200 {
            s.step(None, 464, 1000, false, false);
            crashed += s.take_crash();
        }
        assert_eq!(s.now, 1000);
        assert!(crashed > 0);
    }
}
