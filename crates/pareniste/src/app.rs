//! Stav aplikace: shell Machiny s cisly, otevrene cislo, dialogy, zvuk, okno a vstup.

use std::sync::Arc;
use std::time::{Duration, Instant};

use machina_core::fnfont::Font;
use machina_core::par94page::{SCREEN_H, SCREEN_W};
use machina_core::sound::Sample;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, NamedKey};
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::window::{Fullscreen, Window, WindowId};

use crate::dialog::{HelpKey, MenuDialog};
use crate::present::viewport;
use crate::shell::{self, Action, Pic, Project, Shell};
use crate::viewer::{Button, start_page, Viewer};
use crate::{audio, framestats, IssueEntry};

pub(crate) enum Screen {
    Shell,
    Issue,
}

pub(crate) struct Sounds {
    pub(crate) ting: Option<Arc<Sample>>,
    pub(crate) dvere: Option<Arc<Sample>>,
    pub(crate) goodbye: Option<Arc<Sample>>,
    pub(crate) ne: Option<Arc<Sample>>,
}

/// Co meri `--bench-*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BenchKind {
    /// `--bench-scroll N`: automaticky scroll dlouhe stranky.
    Scroll,
    /// `--bench-idle N`: stranka stoji, meri se zbytecne kresleni.
    Idle,
    /// `--bench-shell N`: kurzor krouzi po shellu.
    Shell,
    /// `--bench-help N`: kurzor krouzi nad MiniHelpem otevrenym nad strankou.
    Help,
}

/// Mereni z prikazove radky.
pub(crate) struct Bench {
    pub(crate) start: Instant,
    pub(crate) kind: BenchKind,
    pub(crate) cpu_ms: f64,
}

pub(crate) struct App {
    /// `--bench-scroll N` / `--bench-idle N`: mereni, pak konec.
    pub(crate) bench: Option<Bench>,
    /// Mereni casovani snimku (`PARENISTE_FRAMESTATS=1`).
    pub(crate) stats: framestats::FrameStats,
    pub(crate) issues: Vec<IssueEntry>,
    pub(crate) projects: Vec<Project>,
    pub(crate) force_mode: Option<bool>,
    pub(crate) shell: Shell,
    pub(crate) label_font: Font,
    pub(crate) caption_font: Font,
    pub(crate) top_thumbs: [Option<Pic>; 5],
    pub(crate) system: (String, String),
    pub(crate) cursor: Option<(i32, i32, Vec<Option<u32>>)>,
    pub(crate) screen: Screen,
    pub(crate) viewer: Option<Viewer>,
    pub(crate) current: Option<usize>,
    pub(crate) mouse: Option<(i32, i32)>,
    pub(crate) audio: audio::Audio,
    pub(crate) sounds: Sounds,
    pub(crate) quit_at: Option<Instant>,
    /// Velikost plochy softbufferu (meni se jen pri zmene okna).
    pub(crate) surface_size: (u32, u32),
    /// Otevreny MiniHelp (F1 / tlacitko help) a font dialogu `!14.FN`.
    pub(crate) help: Option<MenuDialog>,
    pub(crate) help_font: Font,
    pub(crate) help_presel: usize,
    pub(crate) window: Option<Arc<Window>>,
    /// GPU prezentace (Vulkan); kdyz neni, kresli CPU do `surface`.
    pub(crate) gpu: Option<machina_present::Presenter>,
    /// Co je nahrane na GPU; nahrava se jen pri zmene (`present::GpuState`).
    pub(crate) gpu_state: crate::present::GpuState,
    pub(crate) surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    /// Stav Alt, Ctrl, Shift (Alt+Enter = cela obrazovka).
    pub(crate) modifiers: winit::keyboard::ModifiersState,
    /// `--fullscreen`: spustit pres celou obrazovku.
    pub(crate) start_fullscreen: bool,
    /// Paralaxni scrolling: pozadi jede `k` krat rychlosti obsahu (vychozi zapnuto, 0,5);
    /// `None` = vypnuto, jako original. Prepina MiniHelp F9 a klavesa P, rychlost `PARENISTE_PARALAXA`.
    pub(crate) parallax: Option<f64>,
    /// Rychlost pozadi pri zapnuti klavesou P.
    pub(crate) parallax_speed: f64,
    /// Strankove prolinani (MiniHelp F9 spolu s paralaxou): pri prechodu stranky pozadi odjede do strany
    /// s rozmazanim a prolne se s novym, obsah se prolne pruhlednosti. Vychozi zapnuto.
    pub(crate) crossfade: bool,
}

impl App {
    pub(crate) fn screen_size(&self) -> (i32, i32) {
        match self.screen {
            Screen::Shell => self.shell.size(),
            Screen::Issue => (SCREEN_W, SCREEN_H),
        }
    }

    pub(crate) fn relayout(&mut self) {
        let fonts = shell::Fonts { label: &self.label_font, caption: &self.caption_font };
        let top = shell::TopLabels {
            system: (self.system.0.as_str(), self.system.1.as_str()),
            thumbs: self.top_thumbs.clone(),
        };
        self.shell.layout(&fonts, &top, &self.projects, self.current);
    }

    pub(crate) fn play(&self, s: &Option<Arc<Sample>>) {
        if let Some(s) = s {
            self.audio.play(s, 0.8);
        }
    }

    /// Klik do cisla: zvuky cisla (napr. "go back" na pravem tlacitku v c. 2) a pripadny
    /// navrat do shellu tam, kde original skoncil.
    pub(crate) fn viewer_click(&mut self, button: MouseButton) {
        let Some(v) = &mut self.viewer else { return };
        let b = match button {
            MouseButton::Right => Button::Right,
            _ => Button::Left,
        };
        v.click(b, crate::viewer::now_ms());
        let back = v.want_shell;
        self.play_viewer_sounds();
        if back {
            self.open_shell();
        }
    }

    /// Zvuky z prohlizece (odkaz, zpet, konec, naraz na kraj) s jejich hlasitosti.
    pub(crate) fn play_viewer_sounds(&mut self) {
        let Some(v) = &mut self.viewer else { return };
        for (sound, volume) in v.take_sounds() {
            if let Some(s) = v.sample(sound) {
                self.audio.play(s, volume);
            }
        }
    }

    /// Otevre cislo `i` od uvodni stranky (nebo od `page`).
    pub(crate) fn open_issue(&mut self, i: usize, page: Option<&str>) {
        let e = &self.issues[i];
        let menu_mode = self.force_mode.unwrap_or_else(|| e.issue.menu_mode());
        let start = page.map_or_else(|| start_page(&e.issue, menu_mode), str::to_owned);
        let mut v = crate::viewer::open(e.issue.clone(), &start, self.force_mode);
        v.parallax = self.parallax;
        v.crossfade = self.crossfade;
        self.viewer = Some(v);
        self.current = Some(i);
        self.screen = Screen::Issue;
    }

    /// Prepocet polohy mysi z okna na logickou obrazovku (shell 640x480, cislo 360x464; u cisla
    /// muze byt kurzor i vedle obrazovky a pod ni, stranka vyplnuje cele okno).
    pub(crate) fn update_mouse(&mut self, event: &WindowEvent) {
        let (WindowEvent::CursorMoved { position: PhysicalPosition { x, y }, .. }, Some(w)) = (event, &self.window) else {
            return;
        };
        let s = w.inner_size();
        let (ox, oy, vw, vh) = self.screen_viewport(s.width, s.height);
        let (sw, sh) = self.screen_size();
        #[allow(clippy::cast_possible_truncation)]
        let m = (
            ((x - f64::from(ox)) * f64::from(sw) / f64::from(vw)) as i32,
            ((y - f64::from(oy)) * f64::from(sh) / f64::from(vh)) as i32,
        );
        self.mouse = Some(m);
        if let Some(v) = &mut self.viewer {
            v.mouse = Some(m);
        }
    }

    /// Setup: stranka `setup` aktualniho (nebo prvniho) cisla (Machina tu mela svou konfiguraci).
    pub(crate) fn open_setup(&mut self) {
        match self.current.or((!self.issues.is_empty()).then_some(0)) {
            Some(i) if self.issues[i].issue.find("setup").is_some() => {
                self.play(&self.sounds.dvere);
                self.open_issue(i, Some("setup"));
            }
            _ => self.play(&self.sounds.ne),
        }
    }

    /// MiniHelp (`Menu_Help`): dialog nad aktualni obrazovkou, zvuk `!ting.iff` (`my_dlgPostInit`).
    pub(crate) fn open_help(&mut self) {
        let (sw, sh) = self.screen_size();
        self.help = Some(MenuDialog::help(&self.help_font, sw, sh, self.help_presel, self.effects_on()));
        self.play(&self.sounds.ting);
    }

    /// Klavesy Machiny (F1..F12, Esc), at z MiniHelpu nebo primo. Polozky, ktere v prohlizeci
    /// nemaji co delat (autori, jazyk, export, editor palety), zahraji "incorrect". F5 byla
    /// v Machine volba rozliseni; tady se rozliseni prizpusobuje oknu, F5 prepina okno a celou
    /// obrazovku.
    pub(crate) fn help_key(&mut self, el: &ActiveEventLoop, k: HelpKey) {
        self.help = None;
        match k {
            HelpKey::F1 => self.open_help(),
            HelpKey::F2 => self.open_setup(),
            HelpKey::F4 | HelpKey::Esc => self.open_shell(),
            // "Nahla smrt": okamzite konec (`kF12`)
            HelpKey::F12 => el.exit(),
            HelpKey::F9 => self.toggle_effects(),
            HelpKey::F5 => self.toggle_fullscreen(),
            _ => self.play(&self.sounds.ne),
        }
        if let Some(v) = &mut self.viewer {
            v.unpause(crate::viewer::now_ms());
        }
    }

    /// Udalosti, kdyz je otevreny MiniHelp (`dlgMenu`). Vraci true, kdyz je dialog spotreboval.
    pub(crate) fn help_event(&mut self, el: &ActiveEventLoop, event: &WindowEvent) -> bool {
        let Some(d) = &mut self.help else { return false };
        match event {
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let chosen = match &event.logical_key {
                    Key::Named(NamedKey::ArrowUp) => {
                        d.up();
                        None
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        d.down();
                        None
                    }
                    Key::Named(NamedKey::Home | NamedKey::PageUp) => {
                        d.home();
                        None
                    }
                    Key::Named(NamedKey::End | NamedKey::PageDown) => {
                        d.end();
                        None
                    }
                    Key::Named(NamedKey::Enter) => {
                        self.help_presel = d.selected;
                        Some(d.key())
                    }
                    // Esc v dialogu jen zavre (b = 0)
                    Key::Named(NamedKey::Escape) => {
                        self.help = None;
                        return true;
                    }
                    other => fkey(other),
                };
                if let Some(k) = chosen {
                    self.help_key(el, k);
                }
                true
            }
            WindowEvent::CursorMoved { .. } => {
                // `vcRepos`: najeti mysi zvyrazni polozku
                if let Some(i) = self.mouse.and_then(|(x, y)| d.item_at(x, y)) {
                    d.selected = i;
                }
                false
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(i) = self.mouse.and_then(|(x, y)| d.item_at(x, y))
                    && i == d.selected
                {
                    self.help_presel = i;
                    let k = d.key();
                    self.help_key(el, k);
                }
                true
            }
            // prave tlacitko dialog zavre
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                self.help = None;
                if let Some(v) = &mut self.viewer {
                    v.unpause(crate::viewer::now_ms());
                }
                true
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => true,
            _ => false,
        }
    }

    /// `ProcOpenM`: menu s tlacitky, zvuk `!ting.iff`.
    /// Nastaveni zmenene na strance `setup` si cislo pamatuje do konce behu.
    pub(crate) fn open_shell(&mut self) {
        if let (Some(i), Some(v)) = (self.current, &self.viewer) {
            self.issues[i].issue.set_settings(v.settings());
        }
        self.play(&self.sounds.ting);
        self.relayout();
        self.screen = Screen::Shell;
    }

    pub(crate) fn shell_click(&mut self, el: &ActiveEventLoop, button: MouseButton) {
        let hit = self.mouse.and_then(|(x, y)| self.shell.hit(x, y));
        match (button, hit) {
            (MouseButton::Left, Some(Action::Project(i))) => {
                // `label_setproj`: zvuk dveri, novy projekt od titulni stranky
                self.play(&self.sounds.dvere);
                self.open_issue(i, None);
            }
            // Setup: stranka `setup` aktualniho cisla (Machina tu mela svou konfiguraci)
            (MouseButton::Left, Some(Action::Setup)) => self.open_setup(),
            (MouseButton::Left, Some(Action::Help)) => self.open_help(),
            (MouseButton::Left, Some(Action::Quit)) => {
                self.play(&self.sounds.goodbye);
                self.quit_at = Some(Instant::now() + Duration::from_millis(1200));
            }
            // dokumentace Machiny (novy format stranek) a DOS shell tu zatim nejsou
            (MouseButton::Left, Some(_)) => self.play(&self.sounds.ne),
            // klik mimo tlacitka, prave tlacitko: zavrit menu (kdyz je kam se vratit)
            _ => {
                if self.viewer.is_some() {
                    self.play(&self.sounds.ting);
                    if let Some(v) = &mut self.viewer {
                        v.resume(crate::viewer::now_ms());
                    }
                    self.screen = Screen::Issue;
                }
            }
        }
        let _ = el;
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        // trida okna (Wayland app_id) `pareniste`: spoustec (`StartupWMClass`) a pravidla
        // oken v Hyprlandu (prime zobrazeni pres celou obrazovku, docs/architektura.md)
        let attrs = Window::default_attributes().with_title("Deus ex Machina").with_inner_size(LogicalSize::new(1024.0, 768.0)).with_name("pareniste", "pareniste");
        let attrs = if self.start_fullscreen { attrs.with_fullscreen(Some(Fullscreen::Borderless(None))) } else { attrs };
        let window = Arc::new(el.create_window(attrs).expect("okno"));
        window.set_cursor_visible(false);
        // GPU (Vulkan), pokud neni vypnuta `PARENISTE_CPU=1`; jinak a pri neuspechu CPU (softbuffer)
        let size = window.inner_size();
        if std::env::var_os("PARENISTE_CPU").is_none() {
            self.gpu = machina_present::Presenter::new(window.clone(), size.width, size.height);
        }
        if self.gpu.is_none() {
            if std::env::var_os("PARENISTE_CPU").is_none() {
                eprintln!("grafika: Vulkan neni k dispozici, kreslim procesorem");
            }
            let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer context");
            self.surface = Some(softbuffer::Surface::new(&ctx, window.clone()).expect("softbuffer surface"));
        }
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // v klidu se nekresli (`App::request_next_frame`): kazda udalost (mys, klavesa, kolecko,
        // zmena okna) si rekne o snimek; kdyz rozhybe scroll nebo stmivani, dalsi snimky
        // si uz vyzada `redraw` sam, dokud se neco hybe
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.audio.wake();
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        if matches!(event, WindowEvent::CursorMoved { .. }) {
            self.update_mouse(&event);
        }
        if self.help_event(el, &event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                // cela obrazovka: F11 nebo Alt+Enter (Machina F11 nepouzivala)
                let enter = matches!(event.logical_key, Key::Named(NamedKey::Enter)) && self.modifiers.alt_key();
                if pressed && !event.repeat && (matches!(event.logical_key, Key::Named(NamedKey::F11)) || enter) {
                    self.toggle_fullscreen();
                    return;
                }
                if pressed && let Some(k) = fkey(&event.logical_key) {
                    // F-klavesy Machiny funguji i bez MiniHelpu
                    self.help_key(el, k);
                    return;
                }
                match (&self.screen, event.logical_key) {
                    // krok zpet (jako prave tlacitko, zvetseny obrazek nejdriv zavre): Esc, Backspace, Alt+sipka vlevo
                    (Screen::Issue, Key::Named(NamedKey::Escape | NamedKey::Backspace)) if pressed && !event.repeat => {
                        self.viewer_click(MouseButton::Right);
                    }
                    (Screen::Issue, Key::Named(NamedKey::ArrowLeft)) if self.modifiers.alt_key() => {
                        if pressed && !event.repeat {
                            self.viewer_click(MouseButton::Right);
                        }
                    }
                    (Screen::Issue, Key::Named(NamedKey::ArrowUp)) => {
                        if let Some(v) = &mut self.viewer {
                            v.keys.0 = pressed;
                        }
                    }
                    (Screen::Issue, Key::Named(NamedKey::ArrowLeft)) => {
                        if let Some(v) = &mut self.viewer {
                            v.keys_x.0 = pressed;
                        }
                    }
                    (Screen::Issue, Key::Named(NamedKey::ArrowRight)) => {
                        if let Some(v) = &mut self.viewer {
                            v.keys_x.1 = pressed;
                        }
                    }
                    (Screen::Issue, Key::Named(NamedKey::ArrowDown)) => {
                        if let Some(v) = &mut self.viewer {
                            v.keys.1 = pressed;
                        }
                    }
                    (Screen::Issue, Key::Character(c)) if pressed && !event.repeat && c.eq_ignore_ascii_case("p") => self.toggle_effects(),
                    (Screen::Shell, Key::Named(NamedKey::Escape | NamedKey::Space)) if pressed => {
                        self.shell_click(el, MouseButton::Right);
                    }
                    _ => {}
                }
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::CursorLeft { .. } => {
                self.mouse = None;
                if let Some(v) = &mut self.viewer {
                    v.mouse = None;
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                if let (Screen::Issue, Some(v)) = (&self.screen, &mut self.viewer) {
                    // zub kolecka = 7 radku stranky (112 bodu, skoro ctvrt obrazovky);
                    // touchpad posila body okna, prepoctou se na body stranky a 3x zrychli
                    let (dx, dy) = match delta {
                        MouseScrollDelta::LineDelta(x, y) => {
                            v.wheel(f64::from(-x) * 112.0, f64::from(-y) * 112.0);
                            return;
                        }
                        MouseScrollDelta::PixelDelta(p) => {
                            let k = self.window.as_ref().map_or(1.0, |w| {
                                let (_, _, _, vh) = viewport(w.inner_size().width, w.inner_size().height);
                                3.0 * f64::from(SCREEN_H) / f64::from(vh.max(1))
                            });
                            (-p.x * k, -p.y * k)
                        }
                    };
                    // touchpad: jen svisle (vodorovny pohyb prstu se ignoruje);
                    // po zvednuti prstu (Wayland axis stop -> Ended) dojizdi setrvacnosti
                    let _ = dx;
                    v.touch(0.0, dy, matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled));
                }
            }
            // poloha mysi se zpracuje vyse (`update_mouse`), at ji vidi i dialog
            WindowEvent::CursorMoved { .. } => {}
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => match self.screen {
                Screen::Shell => self.shell_click(el, button),
                Screen::Issue => {
                    if button == MouseButton::Middle {
                        self.open_shell();
                    } else {
                        self.viewer_click(button);
                    }
                }
            },
            WindowEvent::RedrawRequested => self.redraw(el),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.quit_at.is_some_and(|t| Instant::now() >= t) {
            self.finish_bench();
            el.exit();
            return;
        }
        // dalsi snimek si rika `redraw`, jen kdyz se neco hybe; jinak se ceka na udalost
        // (konec programu je jedina vec, na kterou se ceka s casovacem)
        // zvukovy vystup se po chvili klidu uspi (`Audio::sleep_if_idle`); do te doby casovac
        let wake = [self.quit_at, self.audio.sleep_if_idle()].into_iter().flatten().min();
        el.set_control_flow(match wake {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }
}

impl App {
    /// Cela obrazovka bez ramecku (Wayland: okno pres cely vystup). V Hyprlandu s
    /// `render:direct_scanout` jde snimek rovnou na displej bez kopirovani v kompozitoru.
    pub(crate) fn toggle_fullscreen(&self) {
        if let Some(w) = &self.window {
            w.set_fullscreen(if w.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) });
        }
    }

    /// Paralaxa a animovane prechody (prolinani) zapnute? Prepinaji se spolecne.
    pub(crate) fn effects_on(&self) -> bool {
        self.parallax.is_some() && self.crossfade
    }

    /// Paralaxa a animovane prechody zapnout / vypnout spolecne (MiniHelp F9, klavesa P v cisle).
    pub(crate) fn toggle_effects(&mut self) {
        let on = !self.effects_on();
        self.parallax = on.then_some(self.parallax_speed);
        self.crossfade = on;
        if let Some(v) = &mut self.viewer {
            v.parallax = self.parallax;
            v.crossfade = self.crossfade;
        }
    }

    /// Souhrn mereni pred koncem programu.
    pub(crate) fn finish_bench(&self) {
        if let Some(b) = &self.bench {
            let secs = b.start.elapsed().as_secs_f64();
            let cpu = crate::framestats::process_cpu_ms().map_or(0.0, |c| c - b.cpu_ms);
            #[allow(clippy::cast_precision_loss)]
            let fps = self.stats.total as f64 / secs;
            eprintln!(
                "bench {}: {} snimku za {secs:.1} s ({fps:.1} za s), CPU procesu {cpu:.0} ms ({:.1} %)",
                format!("{:?}", b.kind).to_lowercase(),
                self.stats.total,
                cpu / secs / 10.0
            );
        }
    }
}

/// F-klavesy Machiny (`kF1`..`kF12` v `SUPP.PAS`).
pub(crate) fn fkey(k: &Key) -> Option<HelpKey> {
    match k {
        Key::Named(NamedKey::F1) => Some(HelpKey::F1),
        Key::Named(NamedKey::F2) => Some(HelpKey::F2),
        Key::Named(NamedKey::F3) => Some(HelpKey::F3),
        Key::Named(NamedKey::F4) => Some(HelpKey::F4),
        Key::Named(NamedKey::F5) => Some(HelpKey::F5),
        Key::Named(NamedKey::F6) => Some(HelpKey::F6),
        Key::Named(NamedKey::F7) => Some(HelpKey::F7),
        Key::Named(NamedKey::F9) => Some(HelpKey::F9),
        Key::Named(NamedKey::F12) => Some(HelpKey::F12),
        _ => None,
    }
}
