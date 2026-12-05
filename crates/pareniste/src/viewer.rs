//! Prohlizec cisla: logika a kresleni na CPU jsou spolecne s webem v jadre
//! (`machina_core::viewer`); tady je jen napojeni na Linux: cas aplikace, systemovy archiv
//! Machiny a stav snimku pro GPU (`machina-present`).

use std::sync::OnceLock;
use std::time::{Instant, SystemTime};

use machina_core::par94::Issue;
use machina_core::par94page::{Fonts, SCREEN_H, SCREEN_W};
pub use machina_core::viewer::{Button, Viewer, background_rgb, build_with, start_page, textures, title_page};
use machina_present::PageFrame;

use crate::assets::SYSTEM_DM;

/// Cas aplikace v ms od startu (prohlizec dostava cas zvenku).
pub fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Pisma cisla ze systemoveho archivu Machiny.
pub fn load_fonts(issue: &Issue) -> Fonts {
    machina_core::viewer::load_fonts(issue, SYSTEM_DM)
}

/// Novy prohlizec: textura pozadi je pri kazdem spusteni jina (original volal Randomize).
pub fn open(issue: Issue, start: &str, force_mode: Option<bool>) -> Viewer {
    let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
    Viewer::new(issue, start, force_mode, SYSTEM_DM, seed, now_ms())
}

/// Stav snimku pro GPU (`machina-present`), stejne jako `Viewer::draw_scaled` na CPU.
pub trait GpuFrame {
    /// Plynula poloha scrollu, kurzor, jas, prolinani; okno sirky `win_w`, obrazovka v `vp`.
    fn gpu_frame(&self, win: (u32, u32), vp: (u32, u32, u32, u32)) -> PageFrame;
    /// Pod dialogem: stranka stoji v celych bodech, plny jas (jako `frame(false)` na CPU).
    fn gpu_frame_still(&self) -> PageFrame;
}

#[allow(clippy::cast_sign_loss)]
const SCREEN: (u32, u32) = (SCREEN_W as u32, SCREEN_H as u32);

impl GpuFrame for Viewer {
    fn gpu_frame(&self, win: (u32, u32), vp: (u32, u32, u32, u32)) -> PageFrame {
        let scroll = self.smooth_scroll();
        let sweep = self.sweep_frame(win.0, vp);
        let (bx, by) = self.bg_scroll(scroll);
        PageFrame {
            screen: SCREEN,
            scroll,
            bg_scroll: (bx + sweep.map_or(0.0, |s| s.0), by),
            cursor: self.mouse,
            brightness: self.brightness(),
            content_alpha: self.content_alpha(),
            sweep: sweep.map(|s| s.1),
            zoom: self.zoom_frame(win, vp),
        }
    }

    fn gpu_frame_still(&self) -> PageFrame {
        let scroll = self.still_scroll();
        PageFrame { screen: SCREEN, scroll, bg_scroll: self.bg_scroll(scroll), cursor: self.mouse, ..Default::default() }
    }
}
