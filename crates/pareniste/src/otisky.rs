//! Pojistka vzhledu: vsechny stranky cisel 1-4 se vysazi a jejich otisky se porovnaji s ulozenymi
//! v `otisky.txt`. Zmena, ktera nema menit vzhled, nesmi zmenit ani jeden otisk.
//!
//! Data cisel jsou komercni a v gitu nejsou: bez `CISLA_PARENISTE/rozbalene` se test preskoci.
//! Po zamerne zmene vzhledu (overene proti emulaci originalu) se otisky zapisou znovu:
//! `OTISKY_ZAPSAT=1 cargo test -p pareniste otisky`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use machina_core::par94::Issue;

use machina_core::viewer::build;

use crate::viewer::{GpuFrame, load_fonts, textures};

/// FNV-1a 64: staci na rozpoznani zmeny, bez zavislosti.
fn fnv(data: impl IntoIterator<Item = u8>, mut h: u64) -> u64 {
    for b in data {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Otisky vsech stranek nalezenych cisel: `c.N stranka` -> otisk pixelu a odkazu.
fn compute() -> Option<BTreeMap<String, String>> {
    let dir = root().join("CISLA_PARENISTE/rozbalene");
    let mut out = BTreeMap::new();
    for n in 1..=4 {
        let exe = dir.join(format!("PAR0{n}/PARENI0{n}.EXE"));
        let Some(issue) = crate::load_issue(&exe) else { continue };
        let fonts = load_fonts(&issue);
        let tex = textures(&issue, 1);
        for e in issue.entries.iter().filter(|e| Issue::is_page(e)) {
            let r = build(&issue, &fonts, &e.name, &tex, &[]);
            let mut h = fnv(r.pixels.iter().flat_map(|p| p.to_le_bytes()), 0xcbf2_9ce4_8422_2325);
            for l in &r.links {
                h = fnv(format!("{} {} {} {} {}", l.x, l.y, l.w, l.h, l.target).bytes(), h);
            }
            out.insert(format!("c.{n} {}", e.name), format!("{h:016x} {}x{}", r.width, r.height));
        }
    }
    (!out.is_empty()).then_some(out)
}

#[test]
fn otisky_stranek() {
    let Some(now) = compute() else {
        eprintln!("otisky: data cisel nejsou, test preskocen");
        return;
    };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/otisky.txt");
    let text = now.iter().fold(String::new(), |mut s, (k, v)| {
        let _ = writeln!(s, "{k} {v}");
        s
    });
    if std::env::var_os("OTISKY_ZAPSAT").is_some() {
        std::fs::write(&path, text).expect("zapis otisku");
        return;
    }
    let saved = std::fs::read_to_string(&path).expect("otisky.txt chybi: OTISKY_ZAPSAT=1 cargo test -p pareniste otisky");
    let changed: Vec<String> = text.lines().filter(|l| !saved.lines().any(|s| s == *l)).map(str::to_owned).collect();
    assert!(changed.is_empty(), "zmenilo se {} stranek, napr.: {:?}", changed.len(), &changed[..changed.len().min(5)]);
}

/// Cas slozeni jednoho snimku 1920x1200 (`cargo test --release -p pareniste snimek -- --ignored --nocapture`).
#[test]
#[ignore = "mereni, ne test"]
fn snimek_cas() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let v = crate::viewer::open(issue, "news", None);
    let (w, h) = (1920u32, 1200u32);
    let vp = crate::present::issue_viewport(w, h).0;
    let mut buf = vec![0u32; (w * h) as usize];
    let t = std::time::Instant::now();
    for _ in 0..100 {
        v.draw_scaled(&mut buf, w as usize, vp, None);
    }
    eprintln!("snimek {w}x{h}: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
}

/// GPU (Vulkan) skládá stejný obraz jako CPU cesta: stránka č. 3 `news` posunutá dolů i do strany,
/// s kurzorem (i v pásu vedle obrazovky a pod ní), v okně 1280x1024 (zvětšení není celé číslo),
/// širokém 1920x1080 (stránka i po stranách) a vysokém 800x1200 (víc řádků stránky).
#[test]
fn gpu_stejne_jako_cpu() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let Some(mut gpu) = machina_present::Presenter::headless() else {
        eprintln!("gpu: Vulkan neni, test preskocen");
        return;
    };
    let mut v = crate::viewer::open(issue, "news", None);
    let (px, pw, ph, tex, pal) = v.gpu_page();
    gpu.set_page(px, pw, ph);
    gpu.set_background(tex, pal);
    gpu.set_cursor(&v.cursor_pixels().expect("kurzor"), 8, 16);
    for (w, h) in [(1280u32, 1024u32), (1920, 1080), (800, 1200), (2400, 1080)] {
        let (vp, view_h) = crate::present::issue_viewport(w, h);
        v.set_view_height(view_h);
        v.jump(40, 777);
        for (jas, mouse) in [(256, (100, 120)), (100, (-30, 300)), (256, (200, view_h - 5))] {
            v.fixed_brightness = Some(jas);
            v.mouse = Some(mouse);
            let mut cpu = vec![0u32; (w * h) as usize];
            v.draw_scaled(&mut cpu, w as usize, vp, None);
            let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::Page, &v.gpu_frame((w, h), vp));
            let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "{w}x{h} jas {jas} mys {mouse:?}: GPU se lisi od CPU v {diff} pixelech");
        }
    }
}

/// Paralaxa: GPU = CPU i s pozadim jedoucim jinou rychlosti nez obsah; na posunute strance
/// se obraz od vypnute paralaxy lisi (pozadi jinde), na pocatku stranky ne.
#[test]
fn gpu_paralaxa() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let Some(mut gpu) = machina_present::Presenter::headless() else { return };
    let mut v = crate::viewer::open(issue, "news", None);
    v.fixed_brightness = Some(256);
    let (px, pw, ph, tex, pal) = v.gpu_page();
    gpu.set_page(px, pw, ph);
    gpu.set_background(tex, pal);
    let (w, h) = (1920u32, 1080u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    v.set_view_height(view_h);
    let draw = |v: &crate::viewer::Viewer| {
        let mut cpu = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut cpu, w as usize, vp, None);
        cpu
    };
    for (k, pos) in [(0.5, (76, 0)), (0.5, (40, 777)), (0.25, (130, 1501))] {
        v.jump(pos.0, pos.1);
        v.parallax = None;
        let plain = draw(&v);
        v.parallax = Some(k);
        let cpu = draw(&v);
        let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::Page, &v.gpu_frame((w, h), vp));
        let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
        assert_eq!(diff, 0, "paralaxa {k} {pos:?}: GPU se lisi od CPU v {diff} pixelech");
        let moved = cpu.iter().zip(&plain).filter(|(a, b)| a != b).count();
        if pos == (76, 0) {
            assert_eq!(moved, 0, "na pocatku stranky je pozadi stejne");
        } else {
            assert!(moved > 1000, "paralaxa {k} {pos:?}: pozadi se nepohnulo ({moved})");
        }
    }
}

/// Strankove prolinani: GPU = CPU v nekolika okamzicich pred prepnutim stranky i po nem, vpred
/// i zpet, s paralaxou. Na zacatku prechodu (k = 0) je obraz stejny jako bez prolinani,
/// uprostred se pozadi lisi (posun, rozmazani, prolnuti dvou pozadi).
#[test]
fn gpu_prolinani() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let Some(mut gpu) = machina_present::Presenter::headless() else { return };
    let (w, h) = (1600u32, 1000u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    for back in [false, true] {
        let mut v = crate::viewer::open(issue.clone(), "news", None);
        v.fixed_brightness = Some(256);
        v.parallax = Some(0.5);
        v.crossfade = true;
        v.set_view_height(view_h);
        v.jump(60, 500);
        v.fixed_sweep = Some((0.0, 256));
        let mut still = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut still, w as usize, vp, None);
        v.test_go("games", back, false);
        for (k, alpha, switch) in [(0.0, 256, false), (0.2, 160, false), (0.45, 20, false), (0.55, 40, true), (0.9, 230, false)] {
            if switch {
                v.test_go("games", back, true);
            }
            v.fixed_sweep = Some((k, alpha));
            // GPU: stranka a pozadi jako aplikace (`present_gpu`)
            let (px, pw, ph, tex, pal) = v.gpu_page();
            gpu.set_page(px, pw, ph);
            gpu.set_background(tex, pal);
            let (_, otex, opal) = v.sweep_layer().expect("prolinani bezi");
            gpu.set_other_background(otex, opal);
            let mut cpu = vec![0u32; (w * h) as usize];
            v.draw_scaled(&mut cpu, w as usize, vp, None);
            let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::Page, &v.gpu_frame((w, h), vp));
            let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "zpet {back} k {k}: GPU se lisi od CPU v {diff} pixelech");
            let changed = cpu.iter().zip(&still).filter(|(a, b)| a != b).count();
            if k == 0.0 {
                assert_eq!(changed, 0, "na zacatku prechodu je obraz jako v klidu");
            } else if (0.2..0.6).contains(&k) {
                assert!(changed > (w * h / 2) as usize, "zpet {back} k {k}: prolinani neni videt ({changed})");
            }
        }
    }
}

/// Cas sazby nejdelsich stranek (`cargo test --release -p pareniste sazba -- --ignored --nocapture`).
#[test]
#[ignore = "mereni, ne test"]
fn sazba_cas() {
    for (n, page) in [(4, "warcraft"), (3, "news"), (1, "alqadim"), (4, "title")] {
        let exe = root().join(format!("CISLA_PARENISTE/rozbalene/PAR0{n}/PARENI0{n}.EXE"));
        let Some(issue) = crate::load_issue(&exe) else { continue };
        let fonts = load_fonts(&issue);
        let tex = textures(&issue, 1);
        let t = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(build(&issue, &fonts, page, &tex, &[]));
        }
        eprintln!("sazba c.{n} {page}: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    }
}

/// GPU = CPU na vsech strankach vsech cisel (obrazky, palety, textury pozadi), nahore stranky
/// i posunute. Hlida i presnost deleni na GPU (kazdy 60. radek okna 1280x1024 byl o bod vedle).
#[test]
fn gpu_vsechny_stranky() {
    let Some(mut gpu) = machina_present::Presenter::headless() else { return };
    let (w, h) = (1280u32, 1024u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    let mut bad = Vec::new();
    for n in 1..=4 {
        let exe = root().join(format!("CISLA_PARENISTE/rozbalene/PAR0{n}/PARENI0{n}.EXE"));
        let Some(issue) = crate::load_issue(&exe) else { continue };
        let pages: Vec<String> = issue.entries.iter().filter(|e| Issue::is_page(e)).map(|e| e.name.clone()).collect();
        for page in pages {
            let Some(issue) = crate::load_issue(&exe) else { continue };
            let mut v = crate::viewer::open(issue, &page, None);
            v.fixed_brightness = Some(256);
            v.set_view_height(view_h);
            if page.len() % 2 == 1 {
                // polovina stranek posunuta (licha delka jmena), at se overi i scroll
                v.jump(23, 301);
            }
            let (px, pw, ph, tex, pal) = v.gpu_page();
            gpu.set_page(px, pw, ph);
            gpu.set_background(tex, pal);
            let mut cpu = vec![0u32; (w * h) as usize];
            v.draw_scaled(&mut cpu, w as usize, vp, None);
            let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::Page, &v.gpu_frame((w, h), vp));
            let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
            if diff > 0 {
                let i = cpu.iter().zip(&out).position(|(a, b)| a != b).unwrap_or(0);
                bad.push(format!("c.{n} {page}: {diff} px, napr. cpu {:06x} gpu {:06x}", cpu[i] & 0xFF_FFFF, out[i] & 0xFF_FFFF));
            }
        }
    }
    assert!(bad.is_empty(), "{} stranek se lisi: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}

/// MiniHelp nad strankou: GPU (stranka zustava na grafice, dialog jako prekryv, kurzor nad nim)
/// = CPU cesta (`draw_scaled` s dialogem) v celem okne (siroke 1366x768: stranka i po stranach).
/// Uvnitr obrazovky 4:3 navic presne jako puvodni skladani (`Viewer::frame` + dialog + kurzor
/// + zvetseni). Stranka posunuta a ztmavena, pod dialogem se stmivani nepouziva.
#[test]
fn gpu_minihelp_nad_strankou() {
    use crate::present::{dialog_overlay, issue_viewport, scale_nearest};
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR04/PARENI04.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let Some(mut gpu) = machina_present::Presenter::headless() else { return };
    let font = machina_core::fnfont::Font::parse(crate::assets::system_file("!14.FN")).expect("font");
    let mut v = crate::viewer::open(issue, "retrib", None);
    v.jump(31, 1450);
    v.fixed_brightness = Some(120);
    let (sw, sh) = (machina_core::par94page::SCREEN_W, machina_core::par94page::SCREEN_H);
    let mut d = crate::dialog::MenuDialog::help(&font, sw, sh, 0, false);
    let (w, h) = (1366u32, 768u32);
    let (vp, view_h) = issue_viewport(w, h);
    v.set_view_height(view_h);
    let (px, pw, ph, tex, pal) = v.gpu_page();
    gpu.set_page(px, pw, ph);
    gpu.set_background(tex, pal);
    gpu.set_cursor(&v.cursor_pixels().expect("kurzor"), 8, 16);
    for (sel, mouse) in [(0, (100, 200)), (3, (180, 250)), (1, (355, 460)), (2, (-40, 100))] {
        d.selected = sel;
        v.mouse = Some(mouse);
        let overlay = dialog_overlay(&d, sw, sh, &font);
        let mut cpu = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut cpu, w as usize, vp, Some(&overlay));
        gpu.set_overlay(&overlay, sw as u32, sh as u32);
        let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::PageUnderOverlay, &v.gpu_frame_still());
        // dialog na CPU nekdy zapise neco do horniho (nepouzivaneho) bajtu, porovnava se RGB
        let diff = cpu.iter().zip(&out).filter(|(a, b)| (*a ^ *b) & 0x00FF_FFFF != 0).count();
        assert_eq!(diff, 0, "vyber {sel}: GPU se lisi od CPU v {diff} pixelech");
        // uvnitr obrazovky jako puvodni skladani 360x464
        let mut f = v.frame(false);
        d.draw(&mut f, sw, sh, &font);
        v.draw_cursor(&mut f);
        let mut old = vec![0u32; (w * h) as usize];
        scale_nearest(&f, (sw, sh), &mut old, w, vp);
        let (ox, oy, vw, vh) = vp;
        let diff = (oy..oy + vh).flat_map(|y| (ox..ox + vw).map(move |x| (y * w + x) as usize)).filter(|&i| (cpu[i] ^ old[i]) & 0x00FF_FFFF != 0).count();
        assert_eq!(diff, 0, "vyber {sel}: obrazovka se lisi od puvodniho skladani v {diff} pixelech");
    }
}

/// Shell: GPU (obrazovka shellu jako prekryv, kurzor Machiny v shaderu) = CPU cesta.
/// Obrazovka shellu je tu umely vzor (shell potrebuje cele prostredi aplikace), kurzor skutecny.
#[test]
fn gpu_shell() {
    use crate::present::{draw_machina_cursor, scale_nearest, viewport};
    use crate::shell::{H, W};
    let Some(mut gpu) = machina_present::Presenter::headless() else { return };
    let Some(cur) = crate::assets::machina_cursor() else { return };
    #[allow(clippy::cast_sign_loss)]
    let screen: Vec<u32> = (0..W * H).map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0x00FF_FFFF).collect();
    let overlay: Vec<u32> = screen.iter().map(|p| p | 0xFF00_0000).collect();
    #[allow(clippy::cast_sign_loss)]
    gpu.set_overlay(&overlay, W as u32, H as u32);
    let px: Vec<u32> = cur.2.iter().map(|c| c.map_or(0, |c| c | 0xFF00_0000)).collect();
    #[allow(clippy::cast_sign_loss)]
    gpu.set_cursor(&px, cur.0 as u32, cur.1 as u32);
    for (w, h) in [(1920u32, 1200u32), (1000, 1000)] {
        let vp = viewport(w, h);
        for m in [(0, 0), (320, 240), (636, 477)] {
            let mut f = screen.clone();
            draw_machina_cursor(&mut f, (W, H), &cur, m);
            let mut cpu = vec![0u32; (w * h) as usize];
            scale_nearest(&f, (W, H), &mut cpu, w, vp);
            #[allow(clippy::cast_sign_loss)]
            let frame = machina_present::PageFrame { screen: (W as u32, H as u32), cursor: Some(m), ..Default::default() };
            let out = gpu.render_offscreen(w, h, vp, machina_present::Layer::Overlay, &frame);
            let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "{w}x{h} mys {m:?}: GPU se lisi od CPU v {diff} pixelech");
        }
    }
}

/// Pocet obrazku na kazde strance (`cargo test -p pareniste pocty_obrazku -- --ignored --nocapture`).
#[test]
#[ignore = "vypis"]
fn pocty_obrazku() {
    for n in 1..=4 {
        let exe = root().join(format!("CISLA_PARENISTE/rozbalene/PAR0{n}/PARENI0{n}.EXE"));
        let Some(issue) = crate::load_issue(&exe) else { continue };
        for e in issue.entries.iter().filter(|e| Issue::is_page(e)) {
            let page = machina_core::par94page::Page::parse(issue.file(e));
            let k = page.columns.iter().flat_map(|c| &c.items).filter(|i| matches!(i, machina_core::par94page::Item::Image { .. })).count();
            eprintln!("obrazku c.{n} {} {k}", e.name);
        }
    }
}

/// Nahled stranky v okne libovolne velikosti do PPM
/// (`NAHLED=/cesta cargo test --release -p pareniste nahled -- --ignored`).
#[test]
#[ignore = "nahled, ne test"]
fn nahled_okna() {
    let Some(dir) = std::env::var_os("NAHLED") else { return };
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR04/PARENI04.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let mut v = crate::viewer::open(issue, "retrib", None);
    v.fixed_brightness = Some(256);
    for (w, h) in [(1920u32, 1080u32), (700, 1100)] {
        let (vp, view_h) = crate::present::issue_viewport(w, h);
        v.set_view_height(view_h);
        v.jump(76, 1300);
        v.mouse = Some((-20, 200));
        let mut buf = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut buf, w as usize, vp, None);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for c in buf {
            ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        std::fs::write(PathBuf::from(&dir).join(format!("okno_{w}x{h}.ppm")), ppm).expect("zapis");
    }
}

/// Nahled strankoveho prolinani do PPM (`NAHLED=/cesta cargo test --release -p pareniste nahled_prolinani -- --ignored`).
#[test]
#[ignore = "nahled, ne test"]
fn nahled_prolinani() {
    let Some(dir) = std::env::var_os("NAHLED") else { return };
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let (w, h) = (1200u32, 900u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    let mut v = crate::viewer::open(issue, "news", None);
    v.fixed_brightness = Some(256);
    v.parallax = Some(0.5);
    v.crossfade = true;
    v.set_view_height(view_h);
    v.test_go("games", false, false);
    for (k, alpha, switch) in [(0.3, 110, false), (0.65, 90, true)] {
        if switch {
            v.test_go("games", false, true);
        }
        v.fixed_sweep = Some((k, alpha));
        let mut buf = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut buf, w as usize, vp, None);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for c in buf {
            ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        std::fs::write(PathBuf::from(&dir).join(format!("prolinani_{k}.ppm")), ppm).expect("zapis");
    }
}

/// Prubeh prolinani vpred a zpet po malych krocich: zmena obrazu mezi kroky (skok = spicka)
/// a smer pohybu pozadi (`cargo test --release -p pareniste prubeh_prolinani -- --ignored --nocapture`).
#[test]
#[ignore = "mereni"]
fn prubeh_prolinani() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let (w, h) = (800u32, 600u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    let draw = |v: &crate::viewer::Viewer| {
        let mut b = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut b, w as usize, vp, None);
        b
    };
    // posun radku y mezi snimky: o kolik pixelu doprava se nejlepe kryje (smer pohybu)
    let shift = |a: &[u32], b: &[u32], y: usize| {
        let row = |f: &[u32]| f[y * w as usize..(y + 1) * w as usize].to_vec();
        let (ra, rb) = (row(a), row(b));
        (-60i32..=60).min_by_key(|&d| (100..700).filter(|&x| ra[x] != rb[(x as i32 + d) as usize]).count()).unwrap_or(0)
    };
    for back in [false, true] {
        let mut v = crate::viewer::open(issue.clone(), "menu", None);
        v.fixed_brightness = Some(256);
        v.parallax = Some(0.5);
        v.crossfade = true;
        v.set_view_height(view_h);
        v.test_go("title", back, false);
        let mut prev: Option<Vec<u32>> = None;
        let mut line = String::new();
        for i in 0..=20 {
            let k = f64::from(i) / 20.0;
            if i == 10 {
                v.test_go("title", back, true);
            }
            v.fixed_sweep = Some((k, 256));
            let f = draw(&v);
            if let Some(p) = &prev {
                let d = f.iter().zip(p).filter(|(a, b)| a != b).count() * 100 / f.len();
                line += &format!(" k{k:.2}:{d}%/{:+}", shift(p, &f, 590));
            }
            prev = Some(f);
        }
        eprintln!("{} {line}", if back { "zpet" } else { "vpred" });
        // pas snimku do PPM (NAHLED=slozka): k = 0, 0.15, .. 0.9
        if let Some(dir) = std::env::var_os("NAHLED") {
            let mut v = crate::viewer::open(issue.clone(), "menu", None);
            v.fixed_brightness = Some(256);
            v.parallax = Some(0.5);
            v.crossfade = true;
            v.set_view_height(view_h);
            v.test_go("news", back, false);
            let ks = [0.0, 0.15, 0.3, 0.45, 0.6, 0.75, 0.9];
            let (sw, sh) = (w / 2, h / 2);
            let mut strip = vec![0u32; (sw * sh) as usize * ks.len()];
            for (n, &k) in ks.iter().enumerate() {
                if k > 0.5 && v.page_name() != "news" {
                    v.test_go("news", back, true);
                }
                v.fixed_sweep = Some((k, 256 - (k * 2.0 - 1.0).abs().mul_add(-256.0, 256.0) as u32));
                let f = draw(&v);
                for y in 0..sh as usize {
                    for x in 0..sw as usize {
                        strip[y * sw as usize * ks.len() + n * sw as usize + x] = f[y * 2 * w as usize + x * 2];
                    }
                }
            }
            let tw = sw as usize * ks.len();
            let mut ppm = format!("P6\n{tw} {sh}\n255\n").into_bytes();
            for c in strip {
                ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
            }
            std::fs::write(PathBuf::from(&dir).join(format!("pas_{}.ppm", if back { "zpet" } else { "vpred" })), ppm).expect("zapis");
        }
    }
}

/// Vysoky displej: kratka stranka je svisle uprostred a nescrolluje se; po navratu z ni ma dlouha
/// stranka stejny vyhled jako predtim (drive se vyska vyhledu pri prechodu ztratila a na konec
/// dlouhe stranky se "prilepilo" prazdne misto).
#[test]
fn vysoky_displej_kratka_stranka() {
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR03/PARENI03.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let mut v = crate::viewer::open(issue, "theme", None);
    v.set_view_height(1400);
    assert_eq!(v.pad_y(), 0, "dlouha stranka zacina nahore");
    v.test_go("credits", false, true);
    assert_eq!(v.pad_y(), (1400 - 464) / 2, "kratka stranka uprostred");
    v.test_go("theme", true, true);
    assert_eq!(v.page_name(), "theme");
    assert_eq!(v.pad_y(), 0);
    // vyhled zustal 1400 (bez noveho set_view_height): konec stranky je 4000 - 1400 - 1, ne vic
    v.jump(76, 100_000);
    let (_, y_end) = v.smooth_scroll();
    assert!(y_end <= f64::from(4000 - 1400 - 1), "za konec stranky: {y_end}");
}

/// Prazdne misto pod obsahem: konec stranky podle hlavicky (rows*16) proti poslednimu radku
/// s obsahem (`cargo test --release -p pareniste prazdno -- --ignored --nocapture`).
#[test]
#[ignore = "mereni"]
fn prazdno_pod_obsahem() {
    for n in 1..=4 {
        let exe = root().join(format!("CISLA_PARENISTE/rozbalene/PAR0{n}/PARENI0{n}.EXE"));
        let Some(issue) = crate::load_issue(&exe) else { continue };
        let fonts = load_fonts(&issue);
        let tex = textures(&issue, 1);
        let mut v: Vec<(i32, String, i32, i32)> = Vec::new();
        for e in issue.entries.iter().filter(|e| Issue::is_page(e)) {
            let r = build(&issue, &fonts, &e.name, &tex, &[]);
            let w = r.width as usize;
            let last = r.pixels.chunks(w).rposition(|row| row.iter().any(|&p| p != 0)).map_or(0, |y| y as i32 + 1);
            v.push((r.rows * 16 - last, e.name.clone(), r.rows * 16, last));
        }
        v.sort();
        let gaps: Vec<i32> = v.iter().map(|x| x.0).collect();
        let med = gaps[gaps.len() / 2];
        eprintln!("c.{n}: {} stranek, prazdno pod obsahem median {med} bodu, max {:?}", v.len(), v.last().map(|x| (&x.1, x.0, x.2, x.3)));
        for x in v.iter().filter(|x| x.1.starts_with("rec") || x.1 == "news" || x.1 == "retrib").take(6) {
            eprintln!("   {} konec {} obsah do {} prazdno {}", x.1, x.2, x.3, x.0);
        }
    }
}

/// Zvetseni obrazku: klik na obrazek ho animovane zvetsi pres obrazovku (stranka zustava),
/// dalsi klik ho vrati; GPU = CPU v kazde fazi.
#[test]
fn zvetseni_obrazku() {
    use crate::viewer::{Button, GpuFrame};
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR04/PARENI04.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let gpu = machina_present::Presenter::headless();
    let (w, h) = (1200u32, 900u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    let mut v = crate::viewer::open(issue, "retrib", None);
    v.fixed_brightness = Some(256);
    v.set_view_height(view_h);
    let r = *v.page_images().first().expect("retrib ma obrazky");
    v.tick(0.0);
    v.mouse = Some((r.x + r.w / 2 - 76, r.y + r.h / 2));
    v.click(Button::Left, 1000.0);
    assert!(v.zoomed(), "klik na obrazek ho zvetsi");
    let mut gpu = gpu;
    if let Some(g) = &mut gpu {
        let (px, pw, ph, tex, pal) = v.gpu_page();
        g.set_page(px, pw, ph);
        g.set_background(tex, pal);
        g.set_cursor(&v.cursor_pixels().expect("kurzor"), 8, 16);
    }
    for (t, cekej) in [(1150.0, "polovina"), (1400.0, "cele"), (1650.0, "zpet")] {
        if t > 1500.0 && !v.zoom_frame((w, h), vp).is_some_and(|z| z.dim > 0) {
            v.click(Button::Left, 1500.0);
        }
        v.tick(t);
        let z = v.zoom_frame((w, h), vp).expect("zvetseni bezi");
        if cekej == "cele" {
            assert!(z.dst.2 == w as i32 || z.dst.3 == h as i32, "pres celou sirku nebo vysku: {z:?}");
            assert_eq!(z.dim, 0, "zbytek cerny");
        }
        if let Some(g) = &mut gpu {
            let mut cpu = vec![0u32; (w * h) as usize];
            v.draw_scaled(&mut cpu, w as usize, vp, None);
            let out = g.render_offscreen(w, h, vp, machina_present::Layer::Page, &v.gpu_frame((w, h), vp));
            let diff = cpu.iter().zip(&out).filter(|(a, b)| a != b).count();
            if diff > 0 {
                let idx: Vec<usize> = cpu.iter().zip(&out).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
                let i = idx[0];
                eprintln!("{cekej} z={z:?} prvni ({},{}) cpu {:06x} gpu {:06x}; x {}..{} y {}..{}", i as u32 % w, i as u32 / w, cpu[i], out[i],
                    idx.iter().map(|&i| i as u32 % w).min().unwrap(), idx.iter().map(|&i| i as u32 % w).max().unwrap(),
                    idx.iter().map(|&i| i as u32 / w).min().unwrap(), idx.iter().map(|&i| i as u32 / w).max().unwrap());
            }
            assert_eq!(diff, 0, "{cekej}: GPU se lisi od CPU v {diff} pixelech");
        }
    }
    v.tick(2000.0);
    assert!(!v.zoomed(), "po zavreni dojede zpet a skonci");
    assert_eq!(v.page_name(), "retrib", "zvetseni nikam nenaviguje");
}

/// Nahled zvetseni obrazku do PPM (`NAHLED=/cesta cargo test --release -p pareniste nahled_zvetseni -- --ignored`).
#[test]
#[ignore = "nahled, ne test"]
fn nahled_zvetseni() {
    use crate::viewer::Button;
    let Some(dir) = std::env::var_os("NAHLED") else { return };
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR04/PARENI04.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let (w, h) = (1000u32, 750u32);
    let (vp, view_h) = crate::present::issue_viewport(w, h);
    let mut v = crate::viewer::open(issue, "retrib", None);
    v.fixed_brightness = Some(256);
    v.set_view_height(view_h);
    let r = v.page_images()[0];
    v.tick(0.0);
    v.mouse = Some((r.x + r.w / 2 - 76, r.y + r.h / 2));
    v.click(Button::Left, 1000.0);
    v.mouse = None;
    for t in [1150.0, 1400.0] {
        v.tick(t);
        let mut buf = vec![0u32; (w * h) as usize];
        v.draw_scaled(&mut buf, w as usize, vp, None);
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for c in buf {
            ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        std::fs::write(PathBuf::from(&dir).join(format!("zoom_{t}.ppm")), ppm).expect("zapis");
    }
}

/// Klik na obrazek behem dojezdu stranky dojezd zastavi: po zavreni obrazku stranka stoji
/// tam, kde byla pri kliknuti.
#[test]
fn zvetseni_zastavi_dojezd() {
    use crate::viewer::Button;
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR04/PARENI04.EXE");
    let Some(issue) = crate::load_issue(&exe) else { return };
    let mut v = crate::viewer::open(issue, "retrib", None);
    v.tick(0.0);
    let r = *v.page_images().get(1).expect("retrib ma dva obrazky");
    // touchpad: rychly tah dolu a pusteni, stranka dojizdi setrvacnosti
    let mut t = 0.0;
    for _ in 0..6 {
        t += 16.6;
        v.touch(0.0, 25.0, false);
        v.tick(t);
    }
    v.touch(0.0, 0.0, true);
    t += 16.6;
    v.tick(t);
    assert!(v.is_active(), "stranka dojizdi");
    let (sx, sy) = v.still_scroll();
    // mys na obrazek (y obrazovky = y stranky - scroll)
    #[allow(clippy::cast_possible_truncation)]
    let my = (r.y + r.h / 2 - sy as i32).clamp(100, 300);
    #[allow(clippy::cast_possible_truncation)]
    let mx = r.x + r.w / 2 - sx as i32;
    v.mouse = Some((mx, my));
    v.click(Button::Left, t);
    assert!(v.zoomed(), "klik na obrazek");
    let pri_kliku = v.still_scroll();
    v.tick(t + 3000.0);
    v.click(Button::Left, t + 3000.0);
    v.mouse = None;
    v.tick(t + 3500.0);
    assert!(!v.zoomed());
    // dost dlouho na to, aby dojezd i navrat okrajovych zon (po touchpadu) skoncil
    for k in 1..240 {
        v.tick(t + 3500.0 + f64::from(k) * 16.6);
        assert_eq!(v.still_scroll(), pri_kliku, "po zavreni obrazku stranka nedojizdi");
    }
    assert!(!v.is_active(), "a nic se nehybe");
}

/// Chybejici nebo kratky `.DAT` se hlasi (c. 3 a 4 ho potrebuji), cisla 1 a 2 ho nemaji.
#[test]
fn kontrola_dat() {
    let dir = root().join("CISLA_PARENISTE/rozbalene");
    let Ok(exe3) = std::fs::read(dir.join("PAR03/PARENI03.EXE")) else { return };
    let Ok(dat3) = std::fs::read(dir.join("PAR03/PARENI03.DAT")) else { return };
    let mut i = machina_core::par94::Issue::parse(exe3).expect("c. 3");
    assert!(i.needs_dat());
    assert!(i.dat_problem().is_some(), "bez .DAT");
    i.attach_dat(dat3[..1000].to_vec());
    assert!(i.dat_problem().is_some(), "kratky .DAT");
    i.attach_dat(dat3);
    assert_eq!(i.dat_problem(), None);
    for n in [1, 2] {
        let Some(i) = crate::load_issue(&dir.join(format!("PAR0{n}/PARENI0{n}.EXE"))) else { continue };
        assert!(!i.needs_dat() && i.dat_problem().is_none(), "c. {n} .DAT nepotrebuje");
    }
    // c. 4 ho ma taky, vedle EXE je
    if let Some(i) = crate::load_issue(&dir.join("PAR04/PARENI04.EXE")) {
        assert!(i.needs_dat() && i.dat_problem().is_none(), "c. 4 s .DAT");
    }
}

/// Nastaveni c. 1 z puvodniho (nikdy nespusteneho) EXE: OK projde jen s volbou v obou dvojicich
/// (jako original), pak se jde na titulku.
#[test]
fn setup_c1_ok() {
    use crate::viewer::Button;
    let exe = root().join("CISLA_PARENISTE/rozbalene/PAR01/PARENI01.EXE");
    let Ok(mut data) = std::fs::read(&exe) else { return };
    data[0x1A] = 0; // bajt nastaveni jako v distribuci: ptat se
    let issue = machina_core::par94::Issue::parse(data).expect("c. 1");
    assert!(issue.ask_setup());
    let start = machina_core::viewer::start_page(&issue, issue.menu_mode());
    assert_eq!(start, "setup");
    let mut v = crate::viewer::open(issue, &start, None);
    v.tick(0.0);
    let boxy: Vec<_> = v.page_checkboxes().to_vec();
    eprintln!("zaskrtavatka: {:?}", boxy.iter().map(|c| (c.x, c.y, c.w, c.h)).collect::<Vec<_>>());
    let mut t = 100.0;
    let mut klik = |v: &mut crate::viewer::Viewer, i: usize| {
        let c = &boxy[i];
        v.mouse = Some((c.x + c.w / 2 - 76, c.y + c.h / 2));
        v.click(Button::Left, t);
        t += 2000.0;
        v.tick(t);
    };
    let posledni = boxy.len() - 1;
    klik(&mut v, posledni);
    assert_eq!(v.page_name(), "setup", "OK bez volby neprojde");
    klik(&mut v, 0);
    klik(&mut v, 2);
    klik(&mut v, posledni);
    assert_ne!(v.page_name(), "setup", "OK s volbou projde");
}
