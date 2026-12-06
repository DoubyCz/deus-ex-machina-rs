//! Deus ex Machina pro rana cisla Pareniste.
//!
//! pareniste [slozka_s_cisly | PARENIxx.EXE ...] [--rada | --menu]
//! pareniste --dump cesta/PARENIxx.EXE stranka vystup.ppm   (cela vysazena stranka do souboru)
//!
//! Po startu shell Machiny s tlacitky nalezenych cisel (P1, P2, ...). V cisle ovladani jako
//! v originale (stub c. 1): kurzor u kraje obrazovky = scroll, leve tlacitko = odkaz nebo dalsi
//! stranka, prave = zpet. Esc nebo prostredni tlacitko = zpet do shellu (jako v Machine).

mod app;
mod assets;
mod audio;
mod dialog;
mod framestats;
mod present;
mod shell;
mod viewer;
#[cfg(test)]
mod otisky;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use machina_core::fnfont::Font;
use machina_core::par94::Issue;
use machina_core::par94page::{ImagePalettes, SCREEN_H, SCREEN_W};
use machina_core::par94tex;
use winit::event_loop::EventLoop;

use app::{App, Screen, Sounds};
use dialog::MenuDialog;
use shell::{Pic, Project, Shell};
use viewer::{background_rgb, load_fonts, title_page};

/// Bez argumentu se cisla hledaji v aktualni slozce a jejich podslozkach do teto hloubky
/// (cisla byvaji rozbalena po slozkach `PAR01`, `PAR02`, ...; cele home se neprohledava).
const SEARCH_DEPTH: u32 = 3;

/// Jedno nalezene cislo.
struct IssueEntry {
    issue: Issue,
    number: u32,
}

/// Najde `PARENIxx.EXE` ve slozce (rekurzivne) nebo vezme primo zadane soubory.
fn discover(args: &[&String]) -> Vec<IssueEntry> {
    fn number(p: &Path) -> Option<u32> {
        let n = p.file_name()?.to_str()?.to_ascii_uppercase();
        n.strip_prefix("PARENI")?.strip_suffix(".EXE")?.parse().ok()
    }
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, out, depth - 1);
                }
            } else if number(&p).is_some() {
                out.push(p);
            }
        }
    }
    let mut paths = Vec::new();
    if args.is_empty() {
        walk(Path::new("."), &mut paths, SEARCH_DEPTH);
    }
    for a in args {
        let p = Path::new(a.as_str());
        if p.is_dir() { walk(p, &mut paths, SEARCH_DEPTH) } else { paths.push(p.to_path_buf()) }
    }
    let mut found: Vec<IssueEntry> = paths
        .iter()
        .filter_map(|p| {
            let mut issue = load_issue(p);
            if let Some(problem) = issue.as_ref().and_then(Issue::dat_problem) {
                eprintln!("{}: {problem}, přeskakuji", p.display());
                issue = None;
            } else if issue.is_none() {
                if p.exists() {
                    eprintln!("{}: není to číslo diskmagu (nenašel jsem tabulku souborů), přeskakuji", p.display());
                } else {
                    eprintln!("{}: soubor neexistuje", p.display());
                }
            }
            Some(IssueEntry { issue: issue?, number: number(p).unwrap_or(0) })
        })
        .collect();
    found.sort_by_key(|e| e.number);
    found
}

/// Nahled 133x100 jako `thumbs\popisek` v Machine (`SUPP.PAS`: `ResizeBoxCopy(..., 133, 100)`),
/// tady z uvodni obrazovky cisla.
fn thumbnail(issue: &Issue, force_mode: Option<bool>) -> Pic {
    let menu_mode = force_mode.unwrap_or_else(|| issue.menu_mode());
    let v = viewer::open(issue.clone(), &title_page(issue, menu_mode), force_mode);
    let f = v.frame(false);
    let (w, h) = (133, 100);
    let px = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            #[allow(clippy::cast_sign_loss)]
            f[((y * SCREEN_H / h) * SCREEN_W + x * SCREEN_W / w) as usize]
        })
        .collect();
    Pic { w, h, px }
}

/// Nacte `PARENIxx.EXE` a pripadny `PARENIxx.DAT` vedle nej (c. 3 v nem ma cast obrazku).
fn load_issue(exe: &Path) -> Option<Issue> {
    let mut issue = Issue::parse(std::fs::read(exe).ok()?)?;
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let stem = exe.file_stem()?.to_str()?.to_ascii_uppercase();
    let dat = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_uppercase() == format!("{stem}.DAT"))
    });
    if let Some(d) = dat.and_then(|d| std::fs::read(d).ok()) {
        issue.attach_dat(d);
    }
    Some(issue)
}

fn dump(path: &str, page: &str, out: &str) {
    let issue = load_issue(Path::new(path)).unwrap_or_else(|| panic!("{path}: nenasel jsem tabulku souboru"));
    let texs = viewer::textures(&issue, 1);
    // PARENISTE_PALETA_PRI_OTEVRENI=1: obrazky v jedne palete jako original hned po otevreni
    // stranky (porovnani s vypisy emulace, `tools/re/all.sh`)
    let palettes = if std::env::var_os("PARENISTE_PALETA_PRI_OTEVRENI").is_some() { ImagePalettes::AsOpened } else { ImagePalettes::PerImage };
    let r = viewer::build_with(&issue, &load_fonts(&issue), page, &texs, &[], palettes);
    let tex = texs.get(r.texture);
    let bg = background_rgb(&issue, &r);
    let mut ppm = format!("P6\n{} {}\n255\n", r.width, r.height).into_bytes();
    for (i, &c) in r.pixels.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let (x, y) = ((i % r.width as usize) as i32, (i / r.width as usize) as i32);
        let c = if c == 0 { bg[usize::from(par94tex::at(tex, x, y))] } else { c };
        ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    std::fs::write(out, ppm).expect("zapis");
    // maska popredi pro porovnani s originalem (tools/par94cmp.py): 1 = obsah stranky
    let mut m = Vec::with_capacity(r.pixels.len() + 4);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    m.extend_from_slice(&[(r.width as u16).to_le_bytes(), (r.height as u16).to_le_bytes()].concat());
    m.extend(r.pixels.iter().map(|&c| u8::from(c != 0)));
    std::fs::write(format!("{out}.mask"), m).expect("zapis masky");
    // odkazy pro emulator (tools/par94emu.py --links): "x y w h cil" v souradnicich stranky
    let links: String = r.links.iter().map(|l| format!("{} {} {} {} {}\n", l.x, l.y, l.w, l.h, l.target)).collect();
    std::fs::write(format!("{out}.links"), links).expect("zapis odkazu");
    println!("{page}: {}x{}, {} odkazu", r.width, r.height, r.links.len());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, path, page, out] = args.as_slice()
        && flag == "--dump"
    {
        dump(path, page, out);
        return;
    }
    // --rada / --menu prepise "system prohlizeni" ulozeny v EXE (stranka setup)
    let force_mode = args.iter().find_map(|a| match a.as_str() {
        "--rada" => Some(false),
        "--menu" => Some(true),
        _ => None,
    });
    // hodnoty prepinacu (`--shell-ppm SOUBOR`, `--bench-scroll N`) nejsou cesty k cislum
    let values: Vec<&String> = args
        .windows(2)
        .filter(|w| ["--shell-ppm", "--okno", "--bench-scroll", "--bench-idle", "--bench-shell", "--bench-help"].contains(&w[0].as_str()))
        .map(|w| &w[1])
        .collect();
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--") && !values.contains(a)).collect();
    let issues = discover(&paths);
    if issues.is_empty() {
        if paths.is_empty() {
            eprintln!("Nebyl zadán zdrojový DM ani EXE soubor diskmagu a v aktuální složce žádný není, není co prohlížet.");
        } else {
            eprintln!("V zadaných cestách není žádné číslo diskmagu, které by šlo otevřít, není co prohlížet.");
        }
        eprintln!();
        eprintln!("Použití: pareniste [ČÍSLO.EXE | složka s čísly] ...");
        eprintln!("  bez parametru hledá čísla (PARENIxx.EXE) v aktuální složce a jejích podsložkách");
        std::process::exit(2);
    }
    let projects = issues
        .iter()
        .map(|e| {
            Project {
                label: format!("P{}", e.number),
                name: format!("Pařeniště {}", e.number),
                thumb: Some(thumbnail(&e.issue, force_mode)),
            }
        })
        .collect();
    let font = |n: &str| Font::parse(assets::system_file(n)).expect(n);
    let background = assets::picture("!TITLE.JPG").unwrap_or(Pic { w: 1, h: 1, px: vec![0] });
    let (label, project) = assets::system_header();
    // paralaxni scrolling je vychozi zapnuty, pozadi jede polovicni
    // rychlosti; PARENISTE_PARALAXA=k jinou rychlost (1 = jako original)
    let parallax_speed = std::env::var("PARENISTE_PARALAXA").ok().and_then(|v| v.parse::<f64>().ok()).filter(|k| k.is_finite() && *k >= 0.0).unwrap_or(0.5);
    let mut app = App {
        issues,
        projects,
        force_mode,
        shell: Shell::new(background),
        label_font: font("BARD.FN"),
        caption_font: font("MODERN.FN"),
        // nahledy hornich tlacitek: v dm.dm podle napisu (`cacheGetThumb(pc1)`)
        top_thumbs: ["!DOC.JPG", "!SET.JPG", "!HELP.PNG", "!SHELL.PNG", "!BYE.PNG"].map(assets::picture),
        system: (label, project),
        cursor: assets::machina_cursor(),
        screen: Screen::Shell,
        viewer: None,
        current: None,
        mouse: None,
        audio: audio::Audio::new(),
        sounds: Sounds {
            ting: assets::sound("!TING.IFF"),
            dvere: assets::sound("!DVERE.IFF"),
            goodbye: assets::sound("!GOODBYE.WAV"),
            ne: assets::sound("!INCORRE.WAV"),
        },
        quit_at: None,
        surface_size: (0, 0),
        stats: framestats::FrameStats::new(),
        bench: None,
        help: None,
        help_font: font("!14.FN"),
        help_presel: 0,
        window: None,
        gpu: None,
        gpu_state: present::GpuState::default(),
        surface: None,
        modifiers: winit::keyboard::ModifiersState::empty(),
        start_fullscreen: args.iter().any(|a| a == "--fullscreen"),
        parallax: Some(parallax_speed),
        parallax_speed,
        crossfade: true,
    };
    // Machina po startu rovnou otevre menu s tlacitky (`label_reopenmenu` -> `ProcOpenM`)
    app.open_shell();
    if let Some(i) = args.iter().position(|a| a == "--shell-ppm") {
        // kontrola bez okna: obrazovka shellu do souboru (s `--minihelp` i s otevrenym MiniHelpem)
        let out = args.get(i + 1).expect("--shell-ppm soubor");
        // --okno SxV: shell pro okno jineho pomeru stran
        if let Some((w, h)) = args.iter().position(|a| a == "--okno").and_then(|i| args.get(i + 1)).and_then(|v| v.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            && app.shell.fit_window(w, h)
        {
            app.relayout();
        }
        let mut frame = app.shell.frame.clone();
        let (sw, sh) = app.shell.size();
        if args.iter().any(|a| a == "--minihelp") {
            MenuDialog::help(&app.help_font, sw, sh, 0, app.effects_on()).draw(&mut frame, sw, sh, &app.help_font);
        }
        let mut ppm = format!("P6\n{sw} {sh}\n255\n").into_bytes();
        for c in &frame {
            ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, *c as u8]);
        }
        std::fs::write(out, ppm).expect("zapis");
        println!("{} cisel", app.issues.len());
        return;
    }
    // --bench-scroll N: otevre `news` c. 3 (dlouha stranka), N sekund ji posouva sipkami nahoru
    // a dolu a meri snimky; --bench-idle N: stranka stoji, meri se zbytecne kresleni;
    // --bench-shell N: kurzor krouzi po shellu; --bench-help N: totez nad MiniHelpem nad strankou
    let bench_arg = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u64>().ok());
    use app::BenchKind as K;
    for (flag, kind) in [("--bench-scroll", K::Scroll), ("--bench-idle", K::Idle), ("--bench-shell", K::Shell), ("--bench-help", K::Help)] {
        if let Some(secs) = bench_arg(flag) {
            if kind != K::Shell
                && let Some(i) = app.issues.iter().position(|e| e.number == 3).or((!app.issues.is_empty()).then_some(0))
            {
                app.open_issue(i, Some("news"));
            }
            if kind == K::Help {
                app.open_help();
            }
            if kind != K::Idle {
                app.stats.enable();
            }
            let now = Instant::now();
            let end = now + Duration::from_secs(secs);
            app.quit_at = Some(end);
            app.bench = Some(app::Bench { start: now, kind, cpu_ms: framestats::process_cpu_ms().unwrap_or(0.0) });
        }
    }
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.run_app(&mut app).expect("run");
}
