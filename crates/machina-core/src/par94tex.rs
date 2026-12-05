//! Textura pozadi a scroll ranych cisel Pareniste, prepsano z disasemblace stubu c. 1.
//!
//! Textura (fce `0x306A`, vola se jednou pri startu): 64 KB buffer = 256x256 indexu palety 25-40.
//! Stranka si z nej bere pozadi tak, ze radek `L` (sirky 512) = 512 bajtu od `L*256`
//! (fce `0x2D2D`), tj. leva pulka je radek `L` textury a prava pulka radek `L+1`.
//! Z toho ty "deformovane" sikme pruhy.

/// Generator nahodnych cisel Borland Pascalu 7 (`Random(n)`).
#[derive(Debug, Clone)]
pub struct BpRandom {
    pub seed: u32,
}

impl BpRandom {
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self { seed }
    }

    pub fn next(&mut self, range: u16) -> u16 {
        self.seed = self.seed.wrapping_mul(0x0808_8405).wrapping_add(1);
        u16::try_from(((self.seed >> 16) * u32::from(range)) >> 16).unwrap_or(0)
    }
}

pub const TEX_SIZE: usize = 65536;

/// Zesvetli zkoseny ctverec 15x15 (radek o 258 B dal): kde je hodnota < 40, pricte 1 (`0x3011`).
fn brighten(tex: &mut [u8], pos: u16) {
    let mut row = pos;
    for _ in 0..15 {
        let mut di = row;
        for _ in 0..15 {
            let b = &mut tex[usize::from(di)];
            if *b < 0x28 {
                *b += 1;
            }
            di = di.wrapping_add(1);
        }
        row = di.wrapping_add(0xF3);
    }
}

/// Ztmavi zkoseny ctverec 15x15 (radek o 260 B dal): kde je 26..40, odecte 1 (`0x303C`).
fn darken(tex: &mut [u8], pos: u16) {
    let mut row = pos;
    for _ in 0..15 {
        let mut di = row;
        for _ in 0..15 {
            let b = &mut tex[usize::from(di)];
            if (0x1A..0x29).contains(b) {
                *b -= 1;
            }
            di = di.wrapping_add(1);
        }
        row = di.wrapping_add(0xF5);
    }
}

/// Vygeneruje texturu. `seed` nahrazuje `Randomize` (original bral cas). Vychozi pozice
/// 20 "chodcu" byly v originale neinicializovane promenne na zasobniku, tady jsou nahodne.
#[must_use]
pub fn generate(seed: u32) -> Vec<u8> {
    let mut rnd = BpRandom::new(seed);
    let mut tex = vec![0x22u8; TEX_SIZE];
    for _ in 0..800 {
        let pos = rnd.next(0xFFFF);
        brighten(&mut tex, pos);
    }
    let mut walkers: [u16; 20] = std::array::from_fn(|_| rnd.next(0xFFFF));
    for _ in 1..60 {
        for j in 0..10 {
            for (k, light) in [(2 * j, true), (2 * j + 1, false)] {
                let dx = rnd.next(0x15);
                let dy = rnd.next(0x15);
                walkers[k] = walkers[k].wrapping_add((dy << 8).wrapping_add(dx));
                if light {
                    brighten(&mut tex, walkers[k]);
                } else {
                    darken(&mut tex, walkers[k]);
                }
            }
        }
    }
    tex
}

/// Textura "a" cisla 3 (stub c. 3, `0x6B74`): misto chodcu se svetlou a tmavou stopou nahodnou
/// prochazkou se ted sude (svetle) stopy pohybuji po zatacejici draze. Spolecny uhel roste
/// o 0,2 rad na kazdy krok a krok je `(round(cos(uhel) * 40 + Random(2)), round(sin(uhel) * 30 + Random(2)))`;
/// odtud ty dlouhe sikme cervene pruhy v originale. Liche (tmave) stopy chodi nahodne jako drive.
/// Pocatecni uhel i pozice byly v originale neinicializovane promenne, tady jsou nahodne.
#[must_use]
pub fn generate_streaks(seed: u32) -> Vec<u8> {
    let mut rnd = BpRandom::new(seed);
    let mut tex = vec![0x22u8; TEX_SIZE];
    for _ in 0..800 {
        let pos = rnd.next(0xFFFF);
        brighten(&mut tex, pos);
    }
    let mut walkers: [u16; 20] = std::array::from_fn(|_| rnd.next(0xFFFF));
    let mut angle = f64::from(rnd.next(6283)) / 1000.0;
    // Round v Borland Pascalu zaokrouhluje polovinu od nuly, stejne jako f64::round
    #[allow(clippy::cast_possible_truncation)]
    let step = |v: f64, r: u16| (v + f64::from(r)).round() as i32;
    for _ in 0..60 {
        for pair in walkers.as_chunks_mut::<2>().0 {
            angle += 0.2;
            let dx = step(angle.cos() * 40.0, rnd.next(2));
            let dy = step(angle.sin() * 30.0, rnd.next(2));
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
            let delta = (dy * 256 + dx) as u16;
            pair[0] = pair[0].wrapping_add(delta);
            brighten(&mut tex, pair[0]);
            let dx = rnd.next(0x15);
            let dy = rnd.next(0x15);
            pair[1] = pair[1].wrapping_add((dy << 8).wrapping_add(dx));
            darken(&mut tex, pair[1]);
        }
    }
    tex
}

/// Textura "b" cisla 3 (`0x6D00`): bez nahody, pokazde stejna. Plocha barvy 30, po ktere
/// "kresli" ukazatel: kazdym krokem o radek dolu a podle nejnizsiho bitu prave cteneho bajtu
/// jeste o 3 body doprava, kde projde, tam barvu o 1 zvysi (4x 65536 kroku). Pak se kazdy bajt
/// 4x zprumeruje s levym sousedem, cimz vzniknou mekke svisle vlnky.
#[must_use]
pub fn generate_weave() -> Vec<u8> {
    let mut tex = vec![0x1Eu8; TEX_SIZE];
    let (mut src, mut dst) = (0u16, 0u16);
    for _ in 0..4 * TEX_SIZE {
        let v = tex[usize::from(src)];
        src = src.wrapping_add(2);
        if v & 1 == 0 {
            dst = dst.wrapping_add(3);
        }
        dst = dst.wrapping_add(0x100);
        let b = &mut tex[usize::from(dst)];
        *b = b.wrapping_add(1);
    }
    for _ in 0..4 {
        // pruchod jde pres celych 64 KB dokola, "levy soused" prvniho bajtu je on sam
        let mut prev = tex[0];
        for b in &mut tex {
            let cur = *b;
            *b = cur.wrapping_add(prev).wrapping_add(1) >> 1;
            prev = cur;
        }
    }
    tex
}

/// Textury pozadi jednoho spusteni cisla. Originalni prehravac je generuje jednou (podle
/// pismena v hlavicce stranky, c. 3 si je drzi v EMS) a pak je stranky sdileji.
#[derive(Debug, Clone)]
pub struct Textures {
    classic: Vec<u8>,
    weave: Option<Vec<u8>>,
    flat: Option<Vec<u8>>,
}

impl Textures {
    /// Cisla 1 a 2: jedna textura pro vsechny stranky.
    #[must_use]
    pub fn classic(seed: u32) -> Self {
        Self { classic: generate(seed), weave: None, flat: None }
    }

    /// Cislo 3: `a` pruhy, `b` vlnky, `z` jednobarevne pozadi (barva 26, `0x668C`).
    /// Radek stranky `y` tu bere radek textury `y + 16` (overeno v emulaci na `b`, ktera je
    /// deterministicka: shoda pozadi 100 % az s timto posunem), proto se textura o 16 radku pootoci.
    #[must_use]
    pub fn issue3(seed: u32) -> Self {
        let shifted = |mut t: Vec<u8>| {
            t.rotate_left(16 * 256);
            t
        };
        Self {
            classic: shifted(generate_streaks(seed)),
            weave: Some(shifted(generate_weave())),
            flat: Some(vec![0x1A; TEX_SIZE]),
        }
    }

    /// Textura pro pismeno z hlavicky stranky (u cisel 1 a 2 se pismeno nepouziva).
    #[must_use]
    pub fn get(&self, letter: u8) -> &[u8] {
        match letter {
            b'b' => self.weave.as_deref(),
            b'z' => self.flat.as_deref(),
            _ => None,
        }
        .unwrap_or(&self.classic)
    }
}

/// Index palety (25-40) pozadi v bode stranky `x` (0..512) a `y`.
#[must_use]
pub fn at(tex: &[u8], x: i32, y: i32) -> u8 {
    #[allow(clippy::cast_sign_loss)]
    let i = ((y as u32).wrapping_mul(256).wrapping_add(x as u32) & 0xFFFF) as usize;
    tex[i]
}

/// Scroll starych cisel (stub c. 1, `0x3FE7`..`0x4239`, vola se kazdy snimek).
///
/// Kurzor u kraje obrazovky (nahore < 80, dole > 384, vlevo < 40, vpravo > 320) prida do
/// 20prvkoveho kruhoveho bufferu rychlosti trojuhelnikovy impulz; kazdy snimek se posune
/// o hodnotu aktualniho slotu a slot se vynuluje. Na okraji se pohyb jen zastavi.
#[derive(Debug, Clone)]
pub struct OldScroll {
    pub x: i32,
    pub y: i32,
    vx: [i8; 20],
    vy: [i8; 20],
    cur: usize,
    /// Kolecko / touchpad: kolik bodu jeste zbyva dojet (x, y).
    pending: (f64, f64),
    /// Jak daleko jsou okrajove zony autoscrollu vysunute na obrazovku: 1 = jako original,
    /// 0 = cele mimo obrazovku (pri pouzivani kolecka).
    zones: f64,
    /// Snimku od posledniho pohybu koleckem / touchpadem.
    quiet: u32,
    /// Touchpad: posun prstu za tento snimek, posledni snimky (rychlost) a zbytky pod bod.
    touch: Touch,
    /// Mekky nabeh svisle zony: zbytek pod bod.
    soft: f64,
    /// Naraz na kraj stranky jako v Machine (`Smoothin`, `GetCrashLevel`): sila od posledniho
    /// vybrani a pruzny odraz (poloha a rychlost, body stranky).
    crash: u32,
    bounce: (f64, f64),
    /// Posunula se zobrazovana poloha v poslednim kroku?
    moved: bool,
    /// Vyska vyrezu v bodech (original 464 = 0x1D0; vysoke okno ukaze vic radku stranky).
    view_h: i32,
}

/// Odraz pod tuto rychlost (body za krok) se nekona, jako v Machine `maxW(3, (Xres + Yres) div 200)`.
const BOUNCE_MIN: f64 = 4.0;
/// Pruzina odrazu: tlumeni rychlosti a sila zpet ke kraji (za krok logiky).
const BOUNCE_DAMP: f64 = 0.6;
const BOUNCE_PULL: f64 = 0.35;

/// Prvni radek svisle zony (16 bodu) se rozjizdi mekce nez original (ten zacina rovnou na
/// 2 bodech za snimek): od `SOFT_MIN` linearne do 3 bodu za snimek, kde navazuje original.
const SOFT_DEPTH: i32 = 16;
const SOFT_MIN: f64 = 0.3;

/// Touchpad se setrvacnosti jako na iPhonu: prsty posouvaji stranku primo, po zvednuti stranka
/// dojizdi posledni rychlosti a brzdi (`FRICTION` za snimek = iOS 0,998 za ms).
#[derive(Debug, Clone, Default)]
struct Touch {
    active: bool,
    frame: (f64, f64),
    recent: [(f64, f64); 5],
    slot: usize,
    idle: u32,
    momentum: (f64, f64),
    frac: (f64, f64),
}

const FRICTION: f64 = 0.967;

/// Stranka je siroka 512, obrazovka 360: x jde 0..151, zacina se uprostred.
pub const PAGE_W: i32 = 512;
pub const START_X: i32 = 76;
pub const MAX_X: i32 = 0x97;
/// Snimkova frekvence rezimu 360x464 (28,322 MHz / 896 / 525).
pub const FREQ: f64 = 60.2;

impl Default for OldScroll {
    fn default() -> Self {
        Self { x: START_X, y: 0, vx: [0; 20], vy: [0; 20], cur: 0, pending: (0.0, 0.0), zones: 1.0, quiet: u32::MAX, touch: Touch::default(), soft: 0.0, crash: 0, bounce: (0.0, 0.0), moved: false, view_h: 0x1D0 }
    }
}

/// Sila impulzu podle vzdalenosti od hranice zony (`0x2B25`): v/7, max 8.
fn strength(v: i32) -> i32 {
    (v / 7).min(8)
}

impl OldScroll {
    fn push(table: &mut [i8; 20], cur: usize, n: i32, sign: i8, horizontal: bool) {
        for i in 0..=n {
            // `0x29DF`/`0x2A34`: 3*(n+1-i) div (2n+2); `0x2A89`/`0x2AD7`: 2*(n+1-i) div (n+1)
            let v = if horizontal { 3 * (n + 1 - i) / (2 * n + 2) } else { 2 * (n + 1 - i) / (n + 1) };
            #[allow(clippy::cast_sign_loss)]
            let slot = &mut table[(cur + i as usize) % 20];
            *slot = slot.wrapping_add(sign.wrapping_mul(i8::try_from(v).unwrap_or(0)));
        }
    }

    /// Jeden snimek. `mouse` = poloha kurzoru na obrazovce 360x464, `page_rows` z hlavicky stranky.
    ///
    /// Spojeni originalu s koleckem (neni v originale, rozsireni Rust verze): kolecko a touchpad maji
    /// prednost, okrajove zony pri nich okamzite zmizi. Po ~400 ms klidu
    /// zase behem ~1 s prijedou zpet (cely gradient zony se posouva z mista za okrajem), takze
    /// s kurzorem u kraje se autoscroll rozjizdi pozvolna. Bez kolecka je to presne original.
    #[allow(clippy::cast_possible_truncation)]
    pub fn step(&mut self, mouse: Option<(i32, i32)>, page_rows: i32) {
        // snimku pri 60 Hz: klid 400 ms, pak zony prijedou za 1 s
        const QUIET: u32 = 24;
        const IN_STEP: f64 = 1.0 / 60.0;
        if self.quiet >= QUIET {
            self.zones = (self.zones + IN_STEP).min(1.0);
        }
        self.quiet = self.quiet.saturating_add(1);
        if let Some((_, my)) = mouse {
            // vzdalenost v zone zmensena o to, kolik zony jeste chybi na obrazovce
            let hidden = |width: i32| ((1.0 - self.zones) * f64::from(width)).round() as i32;
            let sy = hidden(0x50);
            // dolni zona 0x50 bodu nad spodnim okrajem vyrezu (original 0x180 pri vysce 0x1D0)
            let (up, down) = (0x50 - my - sy, my - (self.view_h - 0x50) - sy);
            for (depth, sign) in [(up, -1i8), (down, 1)] {
                if depth > SOFT_DEPTH {
                    Self::push(&mut self.vy, self.cur, strength(depth), sign, false);
                } else if depth > 0 {
                    self.soft += f64::from(sign) * (SOFT_MIN + (3.0 - SOFT_MIN) * f64::from(depth) / f64::from(SOFT_DEPTH));
                }
            }
            // zony vlevo a vpravo (original: x < 40 a x > 320) zamerne nejsou;
            // do stran se jezdi sipkami (`key_x`)
        }
        // kolecko: kazdy snimek polovina zbytku, posledni kousek naraz
        let take = |p: &mut f64| {
            let d = if p.abs() <= 2.0 { p.round() } else { (*p / 2.0).round() };
            *p -= d;
            if p.abs() < 0.5 {
                *p = 0.0;
            }
            d as i32
        };
        let (wx, wy) = (take(&mut self.pending.0), take(&mut self.pending.1));
        let (tx, ty) = self.touch_step();
        let sy_soft = self.soft.trunc();
        self.soft -= sy_soft;
        let ty = ty + sy_soft as i32;
        let old_y = self.y;
        let shown_before = self.display();
        self.x += i32::from(self.vx[self.cur]) + wx + tx;
        self.y += i32::from(self.vy[self.cur]) + wy + ty;
        let max_y = (page_rows * 16 - self.view_h - 1).max(0);
        self.impact(old_y, self.y, max_y);
        // na kraji stranky se zbytek kolecka zahodi, at se "nelepi" na okraj
        // jen naraz ve smeru pohybu (na zacatku stranky jet dolu se smi)
        let blocked = |pos: i32, max: i32, v: f64| (pos <= 0 && v < 0.0) || (pos >= max && v > 0.0);
        if blocked(self.y, max_y, self.soft) {
            self.soft = 0.0;
        }
        if blocked(self.y, max_y, self.pending.1) {
            self.pending.1 = 0.0;
        }
        if blocked(self.y, max_y, self.touch.momentum.1) {
            self.touch.momentum.1 = 0.0;
        }
        if blocked(self.x, MAX_X, self.pending.0) {
            self.pending.0 = 0.0;
        }
        if blocked(self.x, MAX_X, self.touch.momentum.0) {
            self.touch.momentum.0 = 0.0;
        }
        self.x = self.x.clamp(0, MAX_X);
        self.y = self.y.clamp(0, max_y);
        self.vx[self.cur] = 0;
        self.vy[self.cur] = 0;
        self.cur = (self.cur + 1) % 20;
        self.moved = self.display() != shown_before;
    }

    /// Hybe se neco, nebo se brzy pohne? Kdyz ne, aplikace nemusi kreslit dalsi snimky a ceka
    /// na udalost (mys, klavesa, kolecko). Impulzy zony nebo sipek, ktere narazily do kraje
    /// stranky, pohyb nevyvolaji, takze se pocita jen skutecny posun v poslednim kroku.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.moved
            || self.pending != (0.0, 0.0)
            || self.soft != 0.0
            || self.touch.active
            || self.touch.momentum != (0.0, 0.0)
            || self.bounce != (0.0, 0.0)
            // zony po kolecku jeste prijizdeji (zalezi na case, i kdyz se stranka nehybe)
            || self.zones < 1.0
    }

    /// Zastavit veskery dojezd (setrvacnost touchpadu a prstu, zbytek kolecka, impulzy zon,
    /// pruzny odraz): stranka zustane stat tam, kde je.
    pub fn stop(&mut self) {
        self.vx = [0; 20];
        self.vy = [0; 20];
        self.pending = (0.0, 0.0);
        self.soft = 0.0;
        self.touch = Touch::default();
        self.bounce = (0.0, 0.0);
        self.moved = false;
    }

    /// Prijezd na horni nebo dolni kraj stranky (Machina `Smoothin`): sila narazu podle rychlosti
    /// a odraz polovicni rychlosti, ktery pruzina vrati zpet. Kdyz stranka uz na kraji stoji
    /// a dal se tlaci, nic se nedeje (Machina pocita naraz jen pri pohybu, `now <> old`).
    fn impact(&mut self, old_y: i32, want_y: i32, max_y: i32) {
        let edge = if want_y < 0 {
            0
        } else if want_y > max_y {
            max_y
        } else {
            self.spring();
            return;
        };
        if old_y == edge {
            self.spring();
            return;
        }
        let speed = f64::from((want_y - old_y).abs());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            self.crash += speed as u32;
        }
        let rebound = speed / 2.0;
        if rebound >= BOUNCE_MIN {
            // od kraje dovnitr stranky
            self.bounce = (0.0, if edge == 0 { rebound } else { -rebound });
        }
        self.spring();
    }

    fn spring(&mut self) {
        let (pos, vel) = &mut self.bounce;
        *vel = *vel * BOUNCE_DAMP - *pos * BOUNCE_PULL;
        *pos += *vel;
        if pos.abs() < 0.3 && vel.abs() < 0.3 {
            self.bounce = (0.0, 0.0);
        }
    }

    /// Sila narazu od posledniho zavolani (Machina `GetCrashLevel`), pak se nuluje.
    /// Hlasitost zvuku `!naraz.iff` je `sila / 10` (plna od 10, `myUserSync` v `SUPP.PAS`).
    pub fn take_crash(&mut self) -> u32 {
        std::mem::take(&mut self.crash)
    }

    /// Pohyb prstu na touchpadu, ktery jeste nezpracoval krok logiky. Zobrazeni ho pricita hned,
    /// at stranka jde za prsty bez cekani na dalsi krok (krok E2 v `docs/architektura.md`).
    #[must_use]
    pub fn pending_touch(&self) -> (f64, f64) {
        if self.touch.active { self.touch.frame } else { (0.0, 0.0) }
    }

    /// Zobrazovana poloha: poloha scrollu plus pruzny odraz od kraje.
    #[must_use]
    pub fn display(&self) -> (f64, f64) {
        (f64::from(self.x), f64::from(self.y) + self.bounce.0)
    }

    /// Touchpad: prsty posunuly o `dx`, `dy` bodu stranky (stranka jde primo za prsty).
    pub fn touch(&mut self, dx: f64, dy: f64) {
        self.touch.active = true;
        self.touch.idle = 0;
        self.touch.momentum = (0.0, 0.0);
        self.touch.frame.0 += dx;
        self.touch.frame.1 += dy;
        self.hide_zones();
    }

    /// Touchpad: prsty zvednuty, stranka dojede rychlosti poslednich snimku.
    pub fn touch_end(&mut self) {
        if !self.touch.active {
            return;
        }
        self.touch.active = false;
        let t = &mut self.touch;
        // pohyb ze snimku, ktery jeste nebyl pouzit, at se nezapomene
        let n = 5.0;
        let v = t.recent.iter().fold((t.frame.0, t.frame.1), |a, r| (a.0 + r.0, a.1 + r.1));
        t.momentum = (v.0 / n, v.1 / n);
    }

    /// Posun z touchpadu za tento snimek (cele body, zbytek se nese dal).
    #[allow(clippy::cast_possible_truncation)]
    fn touch_step(&mut self) -> (i32, i32) {
        let t = &mut self.touch;
        let mut d = (0.0, 0.0);
        if t.active {
            d = t.frame;
            t.recent[t.slot] = t.frame;
            t.slot = (t.slot + 1) % t.recent.len();
            t.frame = (0.0, 0.0);
            t.idle += 1;
        } else if t.momentum != (0.0, 0.0) {
            d = t.momentum;
            t.momentum = (t.momentum.0 * FRICTION, t.momentum.1 * FRICTION);
            if t.momentum.0.hypot(t.momentum.1) < 0.2 {
                t.momentum = (0.0, 0.0);
            }
        }
        let moving = t.active || t.momentum != (0.0, 0.0);
        t.frac.0 += d.0;
        t.frac.1 += d.1;
        let whole = (t.frac.0.trunc(), t.frac.1.trunc());
        t.frac.0 -= whole.0;
        t.frac.1 -= whole.1;
        // bez zpravy o zvednuti prstu (jiny system) se dotyk ukonci po chvili bez pohybu
        let stale = t.active && t.idle > 30;
        if moving {
            self.quiet = 0;
        }
        if stale {
            self.touch_end();
        }
        (whole.0 as i32, whole.1 as i32)
    }

    fn hide_zones(&mut self) {
        self.quiet = 0;
        self.zones = 0.0;
        self.vx = [0; 20];
        self.vy = [0; 20];
    }

    /// Kolecko: posun o `dx`, `dy` bodu stranky (dojede plynule v [`Self::step`], bez setrvacnosti).
    pub fn wheel(&mut self, dx: f64, dy: f64) {
        self.pending.0 += dx;
        self.pending.1 += dy;
        self.touch.momentum = (0.0, 0.0);
        self.quiet = 0;
        // kolecko ma prednost: zony hned zmizi a rozjety autoscroll se zastavi
        self.zones = 0.0;
        self.vx = [0; 20];
        self.vy = [0; 20];
    }

    pub fn key(&mut self, dy: i32) {
        Self::push(&mut self.vy, self.cur, 8, if dy < 0 { -1 } else { 1 }, false);
    }

    /// Vyska vyrezu v bodech stranky: original 464 (0x1D0), vyssi okno vic. Posouva dolni zonu
    /// a konec stranky; poloha se hned orizne, kdyz se okno zvetsi na konci stranky.
    pub fn set_view_height(&mut self, h: i32, page_rows: i32) {
        // nizsi nez original jen u velmi sirokeho okna (mobil na sirku); zony 0x50 nahore
        // i dole se stale vejdou
        self.view_h = h.max(200);
        self.y = self.y.min((page_rows * 16 - self.view_h - 1).max(0));
    }

    /// Vyska vyrezu v bodech stranky.
    #[must_use]
    pub fn view_height(&self) -> i32 {
        self.view_h
    }

    /// Sipka doleva / doprava (misto bocnich zon originalu), stejny impulz jako bocni zona naplno.
    pub fn key_x(&mut self, dx: i32) {
        Self::push(&mut self.vx, self.cur, 8, if dx < 0 { -1 } else { 1 }, true);
    }

    /// Jeden krok logiky s drzenym vstupem (sipky, mys); vraci silu narazu v tomto kroku.
    pub fn input_step(&mut self, held: &Held, page_rows: i32) -> u32 {
        if held.keys.0 {
            self.key(-1);
        }
        if held.keys_x.0 {
            self.key_x(-1);
        }
        if held.keys_x.1 {
            self.key_x(1);
        }
        if held.keys.1 {
            self.key(1);
        }
        self.step(held.mouse, page_rows);
        self.take_crash()
    }

    /// Nastane naraz v pristich `horizon` krocich, kdyz se vstup nezmeni? Vraci (za kolik kroku,
    /// sila). Fyzika scrollu je deterministicka (kolecko, setrvacnost, zony, sipky), takze
    /// predpoved nanecisto na kopii plati, dokud uzivatel nezmeni vstup.
    #[must_use]
    pub fn crash_ahead(&self, held: &Held, page_rows: i32, horizon: usize) -> Option<(usize, u32)> {
        let mut s = self.clone();
        (1..=horizon).find_map(|j| {
            let c = s.input_step(held, page_rows);
            (c > 0).then_some((j, c))
        })
    }
}

/// Vstup drzeny behem kroku logiky (pro krok i pro predpoved narazu).
#[derive(Debug, Clone, Copy, Default)]
pub struct Held {
    pub mouse: Option<(i32, i32)>,
    /// Sipky nahoru, dolu.
    pub keys: (bool, bool),
    /// Sipky doleva, doprava.
    pub keys_x: (bool, bool),
}

/// Zvuk narazu soucasne s obrazem i pres vystup se zpozdenim (bluetooth sluchatka maji kolem
/// 200 ms, original na Sound Blasteru temer nic). Zvuk se pusti o `lead` kroku dopredu podle
/// predpovedi (`OldScroll::crash_ahead`) a skutecny naraz ho pak uz nepusti znovu. Naraz, ktery
/// predpovedet neslo (zmena vstupu, tah prsty do kraje), zazni hned jako drive.
#[derive(Debug, Clone, Default)]
pub struct CrashSync {
    /// Predstih v krocich logiky (0 = bez predpovedi).
    pub lead: usize,
    /// Ohlaseny (uz zazneny) naraz: za kolik kroku ma nastat.
    announced: Option<i32>,
}

impl CrashSync {
    /// Odchylka skutecneho narazu od ohlaseneho (kroky), ktera se jeste povazuje za tentyz naraz.
    const SLACK: i32 = 3;

    /// Po kroku logiky: `real` = sila skutecneho narazu v tomto kroku, `ahead` = predpoved
    /// (vola se jen kdyz `wants_prediction`). Vraci silu zvuku, ktery se ma pustit ted.
    pub fn after_step(&mut self, real: u32, ahead: Option<(usize, u32)>) -> Option<u32> {
        let mut play = None;
        if let Some(n) = &mut self.announced {
            *n -= 1;
            if real > 0 && *n <= Self::SLACK {
                // tentyz naraz, zvuk uz zaznel
                self.announced = None;
            } else if *n < -Self::SLACK {
                // predpovezeny naraz nenastal (uzivatel zmenil vstup)
                self.announced = None;
            }
        } else if real > 0 {
            play = Some(real);
        }
        if self.announced.is_none()
            && play.is_none()
            && let Some((j, c)) = ahead.filter(|&(j, _)| j <= self.lead)
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            {
                self.announced = Some(j as i32);
            }
            play = Some(c);
        }
        play
    }

    /// Ma smysl pocitat predpoved (je predstih a nic neni ohlaseno)?
    #[must_use]
    pub fn wants_prediction(&self) -> bool {
        self.lead > 0 && self.announced.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prvni bajty textury `b` tak, jak ji originalni kod c. 3 vygeneroval v emulaci (`0x6D00`).
    #[test]
    fn vlnky_jako_original() {
        assert_eq!(generate_weave()[..12], [33, 34, 34, 35, 36, 37, 37, 36, 35, 35, 35, 35]);
    }

    /// Kolecko: zub dojede presne a plynule, na kraji se zastavi.
    #[test]
    fn kolecko_dojede() {
        let mut s = OldScroll::default();
        s.wheel(0.0, 112.0);
        let mut prev = 0;
        for _ in 0..60 {
            s.step(None, 200);
            assert!(s.y - prev <= 56, "skok {} je moc velky", s.y - prev);
            prev = s.y;
        }
        assert_eq!(s.y, 112);
        s.wheel(0.0, -500.0);
        for _ in 0..60 {
            s.step(None, 200);
        }
        assert_eq!(s.y, 0);
        s.wheel(0.0, 10.0);
        for _ in 0..60 {
            s.step(None, 200);
        }
        assert_eq!(s.y, 10, "zbytek z narazu na kraj se nema prenaset");
    }

    /// Prvni radek dolni zony: pomaly mekky nabeh, hloubeji originalni rychlost.
    #[test]
    fn mekky_nabeh_zony() {
        let rychlost = |my: i32| {
            let mut s = OldScroll::default();
            for _ in 0..120 {
                s.step(Some((180, my)), 400);
            }
            f64::from(s.y) / 120.0
        };
        let kraj = rychlost(0x180 + 1);
        assert!((0.3..0.6).contains(&kraj), "na kraji zony {kraj}");
        assert!(rychlost(0x180 + 8) > kraj);
        // original hluboko v zone (sila 8): ustalene 2+1+1+1+1 = 6 bodu za snimek
        assert!(rychlost(0x180 + 70) > 5.0, "hluboko v zone jako original");
    }

    /// Touchpad: po zvednuti prstu stranka dojede a postupne zastavi.
    #[test]
    fn touchpad_dojizdi() {
        let mut s = OldScroll::default();
        for _ in 0..10 {
            s.touch(0.0, 10.0);
            s.step(None, 500);
        }
        assert_eq!(s.y, 100);
        s.touch_end();
        let mut kroky = Vec::new();
        for _ in 0..300 {
            let y = s.y;
            s.step(None, 500);
            kroky.push(s.y - y);
        }
        assert!(kroky[0] >= 9, "{kroky:?}");
        assert!(kroky.windows(2).all(|w| w[1] <= w[0] + 1), "ma brzdit: {kroky:?}");
        assert_eq!(*kroky.last().unwrap(), 0);
        // celkova draha zhruba v / (1 - treni) = 10 / 0,033 = 300 bodu
        assert!((250..=320).contains(&(s.y - 100)), "{}", s.y);
        // prst v klidu, pak zvednuti: zadne dojizdeni
        let mut s = OldScroll::default();
        s.touch(0.0, 20.0);
        for _ in 0..10 {
            s.step(None, 500);
        }
        let y = s.y;
        s.touch_end();
        s.step(None, 500);
        assert_eq!(s.y, y);
    }

    /// Po dojeti kolecka a prijezdu zon se scroll zastavi (aplikace pak nekresli).
    #[test]
    fn klid_po_dojeti() {
        let mut s = OldScroll::default();
        assert!(!s.is_moving());
        s.wheel(0.0, 112.0);
        assert!(s.is_moving());
        for _ in 0..200 {
            s.step(None, 200);
        }
        assert!(!s.is_moving(), "po dojeti a navratu zon je klid");
        // kurzor v zone na konci stranky: impulzy jsou, ale stranka se nehybe -> klid
        s.wheel(0.0, 10_000.0);
        for _ in 0..300 {
            s.step(Some((180, 463)), 200);
        }
        assert!(!s.is_moving(), "na kraji stranky se uz nic nehybe");
        // kurzor v zone uprostred stranky: jede
        s.wheel(0.0, -1000.0);
        for _ in 0..300 {
            s.step(None, 200);
        }
        s.step(Some((180, 463)), 200);
        assert!(s.is_moving());
    }

    /// Pohyb prstu je videt hned (pred krokem logiky), po kroku je zapocitany v poloze.
    #[test]
    fn prsty_hned() {
        let mut s = OldScroll::default();
        s.touch(0.0, 7.0);
        assert_eq!(s.pending_touch(), (0.0, 7.0));
        s.step(None, 200);
        assert_eq!(s.y, 7);
        assert_eq!(s.pending_touch(), (0.0, 0.0));
        s.touch_end();
        assert_eq!(s.pending_touch(), (0.0, 0.0));
    }

    /// Zvuk narazu dopredu: pri predstihu 10 kroku zazni drive, nez stranka do kraje dojede,
    /// a skutecny naraz ho nepusti podruhe. Bez predstihu zazni presne v kroku narazu.
    #[test]
    fn naraz_dopredu() {
        let run = |lead: usize| {
            let held = Held::default();
            let mut s = OldScroll::default();
            s.wheel(0.0, 600.0);
            for _ in 0..200 {
                s.input_step(&held, 200);
            }
            s.wheel(0.0, -1000.0);
            let mut sync = CrashSync { lead, ..CrashSync::default() };
            let (mut sounds, mut real_at) = (Vec::new(), None);
            for i in 0..200 {
                let real = s.input_step(&held, 200);
                if real > 0 && real_at.is_none() {
                    real_at = Some(i);
                }
                let ahead = sync.wants_prediction().then(|| s.crash_ahead(&held, 200, sync.lead)).flatten();
                if let Some(c) = sync.after_step(real, ahead) {
                    sounds.push((i, c));
                }
            }
            (sounds, real_at)
        };
        // kolecko dolu a hned nahoru: naraz nahore
        let (sounds, real) = run(0);
        assert_eq!(sounds.len(), 1);
        assert_eq!(Some(sounds[0].0), real);
        let (sounds10, real10) = run(10);
        assert_eq!(real10, real, "predpoved nemeni pohyb");
        assert_eq!(sounds10.len(), 1, "zvuk jen jednou: {sounds10:?}");
        assert!(sounds10[0].0 < real.unwrap(), "zvuk drive nez naraz: {sounds10:?} {real:?}");
    }

    /// Vysoke okno: vyrez 700 bodu, dolni zona u spodniho okraje vyrezu, konec stranky driv.
    #[test]
    fn vyssi_vyrez() {
        let mut s = OldScroll::default();
        s.set_view_height(700, 200);
        // kurzor na puvodnim dolnim okraji (zona originalu) uz nescrolluje
        for _ in 0..50 {
            s.step(Some((180, 0x180 + 40)), 200);
        }
        assert_eq!(s.y, 0);
        for _ in 0..3000 {
            s.step(Some((180, 700 - 10)), 200);
        }
        assert_eq!(s.y, 200 * 16 - 700 - 1);
        // zmenseni okna nic neorizne, zvetseni na konci stranky ano
        s.set_view_height(800, 200);
        assert_eq!(s.y, 200 * 16 - 800 - 1);
    }

    /// Drzena sipka dolu az do konce stranky: s predstihem 11 kroku (bluetooth ~216 ms) zvuk
    /// zazni presne 11 kroku pred narazem, a jen jednou.
    #[test]
    fn naraz_dopredu_sipkou() {
        let held = Held { keys: (false, true), ..Held::default() };
        let mut s = OldScroll::default();
        let mut sync = CrashSync { lead: 11, ..CrashSync::default() };
        let (mut sounds, mut real_at) = (Vec::new(), None);
        for i in 0..2000 {
            let real = s.input_step(&held, 60);
            if real > 0 && real_at.is_none() {
                real_at = Some(i);
            }
            let ahead = sync.wants_prediction().then(|| s.crash_ahead(&held, 60, sync.lead)).flatten();
            if let Some(c) = sync.after_step(real, ahead) {
                sounds.push(i);
                assert!(c > 0);
            }
        }
        let real = real_at.expect("naraz dole");
        assert_eq!(sounds, vec![real - 11]);
    }

    /// Predpovezeny naraz, ktery nenastal: dalsi skutecny naraz zase zazni.
    #[test]
    fn predpoved_zrusena() {
        let mut sync = CrashSync { lead: 5, ..CrashSync::default() };
        assert_eq!(sync.after_step(0, Some((5, 20))), Some(20));
        for _ in 0..9 {
            assert_eq!(sync.after_step(0, None), None);
        }
        assert!(sync.wants_prediction());
        assert_eq!(sync.after_step(7, None), Some(7));
    }

    /// Naraz jako v Machine: jen pri prijezdu na kraj, s odrazem, ktery se vrati.
    #[test]
    fn naraz_na_kraj() {
        let mut s = OldScroll::default();
        // nejdriv dolu doprostred stranky (zony mimo hru: zadna mys), pak prudce nahoru
        s.wheel(0.0, 300.0);
        for _ in 0..60 {
            s.step(None, 200);
        }
        assert_eq!(s.take_crash(), 0);
        s.wheel(0.0, -500.0);
        let mut crash = 0;
        let mut odraz = false;
        for _ in 0..60 {
            s.step(None, 200);
            crash += s.take_crash();
            odraz |= s.display().1 > 0.5;
        }
        assert!(crash >= 10, "naraz nahore: {crash}");
        assert!(odraz, "stranka se ma od kraje odrazit");
        assert!(s.display().1.abs() < 0.5, "a vratit");
        // na kraji uz stoji: dalsi tlaceni naraz nedela
        s.wheel(0.0, -50.0);
        for _ in 0..60 {
            s.step(None, 200);
        }
        assert_eq!(s.take_crash(), 0);
    }

    /// Kurzor dole: po kolecku se autoscroll chvili nehybe, pak se rozjede pozvolna.
    #[test]
    fn zony_po_kolecku() {
        let dole = Some((180, 463));
        let mut s = OldScroll::default();
        s.step(dole, 200);
        assert!(s.y > 0, "bez kolecka je to original: rozjede se hned");
        let mut s = OldScroll::default();
        s.wheel(0.0, 1.0);
        let mut pohyb = Vec::new();
        for _ in 0..90 {
            let y = s.y;
            s.step(dole, 200);
            pohyb.push(s.y - y);
        }
        // zony hned zmizi, klid, nez zase prijedou
        assert!(pohyb[1..24].iter().all(|&d| d == 0), "{pohyb:?}");
        assert!(pohyb[60..].iter().all(|&d| d > 0), "{pohyb:?}");
    }

    #[test]
    fn textura_v_rozsahu_prechodu() {
        let t = generate(1);
        assert!(t.iter().all(|b| (25..=40).contains(b)));
        let distinct = t.iter().collect::<std::collections::HashSet<_>>().len();
        assert!(distinct > 8, "textura ma byt pestra, ma {distinct} hodnot");
    }

    #[test]
    fn scroll_u_kraje_jede() {
        let mut s = OldScroll::default();
        for _ in 0..60 {
            s.step(Some((180, 460)), 200);
        }
        assert!(s.y > 50);
        for _ in 0..600 {
            s.step(Some((180, 460)), 200);
        }
        assert_eq!(s.y, 200 * 16 - 0x1D0 - 1);
        let mut s = OldScroll::default();
        s.step(Some((180, 232)), 200);
        assert_eq!((s.x, s.y), (START_X, 0), "uprostred stoji");
    }
}
