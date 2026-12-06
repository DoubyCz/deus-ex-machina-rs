//! Pareniste v prohlizeci (WASM): tenka vrstva nad spolecnym prohlizecem z jadra
//! (`machina_core::viewer`, stejny kod jako Linuxova aplikace: navigace, prechody stranek,
//! paralaxa, scroll originalu s kolečkem, zvuky, skladani snimku). Snimek se sklada na CPU
//! ve WASM a stranka (`www/deus-ex-machina.js`) ho prenese do platna; zvuky prehrava pres Web Audio.
//!
//! Data cisel jsou komercni: stranka je nacte z cesty, kterou ji da implementator, do WASM se nic
//! nevklada. Systemove soubory Machiny (`data/dm.dm`: pisma, naraz) jsou soucasti programu jako
//! na Linuxu.

use machina_core::par94::Issue;
use machina_core::par94page::{SCREEN_H, SCREEN_W};
use machina_core::viewer::{Button, Sound, Viewer, issue_viewport, start_page};
use wasm_bindgen::prelude::*;

const SYSTEM_DM: &[u8] = include_bytes!("../../../data/dm.dm");
/// Paralaxa pozadi (pozadi jede polovicni rychlosti obsahu), vychozi zapnuto jako na Linuxu.
const PARALLAX: f64 = 0.5;
/// Zub kolecka = 7 radku stranky (jako Linuxova verze).
const WHEEL_STEP: f64 = 112.0;

/// Prohlizec cisla v prohlizeci.
#[wasm_bindgen]
pub struct Web {
    v: Viewer,
    /// Platno: sirka, vyska (pixely).
    size: (u32, u32),
    /// Snimek 0x00RRGGBB (jako Linux) a jeho RGBA kopie pro platno.
    buf: Vec<u32>,
    frame: Vec<u8>,
}

#[wasm_bindgen]
impl Web {
    /// Cislo z bajtu EXE (a `.DAT`, kdyz ho cislo ma); `now` = `performance.now()`.
    #[wasm_bindgen(constructor)]
    pub fn new(exe: Vec<u8>, dat: Option<Vec<u8>>, seed: u32, now: f64) -> Result<Web, String> {
        let mut issue = Issue::parse(exe).ok_or("soubor není EXE diskmagu Deus ex Machina (nenašel jsem v něm tabulku souborů)")?;
        if let Some(d) = dat {
            issue.attach_dat(d);
        }
        if let Some(p) = issue.dat_problem() {
            return Err(p.to_owned());
        }
        // na webu se na nastaveni neptat (bit 1 "neptat se"): volba se nikam neulozi a nezkonfigurovane
        // EXE (bajt nastaveni 0, jak cislo vyslo) by stranku `setup` ukazovalo pri kazde navsteve
        issue.set_settings(issue.settings() | 2);
        let start = start_page(&issue, issue.menu_mode());
        let mut v = Viewer::new(issue, &start, None, SYSTEM_DM, seed, now);
        v.parallax = Some(PARALLAX);
        v.crossfade = true;
        Ok(Self { v, size: (1, 1), buf: Vec::new(), frame: Vec::new() })
    }

    /// Velikost platna v pixelech.
    pub fn resize(&mut self, w: u32, h: u32) {
        self.size = (w.max(1), h.max(1));
        self.v.set_view_height(issue_viewport(self.size.0, self.size.1).1);
    }

    /// Mys v pixelech platna (`None` = mimo).
    pub fn mouse(&mut self, x: Option<f64>, y: Option<f64>) {
        let ((ox, oy, vw, vh), _) = issue_viewport(self.size.0, self.size.1);
        #[allow(clippy::cast_possible_truncation)]
        let m = x.zip(y).map(|(x, y)| {
            let sx = (x - f64::from(ox)) * f64::from(SCREEN_W) / f64::from(vw);
            let sy = (y - f64::from(oy)) * f64::from(SCREEN_H) / f64::from(vh);
            (sx.floor() as i32, sy.floor() as i32)
        });
        self.v.mouse = m;
    }

    /// Kolecko (`line` = po radcich, jinak pixely touchpadu / jemneho kolecka).
    pub fn wheel(&mut self, dy: f64, line: bool) {
        if line {
            self.v.wheel(0.0, dy.signum() * WHEEL_STEP);
        } else {
            let ((_, _, _, vh), _) = issue_viewport(self.size.0, self.size.1);
            self.v.wheel(0.0, dy * 3.0 * f64::from(SCREEN_H) / f64::from(vh.max(1)));
        }
    }

    /// Dotyk prstem (mobil): stranka jde za prstem, `dy` = posun prstu v pixelech platna
    /// (nahoru zaporny), po zvednuti (`end`) dojizdi setrvacnosti jako u touchpadu.
    pub fn touch(&mut self, dy: f64, end: bool) {
        let ((_, _, _, vh), _) = issue_viewport(self.size.0, self.size.1);
        // prst nahoru = stranka dal; 1:1 s prstem (body stranky na pixel platna)
        self.v.touch(0.0, -dy * f64::from(SCREEN_H) / f64::from(vh.max(1)), end);
    }

    /// Sipka nahoru / dolu (`down`), `pressed`.
    pub fn key(&mut self, down: bool, pressed: bool) {
        if down {
            self.v.keys.1 = pressed;
        } else {
            self.v.keys.0 = pressed;
        }
    }

    /// Klik v case `now` (`performance.now()`, musi byt aktualni): 0 = leve, 2 = prave (zpet).
    pub fn click(&mut self, button: u32, now: f64) {
        self.v.click(if button == 2 { Button::Right } else { Button::Left }, now);
    }

    /// Paralaxa pozadi: rychlost pozadi vuci obsahu (0.5 vychozi), 1 nebo zaporne = vypnuto.
    pub fn set_parallax(&mut self, k: f64) {
        self.v.parallax = (k.is_finite() && (0.0..1.0).contains(&k)).then_some(k);
    }

    /// Strankove prolinani (vychozi zapnuto), jinak puvodni stmivani.
    pub fn set_crossfade(&mut self, on: bool) {
        self.v.crossfade = on;
    }

    /// Jmeno aktualni stranky.
    pub fn page_name(&self) -> String {
        self.v.page_name().to_owned()
    }

    /// Hybe se neco? Kdyz ne, stranka nemusi kreslit (setri baterii jako Linuxova verze).
    pub fn active(&self) -> bool {
        self.v.is_active() || self.v.keys != (false, false)
    }

    /// Jeden snimek v case `now` (ms): kroky logiky v taktu originalu a obraz RGBA velikosti
    /// platna. Vraci ukazatel do pameti WASM (`frame_len` bajtu).
    pub fn render(&mut self, now: f64) -> *const u8 {
        let (w, h) = self.size;
        // vyska vyhledu kazdy snimek (po prechodu stranky i po zmene velikosti)
        self.v.set_view_height(issue_viewport(w, h).1);
        self.v.tick(now);
        let n = (w * h) as usize;
        self.buf.resize(n, 0);
        self.v.draw_scaled(&mut self.buf, w as usize, issue_viewport(w, h).0, None);
        self.frame.resize(n * 4, 255);
        for (out, &c) in self.frame.as_chunks_mut::<4>().0.iter_mut().zip(&self.buf) {
            let [b, g, r, _] = c.to_le_bytes();
            out[..3].copy_from_slice(&[r, g, b]);
        }
        self.frame.as_ptr()
    }

    pub fn frame_len(&self) -> usize {
        self.frame.len()
    }

    /// Zvuky k prehrani od posledniho volani: dvojice (cislo zvuku, hlasitost 0..1) za sebou.
    pub fn take_sounds(&mut self) -> Vec<f32> {
        #[allow(clippy::cast_precision_loss)]
        self.v.take_sounds().into_iter().flat_map(|(s, vol)| [sound_id(s) as f32, vol]).collect()
    }

    /// Vzorky zvuku `id` (-1..1, mono); prazdne, kdyz ho cislo nema.
    pub fn sound_data(&self, id: u32) -> Vec<f32> {
        self.sample(id).map(|s| s.data.clone()).unwrap_or_default()
    }

    /// Vzorkovaci frekvence zvuku `id` (Hz).
    pub fn sound_rate(&self, id: u32) -> u32 {
        self.sample(id).map_or(0, |s| s.rate)
    }
}

impl Web {
    fn sample(&self, id: u32) -> Option<&machina_core::sound::Sample> {
        let s = *Sound::ALL.get(id as usize)?;
        self.v.sample(s).map(AsRef::as_ref)
    }
}

/// Cislo zvuku pro stranku (poradi v `Sound::ALL`).
fn sound_id(s: Sound) -> u32 {
    #[allow(clippy::cast_possible_truncation)]
    Sound::ALL.iter().position(|&x| x == s).map_or(0, |i| i as u32)
}
