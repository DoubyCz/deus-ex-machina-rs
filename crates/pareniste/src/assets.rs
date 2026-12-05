//! Soubory ze systemoveho `dm.dm` Machiny (fonty, obrazky, zvuky, kurzor).

use std::sync::Arc;

use machina_core::dm::Archive;
use machina_core::sound::{Sample, parse_any};
use machina_core::ximg;

use crate::shell::Pic;

pub const SYSTEM_DM: &[u8] = include_bytes!("../../../data/dm.dm");

pub fn system_file(name: &str) -> &'static [u8] {
    let a = Archive::parse(SYSTEM_DM).expect("data/dm.dm je platny DM");
    let e = a.find(name).unwrap_or_else(|| panic!("{name} chybi v dm.dm"));
    a.file(SYSTEM_DM, e)
}

pub fn system_header() -> (String, String) {
    let a = Archive::parse(SYSTEM_DM).expect("data/dm.dm je platny DM");
    (a.label, a.project)
}

/// PNG / JPEG ze systemoveho DM.
pub fn picture(name: &str) -> Option<Pic> {
    let img = image::load_from_memory(system_file(name)).ok()?.to_rgb8();
    let (w, h) = (i32::try_from(img.width()).ok()?, i32::try_from(img.height()).ok()?);
    let px = img.pixels().map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2])).collect();
    Some(Pic { w, h, px })
}

pub fn sound(name: &str) -> Option<Arc<Sample>> {
    parse_any(system_file(name)).map(Arc::new)
}

/// Kurzor Machiny `!MOUSE.X`: kresleny pro virtualni 1920x1440 (`MouseSetPointer(map, 3*640, 3*480)`),
/// na obrazovce 640x480 tedy zmenseny na tretinu. Vraci (sirka, vyska, pixely, 0 = pruhledne).
pub fn machina_cursor() -> Option<(i32, i32, Vec<Option<u32>>)> {
    let x = ximg::decode(system_file("!MOUSE.X"))?;
    let (w, h) = (i32::try_from(x.width / 3).ok()?, i32::try_from(x.height / 3).ok()?);
    let mut px = Vec::new();
    for yy in 0..h {
        for xx in 0..w {
            #[allow(clippy::cast_sign_loss)]
            let v = x.pixels[(yy * 3) as usize * x.width + (xx * 3) as usize];
            px.push((v != 0).then(|| {
                let c = x.palette[usize::from(v)];
                (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
            }));
        }
    }
    Some((w, h, px))
}
