//! Kresleni prohlizece na CPU: logicka obrazovka pro nahledy, snimek primo ve velikosti okna
//! (Linux bez Vulkanu, web) a stav pro GPU kresleni (poloha, jas, prolinani). Plynula poloha
//! scrollu se interpoluje mezi kroky logiky (takt 60,2 Hz jako original).

use crate::par94::{CURSOR_H, CURSOR_W};
use crate::par94fx::{SweepFrame, bg_blur, fixed_point, mix, parallax_scroll, sweep_at};
use crate::par94page::{SCREEN_H, SCREEN_W, START_X};
use crate::par94tex::{self, FREQ};

use super::{FADE_MS, SWEEP_MS, Viewer, pack};

impl Viewer {
    /// Jas 0..=256 (stmivani pri prechodu stranek bez prolinani).
    #[must_use]
    pub fn brightness(&self) -> u32 {
        if let Some(b) = self.fixed_brightness {
            return b;
        }
        // se strankovym prolinanim se nestmiva, obsah se prolne (`content_alpha`)
        if self.crossfade {
            return 256;
        }
        self.fade_level()
    }

    /// Prubeh zhasinani a rozsvecovani 0..=256 (stmivani, nebo pruhlednost obsahu pri prolinani).
    fn fade_level(&self) -> u32 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let f = |e: f64| ((e.max(0.0) * 256.0 / FADE_MS) as u32).min(256);
        if let Some((s, _, _)) = &self.fade_out {
            256 - f(self.now - s)
        } else if let Some(s) = self.fade_in {
            f(self.now - s)
        } else {
            256
        }
    }

    /// Pruhlednost obsahu stranky 0..=256: se strankovym prolinanim obsah mizi a objevuje se.
    #[must_use]
    pub fn content_alpha(&self) -> u32 {
        if let Some((_, a)) = self.fixed_sweep {
            return a;
        }
        if self.crossfade { self.fade_level() } else { 256 }
    }

    /// Strankove prolinani v tomto okamziku pro okno sirky `win_w` (obrazovka v obdelniku `vp`):
    /// posun aktualniho pozadi (body) a druhe pozadi s vahou a rozmazanim. Pohyb se rozjede
    /// a zpomali (smoothstep), obe pozadi ujedou sirku okna, rozmazani = posun za snimek.
    #[must_use]
    pub fn sweep_frame(&self, win_w: u32, (_, _, vw, _): (u32, u32, u32, u32)) -> Option<(f64, SweepFrame)> {
        let t = self.sweep.as_ref()?;
        let k = self.fixed_sweep.map_or((self.now - t.start) / SWEEP_MS, |(k, _)| k);
        let span = f64::from(win_w) * f64::from(SCREEN_W) / f64::from(vw.max(1));
        // pred prepnutim je aktualni stara stranka, po nem nova
        let at = sweep_at(k, t.forward, self.fade_out.is_some(), span);
        Some((
            at.current_offset,
            SweepFrame { other_bg_scroll: (t.other_scroll.0 + at.other_offset, t.other_scroll.1), other_weight: at.other_weight, blur: at.blur },
        ))
    }

    /// Druhe pozadi pro GPU: (klic zmeny, textura, paleta), kdyz bezi prolinani.
    #[must_use]
    pub fn sweep_layer(&self) -> Option<(u64, &[u8], &[u32; 256])> {
        self.sweep.as_ref().map(|t| (t.key, self.texture.get(t.other_tex), &t.other_bg))
    }

    /// Logicka obrazovka 360x464 (mode X jako original), vyrez ze stranky 512 siroke.
    /// `with_cursor = false` pro nahled do shellu.
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
    #[must_use]
    pub fn frame(&self, with_cursor: bool) -> Vec<u32> {
        let mut out = vec![0u32; (SCREEN_W * SCREEN_H) as usize];
        let (sx, sy) = (self.scroll.x, self.scroll.y);
        for y in 0..SCREEN_H {
            let py = y + sy;
            for x in 0..SCREEN_W {
                let px = x + sx;
                let c = if py < self.page.height && px < self.page.width {
                    self.page.pixels[(py * self.page.width + px) as usize]
                } else {
                    0
                };
                out[(y * SCREEN_W + x) as usize] = if c == 0 {
                    self.bg[usize::from(par94tex::at(self.texture.get(self.page.texture), px, py))]
                } else {
                    c & 0x00FF_FFFF
                };
            }
        }
        if with_cursor {
            self.draw_cursor(&mut out);
        }
        let b = if with_cursor { self.brightness() } else { 256 };
        if b < 256 {
            for p in &mut out {
                let ch = |s: u32| ((*p >> s & 0xFF) * b / 256) << s;
                *p = ch(16) | ch(8) | ch(0);
            }
        }
        out
    }

    /// Poloha textury pozadi pro polohu obsahu `scroll`: bez paralaxy stejna, s paralaxou
    /// jede pozadi `parallax` krat pomaleji (od pocatecni polohy stranky, at se pri otevreni
    /// stranky pozadi nelisi od originalu).
    #[must_use]
    pub fn bg_scroll(&self, scroll: (f64, f64)) -> (f64, f64) {
        parallax_scroll(self.parallax, f64::from(START_X), scroll)
    }

    /// Poloha scrollu v tomto okamziku: mezi poslednimi dvema kroky logiky (takt 60,2 Hz jako
    /// original) se interpoluje, takze na monitoru s jinou frekvenci se stranka hybe plynule.
    #[must_use]
    pub fn smooth_scroll(&self) -> (f64, f64) {
        let t = ((self.now - self.last_step) * FREQ / 1000.0).clamp(0.0, 1.0);
        let (x, y) = self.scroll.display();
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        // nezpracovany pohyb prstu hned (bez cekani na krok logiky), v mezich stranky
        let (tx, ty) = self.scroll.pending_touch();
        let max_y = f64::from((self.page.rows * 16 - self.scroll.view_height() - 1).max(0));
        let max_x = f64::from(par94tex::MAX_X);
        // kratka stranka na vysokem displeji svisle uprostred (`pad_y`)
        ((lerp(self.prev_scroll.0, x) + tx).clamp(0.0, max_x), (lerp(self.prev_scroll.1, y) + ty).clamp(0.0, max_y) - f64::from(self.pad_y()))
    }

    /// Co je prave videt (bez interpolace): poloha, odraz a nezpracovany pohyb prstu. Uklada se
    /// jako vychozi poloha pred krokem logiky, aby se obraz pri kroku necuknul.
    pub(super) fn shown_now(&self) -> (f64, f64) {
        let (x, y) = self.scroll.display();
        let (tx, ty) = self.scroll.pending_touch();
        (x + tx, y + ty)
    }

    /// Snimek primo ve velikosti okna: do `buf` (radek `stride` pixelu = cela sirka okna).
    /// Obrazovka 360x464 lezi v obdelniku `vw` x `vh` od `ox`, `oy` (4:3); stranka a pozadi se
    /// kresli pres celou sirku okna, takze na sirokem monitoru je po stranach dalsi cast stranky
    /// misto cernych pruhu. Bod stranky se pocita z desetinne polohy scrollu (posun po pixelech
    /// okna). `overlay` = dialog nad strankou (360x464, alfa 0 = pruhledne): stranka pak stoji
    /// v celych bodech s plnym jasem a kurzor je nad dialogem (jako `gpu_frame_still`).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
    pub fn draw_scaled(&self, buf: &mut [u32], stride: usize, (ox, oy, vw, vh): (u32, u32, u32, u32), overlay: Option<&[u32]>) {
        let (sx, sy) = if overlay.is_some() { self.still_scroll() } else { self.smooth_scroll() };
        // strankove prolinani (pod dialogem stoji): posun aktualniho pozadi a druhe pozadi
        let sweep = if overlay.is_none() { self.sweep_frame(stride as u32, (ox, oy, vw, vh)) } else { None };
        let (bx, by) = self.bg_scroll((sx, sy));
        let bx = bx + sweep.map_or(0.0, |s| s.0);
        let other = sweep.zip(self.sweep.as_ref()).map(|((_, s), t)| (s, self.texture.get(t.other_tex), &t.other_bg));
        let (obx, oby) = other.map_or((0.0, 0.0), |(s, _, _)| s.other_bg_scroll);
        let alpha = if overlay.is_some() { 256 } else { self.content_alpha() };
        // zvetseny obrazek (pod dialogem ne)
        let zoom = if overlay.is_none() { self.zoom_frame((stride as u32, (buf.len() / stride.max(1)) as u32), (ox, oy, vw, vh)) } else { None };
        let scale = |c: u32, k: u32| [16, 8, 0].iter().fold(0, |a, &s| a | (((c >> s & 0xFF) * k / 256) << s));
        let (vw_i, vh_i) = (i64::from(vw.max(1)), i64::from(vh.max(1)));
        // bod obrazovky a bod stranky pro kazdy sloupec okna; stejne jako shader: cela cast
        // zaokrouhlena dolu v celych cislech (i vlevo od obrazovky), desetinna zvlast
        // (bod obrazovky, bod stranky, bod textury pozadi, bod druheho pozadi)
        let cols: Vec<(i32, i32, i32, i32)> = (0..stride as i64)
            .map(|x| {
                let num = (x - i64::from(ox)) * i64::from(SCREEN_W);
                let (si, rem) = (num.div_euclid(vw_i), num.rem_euclid(vw_i));
                let at = |s: f64| fixed_point(si, rem, vw_i, s);
                (si as i32, at(sx), at(bx), at(obx))
            })
            .collect();
        let tex = self.texture.get(self.page.texture);
        let cursor = self.issue.cursor.as_ref().zip(self.mouse);
        let cursor_pal = self.issue.palette(0);
        let b = if overlay.is_some() { 256 } else { self.brightness() };
        let dim = |c: u32| if b < 256 { [16, 8, 0].iter().fold(0, |a, &s| a | (((c >> s & 0xFF) * b / 256) << s)) } else { c };
        // vsechny radky okna (vysoke okno: vic radku stranky pod obrazovkou 360x464)
        for y in 0..(buf.len() / stride.max(1)) as i64 {
            let num = (y - i64::from(oy)) * i64::from(SCREEN_H);
            let (si_y, rem_y) = (num.div_euclid(vh_i), num.rem_euclid(vh_i));
            let screen_y = si_y as i32;
            let py = fixed_point(si_y, rem_y, vh_i, sy);
            let pby = fixed_point(si_y, rem_y, vh_i, by);
            let poby = fixed_point(si_y, rem_y, vh_i, oby);
            let row = &mut buf[y as usize * stride..][..stride];
            let page_row = (0..self.page.height).contains(&py).then(|| &self.page.pixels[(py * self.page.width) as usize..][..self.page.width as usize]);
            for (xi, (out, &(screen_x, px, pbx, pobx))) in row.iter_mut().zip(&cols).enumerate() {
                let pc = page_row.and_then(|r| r.get(px as usize)).copied().filter(|_| px >= 0).unwrap_or(0);
                // pozadi; pri prolinani obe pozadi (posunuta, rozmazana) prolnuta jako v shaderu
                let back = match other {
                    Some((s, otex, opal)) => mix(bg_blur(tex, &self.bg, pbx, pby, s.blur), bg_blur(otex, opal, pobx, poby, s.blur), s.other_weight as u32),
                    None => self.bg[usize::from(par94tex::at(tex, pbx, pby))] & 0x00FF_FFFF,
                };
                let mut c = if pc == 0 { back } else { mix(back, pc & 0x00FF_FFFF, alpha) };
                if let Some(z) = zoom {
                    c = match z.source(xi as i32, y as i32) {
                        // obrazek: pixel stranky (pruhledne = cerne)
                        Some((zx, zy)) => {
                            let inside = (0..self.page.width).contains(&zx) && (0..self.page.height).contains(&zy);
                            if inside { self.page.pixels[(zy * self.page.width + zx) as usize] & 0x00FF_FFFF } else { 0 }
                        }
                        None => scale(c, z.dim as u32),
                    };
                }
                let cur_px = cursor.and_then(|(cur, (mx, my))| {
                    let (cx, cy) = (screen_x - mx, screen_y - my);
                    ((0..CURSOR_W as i32).contains(&cx) && (0..CURSOR_H as i32).contains(&cy))
                        .then(|| cur[cy as usize * CURSOR_W + cx as usize])
                        .filter(|&v| v != 0)
                        .map(|v| pack(cursor_pal[usize::from(v)]))
                });
                if let Some(o) = overlay {
                    // pod dialogem: stranka (stmivani), dialog, kurzor
                    c = dim(c);
                    if (0..SCREEN_W).contains(&screen_x) && (0..SCREEN_H).contains(&screen_y) {
                        let o = o[(screen_y * SCREEN_W + screen_x) as usize];
                        if o >> 24 != 0 {
                            c = o & 0x00FF_FFFF;
                        }
                    }
                    *out = cur_px.unwrap_or(c);
                } else {
                    *out = dim(cur_px.unwrap_or(c));
                }
            }
        }
    }

    /// Poloha scrollu v celych bodech (stranka pod dialogem stoji).
    #[must_use]
    pub fn still_scroll(&self) -> (f64, f64) {
        (f64::from(self.scroll.x), f64::from(self.scroll.y - self.pad_y()))
    }

    /// Skok scrollu na `x`, `y` bez animace (testy shody GPU a CPU).
    pub fn jump(&mut self, x: i32, y: i32) {
        self.scroll.x = x;
        self.scroll.y = y;
        self.prev_scroll = self.scroll.display();
    }

    /// Data pro GPU prezentaci: vysazena stranka (0 = pruhledne), textura pozadi a jeji paleta.
    #[must_use]
    pub fn gpu_page(&self) -> (&[u32], u32, u32, &[u8], &[u32; 256]) {
        #[allow(clippy::cast_sign_loss)]
        let (w, h) = (self.page.width as u32, self.page.height as u32);
        (&self.page.pixels, w, h, self.texture.get(self.page.texture), &self.bg)
    }

    /// Kurzor 8x16 jako pixely (0 = pruhledne).
    #[must_use]
    pub fn cursor_pixels(&self) -> Option<[u32; CURSOR_W * CURSOR_H]> {
        let cur = self.issue.cursor.as_ref()?;
        let pal = self.issue.palette(0);
        Some(std::array::from_fn(|i| if cur[i] == 0 { 0 } else { pack(pal[usize::from(cur[i])]) | 0xFF00_0000 }))
    }

    /// Originalni kurzor ze stubu (barvy 13-16 = zluta ve 4 jasech).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
    pub fn draw_cursor(&self, out: &mut [u32]) {
        if let (Some(cur), Some((mx, my))) = (&self.issue.cursor, self.mouse) {
            let pal = self.issue.palette(0);
            for cy in 0..CURSOR_H {
                for cx in 0..CURSOR_W {
                    let v = cur[cy * CURSOR_W + cx];
                    let (x, y) = (mx + cx as i32, my + cy as i32);
                    if v != 0 && (0..SCREEN_W).contains(&x) && (0..SCREEN_H).contains(&y) {
                        out[(y * SCREEN_W + x) as usize] = pack(pal[usize::from(v)]);
                    }
                }
            }
        }
    }
}
