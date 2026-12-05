//! Platno stranky a prace s barvami.

/// 6bit-prevedena barva palety (8bit RGB).
pub type Rgb = [u8; 3];

/// Paleta 256 barev.
pub type Palette = [Rgb; 256];

/// Pixel `0xFFRRGGBB` (`0` = pruhledny, prosvita textura pozadi).
#[must_use]
pub fn rgb(c: Rgb) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]) | 0xFF00_0000
}

/// Prechod z `a` do `b`: krok `t` z `n`.
#[must_use]
pub fn mix(a: Rgb, b: Rgb, t: i32, n: i32) -> Rgb {
    let n = n.max(1);
    std::array::from_fn(|i| {
        let v = (i32::from(a[i]) * (n - t) + i32::from(b[i]) * t) / n;
        u8::try_from(v.clamp(0, 255)).unwrap_or(0)
    })
}

/// Barva textu: index palety nahore a dole (pismeno prechazi svisle).
pub type TextColor = (usize, usize);

/// Jednobarevny text.
#[must_use]
pub fn plain(i: usize) -> TextColor {
    (i, i)
}

/// Index zakladni palety: barva `c` (0 modra, 1 zelena, 2 cervena, 3 zluta, 4 bila, 5 azurova), jas `k` 1-4.
#[must_use]
pub fn shade(c: u8, k: i32) -> usize {
    1 + usize::from(c % 6) * 4 + usize::try_from(k.clamp(1, 4) - 1).unwrap_or(0)
}

/// Bitmapa stranky; zapisy mimo se tise ignoruji.
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Canvas {
    #[must_use]
    pub fn new(w: i32, h: i32) -> Self {
        #[allow(clippy::cast_sign_loss)]
        let px = vec![0; (w.max(0) * h.max(0)) as usize];
        Self { w, h, px }
    }

    pub fn put(&mut self, x: i32, y: i32, c: u32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            #[allow(clippy::cast_sign_loss)]
            let i = (y * self.w + x) as usize;
            self.px[i] = c;
        }
    }

    /// Plny obdelnik.
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, c);
            }
        }
    }

    /// Prvnich `rows` radku pixelu (zbytek platna se zahodi).
    #[must_use]
    pub fn into_rows(mut self, rows: i32) -> Vec<u32> {
        #[allow(clippy::cast_sign_loss)]
        self.px.truncate((self.w * rows.max(0)) as usize);
        self.px
    }
}
