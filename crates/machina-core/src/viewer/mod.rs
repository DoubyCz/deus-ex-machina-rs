//! Prohlizec ranych cisel Pareniste, spolecny pro Linux i web: navigace (odkazy, historie, rada
//! stranek, setup), prechody stranek (stmivani nebo strankove prolinani), scroll, zvuky jako
//! udalosti a skladani snimku na CPU (`draw.rs`).
//!
//! Bez I/O a bez casovace: cas dostava zvenku v milisekundach (`tick`, `click`, `resume`),
//! systemove soubory Machiny (`dm.dm`) jako bajty. Linuxova aplikace nad nim ma okno, GPU
//! a zvukovy vystup, web platno a Web Audio.

mod draw;

use std::collections::HashMap;
use std::sync::Arc;

use crate::dm::Archive;
use crate::fnfont::Font;
use crate::par94::Issue;
use crate::par94page::{Fonts, ImagePalettes, Page, Rendered, SCREEN_H, SCREEN_W, START_X, render_with};
use crate::par94tex::{CrashSync, FREQ, Held, OldScroll, Textures};
use crate::sound::{Sample, parse_any};

/// Ztmaveni / rozsviceni palety pri prechodu na jinou stranku (ms).
pub const FADE_MS: f64 = 180.0;
/// Strankove prolinani trva pres zhasnuti stare i rozsviceni nove stranky (ms).
pub const SWEEP_MS: f64 = crate::par94fx::SWEEP_MS;

/// Zvetseni obrazku pres celou obrazovku (animace tam i zpet, ms).
pub const ZOOM_MS: f64 = 300.0;

/// Zvetseny obrazek: obdelnik na strance, poloha stranky pri otevreni a prubeh animace.
#[derive(Clone, Copy, Debug)]
struct Zoom {
    rect: crate::par94page::ImageRect,
    scroll: (f64, f64),
    /// Otevirani: (zacatek, 0); zavirani: (zacatek zavirani, prubeh v tu chvili).
    start: f64,
    closing: Option<f64>,
}

/// Tlacitko mysi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// Zvuk k prehrani (samply cisla a naraz Machiny).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Odkaz, dalsi stranka (`ok.s`, c. 3 `yessir.raw`).
    Ok,
    /// Prave tlacitko zpet (`goback`).
    GoBack,
    /// Konec rady, prazdna historie (`tojecel`).
    End,
    /// Potvrzeni nastaveni na strance setup (`samozre`).
    Confirm,
    /// Naraz stranky na horni nebo dolni kraj (`!NARAZ.IFF` z Machiny).
    Crash,
}

impl Sound {
    pub const ALL: [Sound; 5] = [Sound::Ok, Sound::GoBack, Sound::End, Sound::Confirm, Sound::Crash];
}

/// Nova stranka vysazena uz na zacatku prechodu (jeji pozadi pri prolinani prijizdi driv,
/// nez stara stranka zmizi).
struct Next {
    name: String,
    page: Rendered,
    bg: [u32; 256],
    checked: Vec<bool>,
}

/// Strankove prolinani: druhe pozadi (nova stranka pred prepnutim, stara po nem).
struct Transition {
    start: f64,
    /// Vpred: stare pozadi odjizdi doleva, nove prijizdi zprava; zpet naopak.
    forward: bool,
    other_tex: u8,
    other_bg: [u32; 256],
    /// Poloha druheho pozadi (s paralaxou), bez posunu prolinani.
    other_scroll: (f64, f64),
    /// Meni se se zmenou druheho pozadi (GPU ho pak nahraje).
    key: u64,
}

/// Soubor ze systemoveho archivu Machiny `dm.dm`.
#[must_use]
pub fn system_file<'a>(dm: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let a = Archive::parse(dm).ok()?;
    let e = a.find(name)?;
    Some(a.file(dm, e))
}

/// Fonty pro dane cislo z archivu Machiny `dm`. Normalni text: kazde cislo ma ve stubu vlastni
/// font 8x16 (c. 1 tucny = `TLUSTEJ.FN`, c. 2 tenky = `TENKEJ.FN`, overeno emulaci originalu);
/// vybere se ten FN, jehoz znaky ve stubu jsou.
///
/// # Panics
/// Kdyz `dm` neni archiv Machiny s pismy (je soucasti programu, ne vstup uzivatele).
#[must_use]
pub fn load_fonts(issue: &Issue, dm: &[u8]) -> Fonts {
    let f = |n: &str| system_file(dm, n).and_then(Font::parse).unwrap_or_else(|| panic!("{n} chybi v dm.dm"));
    let normal = ["TLUSTEJ.FN", "TENKEJ.FN", "THIN.FN", "STANDARD.FN", "MODERN.FN"]
        .into_iter()
        .map(f)
        .find(|font| issue.uses_font(font))
        .unwrap_or_else(|| f("TLUSTEJ.FN"));
    // sirky znaku jako prehravac (z pisma v programu), jinak by se radky lamaly jinde
    let with = |font: Font, heading: bool| match issue.text_widths(heading) {
        Some(w) => font.with_widths(w),
        None => font,
    };
    Fonts {
        normal: with(normal, false),
        dabl: f("TENKEJH.FN"),
        dabl_bold: f("TENKEJHB.FN"),
        // velke nadpisy: sirky znaku z pisma nadpisu v prehravaci (`heading_advance`)
        big: with(f("BIG_0.FN"), true),
        big_pul: with(f("BIGPUL_0.FN"), true),
        bard: f("BARD_0.FN"),
    }
}

#[must_use]
pub fn pack(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

/// Barvy pozadi: textura ma indexy 25-40, paleta podle typu prechodu stranky.
#[must_use]
pub fn background_rgb(issue: &Issue, page: &Rendered) -> [u32; 256] {
    issue.page_palette(page.gradient, page.bright).map(pack)
}

#[must_use]
pub fn build(issue: &Issue, fonts: &Fonts, name: &str, tex: &Textures, checked: &[bool]) -> Rendered {
    build_with(issue, fonts, name, tex, checked, ImagePalettes::PerImage)
}

#[must_use]
pub fn build_with(issue: &Issue, fonts: &Fonts, name: &str, tex: &Textures, checked: &[bool], palettes: ImagePalettes) -> Rendered {
    let src = issue.find(name).map(|e| issue.file(e).to_vec()).unwrap_or_default();
    let page = Page::parse(&src);
    render_with(&page, issue, fonts, tex.get(page.texture), checked, palettes)
}

/// Textury pozadi podle cisla (c. 3 ma vlastni generatory vybirane pismenem stranky).
#[must_use]
pub fn textures(issue: &Issue, seed: u32) -> Textures {
    if issue.version() >= 3 { Textures::issue3(seed) } else { Textures::classic(seed) }
}

/// Vychozi stav zaskrtavatek na strance `setup`: c. 1 vsechna prazdna (`0x38B0`),
/// c. 2 podle bitu nastaveni (1. = bit 2 scroll, 2. = bit 0 rada, 3. = bit 1 neptat se).
fn initial_checks(issue: &Issue, name: &str) -> Vec<bool> {
    if name != "setup" || issue.version() < 2 {
        return Vec::new();
    }
    let s = issue.settings();
    vec![s & 4 != 0, s & 1 != 0, s & 2 != 0, false]
}

/// Uvodni stranka jako ve stubu (`0x435D`): v rezimu menu `mainmenu`, jinak `mainpage`.
/// Prvni stranka po spusteni cisla, jako v originale (overeno emulaci):
/// c. 1 a 2 nejdriv uvod `presents` ("ti zlati hosi z Infimy uvadeji"), c. 3 rovnou `title`;
/// kdyz se ma ptat na nastaveni, nejdriv `setup`.
#[must_use]
pub fn start_page(issue: &Issue, menu_mode: bool) -> String {
    if issue.ask_setup() {
        "setup".to_owned()
    } else if issue.version() < 3 && issue.find("presents").is_some() {
        "presents".to_owned()
    } else {
        title_page(issue, menu_mode)
    }
}

/// Titulni stranka podle rezimu (bez ohledu na setup a uvod). C. 3 ma `title`
/// (obrazek s nadpisem PARENISTE III) a z ni se kliknutim jde do `menu`.
#[must_use]
pub fn title_page(issue: &Issue, menu_mode: bool) -> String {
    let first = if menu_mode { "mainmenu" } else { "mainpage" };
    [first, "mainpage", "mainmenu", "title", "menu"]
        .into_iter()
        .find(|p| issue.find(p).is_some())
        .map(str::to_owned)
        .or_else(|| issue.page_order.first().cloned())
        .unwrap_or_default()
}

/// Jedinecne cislo vysazene stranky napric vsemi prohlizeci (GPU podle nej pozna, ze ma
/// nahrat novou stranku; prohlizec je v `App` vzdy na stejne adrese, nove cislo nesmi zacit od 0).
fn next_generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub struct Viewer {
    issue: Issue,
    fonts: Fonts,
    texture: Textures,
    page_name: String,
    page: Rendered,
    /// Zvysi se pri kazde zmene vysazene stranky (GPU ji pak nahraje znovu).
    pub generation: u64,
    /// Pevny jas (testy shody GPU a CPU; jinak se meni s casem pri stmivani).
    pub fixed_brightness: Option<u32>,
    bg: [u32; 256],
    history: Vec<(String, (i32, i32))>,
    restore: Option<(i32, i32)>,
    list_pos: usize,
    /// "System prohlizeni" ze stranky `setup`: true = menu, false = rada stranek.
    menu_mode: bool,
    /// Stav zaskrtavatek na aktualni strance.
    checked: Vec<bool>,
    /// Vynucene "--rada" / "--menu" (jinak podle nastaveni cisla).
    force_mode: Option<bool>,
    scroll: OldScroll,
    /// Zobrazovana poloha pred poslednim krokem logiky: obraz se mezi kroky interpoluje.
    prev_scroll: (f64, f64),
    /// Paralaxa: textura pozadi jede `k` krat rychlosti obsahu (`None` = vypnuto, jako original).
    pub parallax: Option<f64>,
    /// Strankove prolinani: pri prechodu stranky pozadi odjizdi do strany s rozmazanim a prolne
    /// se s pozadim nove stranky, obsah mizi a objevuje se pruhlednosti (misto stmivani).
    pub crossfade: bool,
    next: Option<Next>,
    sweep: Option<Transition>,
    /// Obrazek zvetseny pres celou obrazovku (klik na obrazek).
    zoom: Option<Zoom>,
    /// Pevny okamzik prolinani 0..1 a pruhlednost obsahu (testy).
    pub fixed_sweep: Option<(f64, u32)>,
    /// Zvuk narazu dopredu o zpozdeni zvukoveho vystupu (`set_audio_latency`).
    crash_sync: CrashSync,
    pub mouse: Option<(i32, i32)>,
    pub keys: (bool, bool),
    /// Sipky doleva a doprava (do stran jen klavesnici, bocni zony nejsou).
    pub keys_x: (bool, bool),
    fade_out: Option<(f64, String, bool)>,
    fade_in: Option<f64>,
    last_step: f64,
    /// Cas posledniho `tick` / `click` (ms); kresleni podle nej interpoluje a stmiva.
    now: f64,
    /// Kde original program ukoncil (konec / zacatek rady), tady se vraci do shellu Machiny.
    pub want_shell: bool,
    /// Zvuky k prehrani s hlasitosti (aplikace je vybere, `take_sounds`, a pusti).
    sounds: Vec<(Sound, f32)>,
    samples: HashMap<Sound, Arc<Sample>>,
}

impl Viewer {
    /// Cislo `issue` od stranky `start`; `dm` = systemovy archiv Machiny (pisma, zvuk narazu),
    /// `seed` = nahoda pro texturu pozadi (original volal Randomize, textura je pri kazdem
    /// spusteni jina), `now` = cas v ms. `force_mode` = vynuceny system prohlizeni
    /// (`--rada` / `--menu`), jinak podle nastaveni cisla.
    #[must_use]
    pub fn new(issue: Issue, start: &str, force_mode: Option<bool>, dm: &[u8], seed: u32, now: f64) -> Self {
        let menu_mode = force_mode.unwrap_or_else(|| issue.menu_mode());
        let fonts = load_fonts(&issue, dm);
        let texture = textures(&issue, seed);
        let checked = initial_checks(&issue, start);
        let page = build(&issue, &fonts, start, &texture, &checked);
        let bg = background_rgb(&issue, &page);
        Self {
            issue,
            fonts,
            texture,
            page_name: start.to_owned(),
            page,
            generation: next_generation(),
            fixed_brightness: None,
            bg,
            history: Vec::new(),
            restore: None,
            list_pos: 0,
            menu_mode,
            checked,
            force_mode,
            scroll: OldScroll::default(),
            prev_scroll: (f64::from(START_X), 0.0),
            parallax: None,
            crossfade: false,
            next: None,
            sweep: None,
            zoom: None,
            fixed_sweep: None,
            crash_sync: CrashSync::default(),
            mouse: None,
            keys: (false, false),
            keys_x: (false, false),
            fade_out: None,
            fade_in: Some(now),
            last_step: now,
            now,
            want_shell: false,
            sounds: Vec::new(),
            samples: HashMap::new(),
        }
        .with_samples(dm)
    }

    /// Aktualni nastaveni cisla (po pripadne zmene na strance `setup`).
    pub fn settings(&self) -> u8 {
        self.issue.settings()
    }

    /// Klik na zaskrtavatko (stranka `setup`). Vraci true, kdyz se kliklo na nektere.
    ///
    /// C. 1 (`0x4A09`..): klik prepne; posledni ("OK") projde jen kdyz je v kazde dvojici
    /// (rada/menu, ptat se/neptat) zaskrtnute prave jedno, pak nastaveni = 2. + 2 * 4. zaskrtavatko.
    /// C. 2 (`0x5940`..): 1.-3. primo prepinaji bity 2, 0, 1 nastaveni, 4. je "OK" se zvukem
    /// "samozrejme". Po OK se jde na uvodni stranku podle noveho nastaveni.
    /// Puvodni prehravac nastaveni zapsal do sveho .EXE, tady zustava jen v pameti.
    fn click_checkbox(&mut self) -> bool {
        let Some((mx, my)) = self.mouse else { return false };
        let (px, py) = (mx + self.scroll.x, my + self.scroll.y - self.pad_y());
        let Some(i) = self.page.checkboxes.iter().position(|c| px >= c.x && px < c.x + c.w && py >= c.y && py < c.y + c.h)
        else {
            return false;
        };
        let last = i + 1 == self.page.checkboxes.len();
        if self.page_name == "setup" && last {
            let c = |k: usize| self.checked.get(k).copied().unwrap_or(false);
            let new = if self.issue.version() >= 2 {
                Some(u8::from(c(1)) | u8::from(c(2)) << 1 | u8::from(c(0)) << 2)
            } else if c(0) != c(1) && c(2) != c(3) {
                Some(u8::from(c(1)) | u8::from(c(3)) << 1)
            } else {
                None
            };
            if let Some(v) = new {
                self.issue.set_settings(v);
                self.menu_mode = self.force_mode.unwrap_or_else(|| self.issue.menu_mode());
                self.sound(Sound::Confirm, 0.9);
                // i kdyz se ma priste zase ptat, ted se jde dal na titulku
                let start = title_page(&self.issue, self.menu_mode);
                self.go(&start, false);
            }
            return true;
        }
        if let Some(c) = self.checked.get_mut(i) {
            *c = !*c;
        } else {
            self.checked.resize(i + 1, false);
            self.checked[i] = true;
        }
        self.sound(Sound::Ok, 0.9);
        self.page = build(&self.issue, &self.fonts, &self.page_name, &self.texture, &self.checked);
        self.generation = next_generation();
        true
    }

    fn with_samples(mut self, dm: &[u8]) -> Self {
        for (sound, name) in [(Sound::Ok, "ok"), (Sound::GoBack, "goback"), (Sound::End, "tojecel"), (Sound::Confirm, "samozre")] {
            if let Some(s) = self.issue.sample(name) {
                self.samples.insert(sound, Arc::new(s));
            }
        }
        // c. 3 hraje u odkazu `yessir.raw` (`0x9A50`) misto `ok.s` z c. 2
        if !self.samples.contains_key(&Sound::Ok)
            && let Some(s) = self.issue.sample("yessir")
        {
            self.samples.insert(Sound::Ok, Arc::new(s));
        }
        if let Some(s) = system_file(dm, "!NARAZ.IFF").and_then(parse_any) {
            self.samples.insert(Sound::Crash, Arc::new(s));
        }
        self
    }

    fn sound(&mut self, sound: Sound, volume: f32) {
        if self.samples.contains_key(&sound) {
            self.sounds.push((sound, volume));
        }
    }

    /// Zvuky k prehrani od posledniho volani (zvuk, hlasitost 0..1).
    pub fn take_sounds(&mut self) -> Vec<(Sound, f32)> {
        std::mem::take(&mut self.sounds)
    }

    /// Sampl zvuku (cisla nebo Machiny), kdyz ho cislo ma.
    #[must_use]
    pub fn sample(&self, sound: Sound) -> Option<&Arc<Sample>> {
        self.samples.get(&sound)
    }

    fn go(&mut self, name: &str, back: bool) {
        if self.issue.find(name).is_some_and(Issue::is_page) && self.fade_out.is_none() {
            self.fade_out = Some((self.now, name.to_owned(), back));
            if self.crossfade {
                // nova stranka hned (sazba ~2 ms), at jeji pozadi muze prijizdet
                let checked = initial_checks(&self.issue, name);
                let page = build(&self.issue, &self.fonts, name, &self.texture, &checked);
                let bg = background_rgb(&self.issue, &page);
                let (x, y) = self.restore.unwrap_or((START_X, 0));
                self.sweep = Some(Transition {
                    start: self.now,
                    forward: !back,
                    other_tex: page.texture,
                    other_bg: bg,
                    other_scroll: self.bg_scroll((f64::from(x), f64::from(y))),
                    key: next_generation(),
                });
                self.next = Some(Next { name: name.to_owned(), page, bg, checked });
            }
        }
    }

    /// Jmeno aktualni stranky.
    #[must_use]
    pub fn page_name(&self) -> &str {
        &self.page_name
    }

    /// Prechod na stranku `name` (vpred, nebo `back`) a pripadne hned prepnuti (testy).
    pub fn test_go(&mut self, name: &str, back: bool, switch: bool) {
        self.go(name, back);
        if switch && let Some((_, n, b)) = self.fade_out.take() {
            self.switch(&n, b);
        }
    }

    /// Historie si jako original (zaznamy po 0x209 B od `0x9923`) pamatuje i pozici scrollu,
    /// nova stranka zacina ze sablony `DS:0x1BAA` (x = 76, y = 0).
    fn switch(&mut self, name: &str, back: bool) {
        if !back {
            self.history.push((self.page_name.clone(), (self.scroll.x, self.scroll.y)));
        }
        // pozadi stare stranky: pri prolinani dal odjizdi jako druhe pozadi
        let old = (self.page.texture, self.bg, self.bg_scroll(self.shown_now()));
        if let Some(n) = self.next.take().filter(|n| n.name == name) {
            self.checked = n.checked;
            self.page = n.page;
            self.bg = n.bg;
        } else {
            self.checked = initial_checks(&self.issue, name);
            self.page = build(&self.issue, &self.fonts, name, &self.texture, &self.checked);
            self.bg = background_rgb(&self.issue, &self.page);
        }
        self.generation = next_generation();
        if let Some(t) = &mut self.sweep {
            (t.other_tex, t.other_bg, t.other_scroll) = old;
            t.key = next_generation();
        }
        self.page_name = name.to_owned();
        // vyska vyhledu (vysoke okno) zustava; jinak by se stranka dala odscrollovat za konec
        let view_h = self.scroll.view_height();
        self.scroll = OldScroll::default();
        if let Some((x, y)) = self.restore.take() {
            self.scroll.x = x;
            self.scroll.y = y;
        }
        self.scroll.set_view_height(view_h, self.page.rows);
        self.prev_scroll = self.shown_now();
        self.fade_in = Some(self.now);
    }

    /// Krok v pevnem seznamu stranek (index `[0x1B3A]` ve stubu c. 1). Kdyz aktualni
    /// stranka v seznamu neni (prisli jsme odkazem), pokracuje se od posledni pozice.
    fn list_step(&mut self, dir: i32) -> Option<String> {
        let order = &self.issue.page_order;
        if let Some(i) = order.iter().position(|p| *p == self.page_name) {
            self.list_pos = i;
        }
        let next = usize::try_from(i32::try_from(self.list_pos).ok()? + dir).ok()?;
        let name = order.get(next)?.clone();
        self.list_pos = next;
        Some(name)
    }

    /// Mys jako ve stubu c. 1 (rutina na `0x48EE`, rezim = bit 0 nastaveni z hlavicky EXE):
    /// - leve: odkaz pod kurzorem; v rezimu "rada stranek" jinak dalsi stranka ze seznamu
    ///   (krome `setup` a `anketa`), v rezimu "menu" jen odkazy;
    /// - prave: v rezimu menu zpet v historii, v rade predchozi stranka ze seznamu.
    ///
    /// Kde original skoncil (za koncem rady, pred zacatkem, prazdna historie), vracime se do shellu.
    ///
    /// Zvuky jako ve stubu c. 2 (c. 1 zvuky nema): prave tlacitko vzdy `goback` (`0x57A7`),
    /// odkaz a dalsi stranka v rade `ok` (`0x5B76`, `0x5C92`), konec programu `tojecel` (`0x5D03`).
    /// Klik v case `now` (ms). Cas musi byt aktualni: v klidu se nekresli a cas posledniho
    /// snimku muze byt stary, prechod by pak zacal "v minulosti" a probehl bez animace.
    pub fn click(&mut self, button: Button, now: f64) {
        self.now = now;
        if self.fade_out.is_some() {
            return;
        }
        // zvetseny obrazek: jakykoli klik ho zavre (jako krok zpet, ale bez opusteni stranky)
        if self.zoom.is_some() {
            self.close_zoom();
            return;
        }
        match button {
            Button::Left => {
                if self.click_checkbox() {
                    return;
                }
                let link = self.mouse.and_then(|(mx, my)| {
                    let (px, py) = (mx + self.scroll.x, my + self.scroll.y - self.pad_y());
                    self.page.links.iter().find(|l| px >= l.x && px < l.x + l.w && py >= l.y && py < l.y + l.h)
                });
                if let Some(target) = link.map(|l| l.target.clone()) {
                    self.sound(Sound::Ok, 0.9);
                    self.go(&target, false);
                } else if self.page_name == "presents" {
                    // uvod: kliknuti pokracuje na titulni stranku podle rezimu
                    let t = title_page(&self.issue, self.menu_mode);
                    self.go(&t, false);
                } else if self.page_name == "title" && self.issue.find("menu").is_some() {
                    // c. 3: klik na titulni obrazek otevre obsah (v originale odkaz pres celou stranku)
                    self.sound(Sound::Ok, 0.9);
                    self.go("menu", false);
                } else if let Some(rect) = self.image_under_mouse() {
                    // klik na obrazek: zvetseni pres celou obrazovku; rozjeta stranka se zastavi
                    // (po zavreni by dojezd uz nedaval smysl, obrazek mohl byt otevreny dlouho)
                    self.scroll.stop();
                    self.prev_scroll = self.scroll.display();
                    self.zoom = Some(Zoom { rect, scroll: self.still_scroll(), start: now, closing: None });
                } else if !self.menu_mode && self.page_name != "setup" && self.page_name != "anketa" {
                    match self.list_step(1) {
                        Some(n) => {
                            self.sound(Sound::Ok, 0.9);
                            self.go(&n, false);
                        }
                        None => {
                            self.sound(Sound::End, 0.9);
                            self.want_shell = true;
                        }
                    }
                }
            }
            Button::Right => {
                self.sound(Sound::GoBack, 0.9);
                if self.menu_mode {
                    if let Some((prev, pos)) = self.history.pop() {
                        self.restore = Some(pos);
                        self.go(&prev, true);
                    } else {
                        self.sound(Sound::End, 0.9);
                        self.want_shell = true;
                    }
                } else if let Some(p) = self.list_step(-1) {
                    self.go(&p, true);
                } else {
                    self.sound(Sound::End, 0.9);
                    self.want_shell = true;
                }
            }
        }
    }

    /// Dohoni simulaci po snimcich obrazovky originalu (~60 Hz) do casu `now` (ms).
    pub fn tick(&mut self, now: f64) {
        self.now = now;
        let step = 1000.0 / FREQ;
        // po klidu (aplikace nekreslila) navazat takt od ted, at stranka neposkoci
        // o nascitane kroky
        if now - self.last_step > step * 3.0 {
            self.last_step = now - step;
        }
        let mut steps = 0;
        while now - self.last_step >= step && steps < 10 {
            self.last_step += step;
            steps += 1;
            self.prev_scroll = self.shown_now();
            // pod zvetsenym obrazkem stranka stoji
            if self.zoom.is_some() {
                continue;
            }
            let held = Held {
                // zony jen nahore a dole: rozhoduje svisla poloha, i kdyz je kurzor v pasu vedle obrazovky
                mouse: self.mouse.filter(|&(_, y)| (0..self.scroll.view_height()).contains(&y)),
                keys: self.keys,
                keys_x: self.keys_x,
            };
            let real = self.scroll.input_step(&held, self.page.rows);
            let sync = &mut self.crash_sync;
            let ahead = sync.wants_prediction().then(|| self.scroll.crash_ahead(&held, self.page.rows, sync.lead)).flatten();
            // Machina: hlasitost `sila * hlasitost / 10`, plna od sily 10 (`myUserSync`)
            if let Some(crash) = sync.after_step(real, ahead) {
                #[allow(clippy::cast_precision_loss)]
                self.sound(Sound::Crash, 0.9 * (crash as f32 / 10.0).min(1.0));
            }
        }
        if steps == 10 {
            self.last_step = now;
            self.prev_scroll = self.shown_now();
        }
        if let Some((start, name, back)) = self.fade_out.clone()
            && now - start >= FADE_MS
        {
            self.fade_out = None;
            self.switch(&name, back);
        }
        if self.fade_in.is_some_and(|s| now - s >= FADE_MS) {
            self.fade_in = None;
        }
        if self.sweep.as_ref().is_some_and(|t| now - t.start >= SWEEP_MS) && self.fade_out.is_none() {
            self.sweep = None;
        }
        // zavreny obrazek dojel zpet na misto
        if self.zoom.is_some_and(|z| z.closing.is_some()) && self.zoom_progress() <= 0.0 {
            self.zoom = None;
        }
    }

    /// Zpozdeni zvukoveho vystupu (ms): zvuk narazu se pusti o tolik dopredu, mene doba, za
    /// kterou se naraz objevi na displeji (krok interpolace + snimek ve fronte, `VIDEO_MS`).
    pub fn set_audio_latency(&mut self, ms: u32) {
        const VIDEO_MS: f64 = 33.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lead = ((f64::from(ms) - VIDEO_MS).max(0.0) * FREQ / 1000.0).round() as usize;
        self.crash_sync.lead = lead.min(30);
    }

    /// Vyska vyrezu v bodech (vysoke okno ukaze vic radku stranky, [`issue_viewport`]).
    pub fn set_view_height(&mut self, h: i32) {
        if h != self.scroll.view_height() {
            self.scroll.set_view_height(h, self.page.rows);
            self.prev_scroll = self.shown_now();
        }
    }

    /// Obrazek pod kurzorem (obdelnik na strance).
    fn image_under_mouse(&self) -> Option<crate::par94page::ImageRect> {
        let (mx, my) = self.mouse?;
        let (px, py) = (mx + self.scroll.x, my + self.scroll.y - self.pad_y());
        self.page.images.iter().copied().find(|r| px >= r.x && px < r.x + r.w && py >= r.y && py < r.y + r.h)
    }

    /// Zavrit zvetseny obrazek (animace zpet od mista, kde prave je).
    fn close_zoom(&mut self) {
        let k = self.zoom_progress();
        if let Some(z) = &mut self.zoom
            && z.closing.is_none()
        {
            z.start = self.now;
            z.closing = Some(k);
        }
    }

    /// Zaskrtavatka aktualni stranky (oblasti na strance).
    #[must_use]
    pub fn page_checkboxes(&self) -> &[crate::par94page::Link] {
        &self.page.checkboxes
    }

    /// Obrazky aktualni stranky (obdelniky na strance).
    #[must_use]
    pub fn page_images(&self) -> &[crate::par94page::ImageRect] {
        &self.page.images
    }

    /// Je zvetseny obrazek (nebo se prave zvetsuje / zavira)?
    #[must_use]
    pub fn zoomed(&self) -> bool {
        self.zoom.is_some()
    }

    /// Prubeh zvetseni 0..1 (linearne): pri otevirani roste, pri zavirani klesa.
    fn zoom_progress(&self) -> f64 {
        let Some(z) = &self.zoom else { return 0.0 };
        let t = (self.now - z.start) / ZOOM_MS;
        match z.closing {
            None => t.clamp(0.0, 1.0),
            Some(k) => (k - t).clamp(0.0, 1.0),
        }
    }

    /// Zvetseny obrazek pro snimek v okne `win` (obrazovka v obdelniku `vp`): odkud kam letí
    /// (z mista na strance na celou obrazovku se zachovanim proporci, zbytek cerne pruhy)
    /// a jak moc je zbytek ztmaveny.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn zoom_frame(&self, (win_w, win_h): (u32, u32), (ox, oy, vw, vh): (u32, u32, u32, u32)) -> Option<crate::par94fx::ZoomFrame> {
        let z = self.zoom?;
        let k = self.zoom_progress();
        let p = k * k * (3.0 - 2.0 * k);
        let (kx, ky) = (f64::from(vw) / f64::from(SCREEN_W), f64::from(vh) / f64::from(SCREEN_H));
        let r = z.rect;
        let (x0, y0) = (f64::from(ox) + (f64::from(r.x) - z.scroll.0) * kx, f64::from(oy) + (f64::from(r.y) - z.scroll.1) * ky);
        let (w0, h0) = (f64::from(r.w) * kx, f64::from(r.h) * ky);
        let (ww, wh) = (f64::from(win_w), f64::from(win_h));
        let aspect = w0 / h0.max(1.0);
        let (w1, h1) = if ww / wh > aspect { (wh * aspect, wh) } else { (ww, ww / aspect) };
        let (x1, y1) = ((ww - w1) / 2.0, (wh - h1) / 2.0);
        let lerp = |a: f64, b: f64| (a + (b - a) * p).round() as i32;
        Some(crate::par94fx::ZoomFrame {
            src: (r.x, r.y, r.w, r.h),
            dst: (lerp(x0, x1), lerp(y0, y1), lerp(w0, w1).max(1), lerp(h0, h1).max(1)),
            dim: (256.0 * (1.0 - p)).round() as i32,
        })
    }

    /// Odsazeni stranky shora (body): stranka kratsi nez vyhled (vysoky displej) je svisle
    /// uprostred. Do vysky obrazovky originalu (464) se nic nemeni.
    #[must_use]
    pub fn pad_y(&self) -> i32 {
        ((self.scroll.view_height() - (self.page.rows * 16).max(SCREEN_H)).max(0)) / 2
    }

    /// Hybe se neco (scroll, stmivani)? Kdyz ne, aplikace nekresli a ceka na udalost.
    pub fn is_active(&self) -> bool {
        self.fade_out.is_some()
            || self.fade_in.is_some()
            || self.sweep.is_some()
            || self.scroll.is_moving()
            // zvetseni obrazku se animuje (otevreny a stojici obrazek uz ne)
            || self.zoom.is_some_and(|z| z.closing.is_some() || self.now - z.start < ZOOM_MS)
    }

    /// Kolecko mysi: `dx`, `dy` v bodech stranky (zony u kraje pri nem zmizi).
    pub fn wheel(&mut self, dx: f64, dy: f64) {
        if self.fade_out.is_none() && self.zoom.is_none() {
            self.scroll.wheel(dx, dy);
        }
    }

    /// Touchpad: stranka jde za prsty, po zvednuti (`end`) dojizdi setrvacnosti.
    pub fn touch(&mut self, dx: f64, dy: f64, end: bool) {
        if self.fade_out.is_some() || self.zoom.is_some() {
            return;
        }
        if dx != 0.0 || dy != 0.0 {
            self.scroll.touch(dx, dy);
        }
        if end {
            self.scroll.touch_end();
        }
    }

    /// Po zavreni dialogu: stranka pod nim stala, jen navazat cas (bez rozsveceni).
    pub fn unpause(&mut self, now: f64) {
        self.now = now;
        self.last_step = now;
    }

    /// Po navratu ze shellu znovu rozsvitit a nehybat se (cas mezitim neplynul).
    pub fn resume(&mut self, now: f64) {
        self.now = now;
        self.last_step = now;
        self.fade_in = Some(now);
        self.want_shell = false;
    }

    /// Cislo (pro nahled, nastaveni).
    #[must_use]
    pub fn issue(&self) -> &Issue {
        &self.issue
    }
}

/// Nejvic bodu stranky, ktere jsou videt do sirky: cela stranka (512) a uzky okraj pozadi.
/// Sirsi okno (mobil na sirku, ultrasiroky monitor) uz meritko ridi sirka, ne vyska.
pub const MAX_VIEW_W: u32 = 560;
/// Nejnizsi vyrez v bodech (velmi siroke okno ukaze mene radku, zbytek se scrolluje).
pub const MIN_VIEW_H: i32 = 200;

/// Vyrez cisla v okne libovolne velikosti: obrazovka 4:3 vepsana do okna urcuje meritko
/// (360x464 bodu v obdelniku `vw` x `vh`), stranka ale vyplni cele okno. Siroke okno: obrazovka
/// uprostred, po stranach dalsi cast stranky a pozadi. Vysoke okno: obrazovka nahore a vic
/// radku stranky pod ni (vyska vyrezu v bodech = druha hodnota).
///
/// Kdyz by do sirky bylo videt vic nez [`MAX_VIEW_W`] bodu (jinak by po stranach byly jen siroke
/// pruhy pozadi), meritko se ridi sirkou: okraj pozadi zustava umerny sirce a do vysky je videt
/// mene radku (aspon [`MIN_VIEW_H`]), zbytek se scrolluje.
#[must_use]
pub fn issue_viewport(w: u32, h: u32) -> ((u32, u32, u32, u32), i32) {
    let (mut ox, _, mut vw, mut vh) = viewport(w, h);
    let sw = SCREEN_W.unsigned_abs();
    if u64::from(w) * u64::from(sw) > u64::from(MAX_VIEW_W) * u64::from(vw) {
        // meritko podle sirky: v okne je videt MAX_VIEW_W bodu, obrazovka 360 uprostred
        vw = (u64::from(w) * u64::from(sw) / u64::from(MAX_VIEW_W)) as u32;
        vh = (vw * 3 / 4).max(1);
        ox = (w - vw) / 2;
    }
    #[allow(clippy::cast_possible_truncation)]
    let view_h = (u64::from(h) * u64::from(SCREEN_H.unsigned_abs()) / u64::from(vh.max(1))) as i32;
    ((ox, 0, vw.max(1), vh), view_h.max(MIN_VIEW_H))
}

/// Obdelnik 4:3 vepsany do okna `w` x `h` (x, y, sirka, vyska).
#[must_use]
pub fn viewport(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let vw = (h * 4 / 3).min(w);
    let vh = vw * 3 / 4;
    ((w - vw) / 2, (h - vh) / 2, vw.max(1), vh.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bezne displeje beze zmeny (obrazovka 4:3 podle vysky), mobil na sirku podle sirky:
    /// videt je nejvys MAX_VIEW_W bodu do sirky a mene radku.
    #[test]
    fn vyrez_okna() {
        for (w, h) in [(1024u32, 768u32), (1920, 1200), (1920, 1080), (700, 1100)] {
            let (vp, view_h) = issue_viewport(w, h);
            assert_eq!((vp.0, vp.2, vp.3), (viewport(w, h).0, viewport(w, h).2, viewport(w, h).3), "{w}x{h}");
            assert!(view_h >= SCREEN_H);
        }
        let ((ox, _, vw, _), view_h) = issue_viewport(2400, 1080);
        let visible = 2400 * SCREEN_W.unsigned_abs() / vw;
        assert!((MAX_VIEW_W - 1..=MAX_VIEW_W + 1).contains(&visible), "do sirky {visible} bodu");
        assert_eq!(ox, (2400 - vw) / 2);
        assert!((MIN_VIEW_H..SCREEN_H).contains(&view_h), "mene radku: {view_h}");
    }
}
