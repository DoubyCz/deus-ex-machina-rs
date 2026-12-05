//! Predani snimku do okna: GPU (Vulkan, `machina-present`) nebo zalozne CPU (softbuffer).
//! Snimky jdou v rytmu monitoru: dalsi si vyzada az kompozitor (Wayland frame callback).

use std::num::NonZeroU32;
use std::time::Instant;

use machina_core::par94page::{SCREEN_H, SCREEN_W};
use winit::event_loop::ActiveEventLoop;

use crate::app::{App, BenchKind, Screen};
use crate::viewer::GpuFrame;
use crate::dialog::MenuDialog;
use machina_present::{Layer, PageFrame};

/// Ktery kurzor je nahrany na GPU.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CursorKind {
    /// Kurzor cisla 8x16 ze stubu.
    Issue,
    /// Kurzor Machiny v shellu.
    Machina,
}

/// Co je v prekryvu na GPU.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OverlayKey {
    /// Shell (verze jeho obrazovky) a pripadne dialog nad nim.
    Shell(u64, Option<u64>),
    /// Dialog nad strankou cisla.
    Dialog(u64),
}

/// Co je nahrane na GPU (nahrava se jen pri zmene).
#[derive(Default)]
pub(crate) struct GpuState {
    /// Stranka cisla (`Viewer::generation`, jedinecne napric prohlizeci).
    pub(crate) page: Option<u64>,
    pub(crate) overlay: Option<OverlayKey>,
    pub(crate) cursor: Option<CursorKind>,
    /// Druhe pozadi strankoveho prolinani.
    pub(crate) other: Option<u64>,
}

/// Zvetseni maleho snimku `sw` x `sh` do obdelniku okna nejblizsim sousedem (CPU cesta
/// pro shell a dialogy; GPU dela totez v shaderu).
#[allow(clippy::cast_sign_loss)]
pub(crate) fn scale_nearest(frame: &[u32], (sw, sh): (i32, i32), buf: &mut [u32], stride: u32, (ox, oy, vw, vh): (u32, u32, u32, u32)) {
    let xmap: Vec<usize> = (0..vw).map(|x| (x * sw as u32 / vw) as usize).collect();
    for y in 0..vh {
        let src = (y * sh as u32 / vh) as usize * sw as usize;
        let dst = ((oy + y) * stride + ox) as usize;
        for (x, &mx) in xmap.iter().enumerate() {
            buf[dst + x] = frame[src + mx];
        }
    }
}

/// Kurzor Machiny (shell) do snimku `sw` x `sh` v bodu `m`.
#[allow(clippy::cast_sign_loss)]
pub(crate) fn draw_machina_cursor(f: &mut [u32], (sw, sh): (i32, i32), (cw, ch, px): &(i32, i32, Vec<Option<u32>>), (mx, my): (i32, i32)) {
    for yy in 0..*ch {
        for xx in 0..*cw {
            if let Some(c) = px[(yy * cw + xx) as usize] {
                let (x, y) = (mx + xx, my + yy);
                if (0..sw).contains(&x) && (0..sh).contains(&y) {
                    f[(y * sw + x) as usize] = c;
                }
            }
        }
    }
}

/// Dialog nad strankou jako prekryv: dialog neprusvitny, okoli pruhledne (alfa 0).
/// Dialog se nakresli na cerne i na bile pozadi: co se lisi, dialog nekreslil (zadna barva
/// nemuze slouzit jako znacka, dialog muze zapsat cokoli). Jen pri zmene dialogu.
pub(crate) fn dialog_overlay(d: &MenuDialog, w: i32, h: i32, font: &machina_core::fnfont::Font) -> Vec<u32> {
    #[allow(clippy::cast_sign_loss)]
    let n = (w * h) as usize;
    let (mut black, mut white) = (vec![0u32; n], vec![0x00FF_FFFF; n]);
    d.draw(&mut black, w, h, font);
    d.draw(&mut white, w, h, font);
    black.iter().zip(&white).map(|(&b, &wh)| if (b ^ wh) & 0x00FF_FFFF == 0 { b | 0xFF00_0000 } else { 0 }).collect()
}

/// Obdelnik v okne, kam se kresli obrazovka 4:3.
/// Zacerni okraje okna mimo obraz (obraz sam se prepise cely).
pub(crate) fn clear_borders(buf: &mut [u32], w: u32, h: u32, (ox, oy, vw, vh): (u32, u32, u32, u32)) {
    let w = w as usize;
    for y in 0..h as usize {
        let row = &mut buf[y * w..(y + 1) * w];
        if y < oy as usize || y >= (oy + vh) as usize {
            row.fill(0);
        } else {
            row[..ox as usize].fill(0);
            row[(ox + vw) as usize..].fill(0);
        }
    }
}

pub(crate) use machina_core::viewer::{issue_viewport, viewport};

impl App {
    /// Jeden snimek: logika (tick), zvuky narazu a predani obrazu pres GPU nebo CPU.
    pub(crate) fn redraw(&mut self, el: &ActiveEventLoop) {
        let started = Instant::now();
        if self.quit_at.is_some_and(|t| Instant::now() >= t) {
            self.finish_bench();
            el.exit();
            return;
        }
        // --bench-shell / --bench-help: kurzor krouzi (jako pohyb mysi)
        if let Some(b) = self.bench.as_ref().filter(|b| matches!(b.kind, BenchKind::Shell | BenchKind::Help)) {
            let (sw, sh) = self.screen_size();
            let a = b.start.elapsed().as_secs_f64() * 3.0;
            #[allow(clippy::cast_possible_truncation)]
            let m = ((f64::from(sw) * (0.5 + 0.3 * a.cos())) as i32, (f64::from(sh) * (0.5 + 0.3 * a.sin())) as i32);
            self.mouse = Some(m);
            if let Some(v) = &mut self.viewer {
                v.mouse = Some(m);
            }
        }
        // cislo (i s dialogem): snimek rovnou ve velikosti okna, stranka vyplni cele okno;
        // shell: maly snimek a zvetseni
        let direct = matches!(self.screen, Screen::Issue) && self.viewer.is_some();
        if direct && let (Some(w), Some(v)) = (&self.window, &mut self.viewer) {
            let s = w.inner_size();
            v.set_view_height(issue_viewport(s.width, s.height).1);
        }
        self.fit_shell();
        let (sw, sh) = self.screen_size();
        let frame = if direct && self.help.is_some() {
            Vec::new()
        } else if direct {
            if let Some(v) = &mut self.viewer {
                if let Some(b) = self.bench.as_ref().filter(|b| b.kind == BenchKind::Scroll) {
                    // smer se meni kazde 2 s
                    let down = (b.start.elapsed().as_secs() / 2) % 2 == 0;
                    v.keys = (!down, down);
                }
                v.set_audio_latency(self.audio.latency_ms());
                v.tick(crate::viewer::now_ms());
            }
            self.play_viewer_sounds();
            Vec::new()
        } else if self.gpu.is_some() {
            // shell a dialog sklada GPU z prekryvu, CPU snimek neni potreba
            Vec::new()
        } else {
            self.frame()
        };
        if self.gpu.is_some() {
            self.present_gpu();
            self.stats.presented(started);
            self.request_next_frame();
            return;
        }
        let screen_vp = self.window.as_ref().map(|w| self.screen_viewport(w.inner_size().width, w.inner_size().height));
        if let (Some(w), Some(surface), Some(screen_vp)) = (&self.window, &mut self.surface, screen_vp) {
            let s = w.inner_size();
            let (Some(nw), Some(nh)) = (NonZeroU32::new(s.width), NonZeroU32::new(s.height)) else { return };
            if self.surface_size != (s.width, s.height) {
                surface.resize(nw, nh).expect("resize");
                self.surface_size = (s.width, s.height);
            }
            let mut buf = surface.buffer_mut().expect("buffer");
            if direct {
                if let Some(v) = &self.viewer {
                    let overlay = self.help.as_ref().map(|d| dialog_overlay(d, SCREEN_W, SCREEN_H, &self.help_font));
                    v.draw_scaled(&mut buf, s.width as usize, issue_viewport(s.width, s.height).0, overlay.as_deref());
                }
            } else {
                let (ox, oy, vw, vh) = screen_vp;
                clear_borders(&mut buf, s.width, s.height, (ox, oy, vw, vh));
                scale_nearest(&frame, (sw, sh), &mut buf, s.width, (ox, oy, vw, vh));
            }
            // dalsi snimek az kdyz si ho kompozitor rekne (Wayland frame callback): snimky
            // jdou v rytmu monitoru, ne podle casovace
            w.pre_present_notify();
            buf.present().expect("present");
            self.stats.presented(started);
        }
        self.request_next_frame();
    }

    /// Kam se v okne kresli obrazovka: cislo pres `issue_viewport` (stranka vyplni okno), shell
    /// pres cele okno (jeho velikost se oknu prizpusobi, `Shell::fit_window`).
    pub(crate) fn screen_viewport(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        match self.screen {
            Screen::Issue if self.viewer.is_some() => issue_viewport(w, h).0,
            Screen::Shell => (0, 0, w.max(1), h.max(1)),
            Screen::Issue => viewport(w, h),
        }
    }

    /// Shell podle velikosti okna: pri zmene nove rozlozeni (a MiniHelp znovu na stred).
    pub(crate) fn fit_shell(&mut self) {
        let Some(w) = &self.window else { return };
        let s = w.inner_size();
        if self.shell.fit_window(s.width, s.height) {
            self.relayout();
            if matches!(self.screen, Screen::Shell)
                && let Some(d) = &self.help
            {
                let (sw, sh) = self.shell.size();
                let sel = d.selected;
                let mut nd = MenuDialog::help(&self.help_font, sw, sh, self.help_presel, self.effects_on());
                nd.selected = sel;
                self.help = Some(nd);
            }
        }
    }

    /// Dalsi snimek jen kdyz se v cisle neco hybe (scroll, setrvacnost, odraz, stmivani);
    /// jinak se nekresli a ceka na udalost (`App::window_event` si o snimek rekne sama).
    /// Shell a dialogy se meni jen udalostmi.
    pub(crate) fn request_next_frame(&self) {
        let bench = self.bench.as_ref().map(|b| b.kind);
        let moving = matches!(bench, Some(BenchKind::Shell | BenchKind::Help))
            || matches!(self.screen, Screen::Issue)
                && self.help.is_none()
                && (self.viewer.as_ref().is_some_and(crate::viewer::Viewer::is_active) || bench == Some(BenchKind::Scroll));
        if moving && let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Snimek pres GPU. Kazda textura se nahrava jen pri zmene ([`GpuState`]): stranka cisla
    /// pri otevreni stranky, shell pri zmene jeho obrazovky, dialog pri zmene vyberu, druhe
    /// pozadi pri strankovem prolinani. Kazdy snimek jde na grafiku jen 112 bajtu parametru
    /// (scroll, kurzor, jas, prolinani).
    pub(crate) fn present_gpu(&mut self) {
        let Some(vp) = self.window.as_ref().map(|w| self.screen_viewport(w.inner_size().width, w.inner_size().height)) else { return };
        let (Some(w), Some(gpu)) = (&self.window, &mut self.gpu) else { return };
        let s = w.inner_size();
        gpu.resize(s.width, s.height);
        let st = &mut self.gpu_state;
        let (layer, frame) = match (&self.screen, &self.viewer) {
            (Screen::Issue, Some(v)) => {
                if st.page != Some(v.generation) {
                    let (px, pw, ph, tex, pal) = v.gpu_page();
                    gpu.set_page(px, pw, ph);
                    gpu.set_background(tex, pal);
                    st.page = Some(v.generation);
                    // kazde cislo ma svuj kurzor: s novou strankou nahrat znovu (128 pixelu)
                    st.cursor = None;
                }
                if st.cursor != Some(CursorKind::Issue)
                    && let Some(c) = v.cursor_pixels()
                {
                    gpu.set_cursor(&c, 8, 16);
                    st.cursor = Some(CursorKind::Issue);
                }
                if let Some((key, tex, pal)) = v.sweep_layer()
                    && st.other != Some(key)
                {
                    gpu.set_other_background(tex, pal);
                    st.other = Some(key);
                }
                match &self.help {
                    None => (Layer::Page, v.gpu_frame((s.width, s.height), vp)),
                    Some(d) => {
                        let key = OverlayKey::Dialog(d.state_key());
                        if st.overlay != Some(key) {
                            gpu.set_overlay(&dialog_overlay(d, SCREEN_W, SCREEN_H, &self.help_font), SCREEN_W as u32, SCREEN_H as u32);
                            st.overlay = Some(key);
                        }
                        (Layer::PageUnderOverlay, v.gpu_frame_still())
                    }
                }
            }
            _ => {
                let key = OverlayKey::Shell(self.shell.generation, self.help.as_ref().map(MenuDialog::state_key));
                if st.overlay != Some(key) {
                    let mut f = self.shell.frame.clone();
                    let (sw, sh) = self.shell.size();
                    if let Some(d) = &self.help {
                        d.draw(&mut f, sw, sh, &self.help_font);
                    }
                    for p in &mut f {
                        *p |= 0xFF00_0000;
                    }
                    #[allow(clippy::cast_sign_loss)]
                    gpu.set_overlay(&f, sw as u32, sh as u32);
                    st.overlay = Some(key);
                }
                if st.cursor != Some(CursorKind::Machina)
                    && let Some((cw, ch, px)) = &self.cursor
                {
                    let px: Vec<u32> = px.iter().map(|c| c.map_or(0, |c| c | 0xFF00_0000)).collect();
                    gpu.set_cursor(&px, *cw as u32, *ch as u32);
                    st.cursor = Some(CursorKind::Machina);
                }
                let (sw, sh) = self.shell.size();
                #[allow(clippy::cast_sign_loss)]
                let frame = PageFrame { screen: (sw as u32, sh as u32), cursor: self.mouse, ..Default::default() };
                (Layer::Overlay, frame)
            }
        };
        w.pre_present_notify();
        gpu.render(vp, layer, &frame);
    }

    #[allow(clippy::cast_sign_loss)]
    pub(crate) fn frame(&mut self) -> Vec<u32> {
        match self.screen {
            Screen::Issue => {
                let v = self.viewer.as_mut().expect("cislo je otevrene");
                let Some(d) = &self.help else {
                    v.tick(crate::viewer::now_ms());
                    return v.frame(true);
                };
                // pod dialogem stranka stoji (`SwapMoving`)
                let mut f = v.frame(false);
                d.draw(&mut f, SCREEN_W, SCREEN_H, &self.help_font);
                v.draw_cursor(&mut f);
                f
            }
            Screen::Shell => {
                let mut f = self.shell.frame.clone();
                let (sw, sh) = self.shell.size();
                if let Some(d) = &self.help {
                    d.draw(&mut f, sw, sh, &self.help_font);
                }
                if let (Some(cur), Some(m)) = (&self.cursor, self.mouse) {
                    draw_machina_cursor(&mut f, (sw, sh), cur, m);
                }
                f
            }
        }
    }
}
