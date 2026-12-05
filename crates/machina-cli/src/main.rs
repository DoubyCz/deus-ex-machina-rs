//! dmtool list <soubor.dm>
//! dmtool extract <soubor.dm> <cilova_slozka> [--utf8]
//!
//! `--utf8` prevede textove stranky (.CZ, .ENG, bez pripony) z Kamenickych do UTF-8.

use std::path::Path;
use std::process::ExitCode;

use machina_core::{dm, kamenicky};

fn is_text_page(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_uppercase();
    matches!(ext.as_str(), "" | "CZ" | "ENG" | "TXT" | "SCR" | "INI")
}

fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [cmd, file] if cmd == "list" => {
            let data = std::fs::read(file)?;
            let a = dm::Archive::parse(&data)?;
            println!("projekt: {}  ({:?}, verze {}, popisek {:?})", a.project, a.kind, a.version, a.label);
            for e in &a.entries {
                println!("{:>9}  {}", e.len, e.name);
            }
            println!("{} souboru", a.entries.len());
        }
        [cmd, file, dest, rest @ ..] if cmd == "extract" => {
            let utf8 = rest.iter().any(|r| r == "--utf8");
            let data = std::fs::read(file)?;
            let a = dm::Archive::parse(&data)?;
            let dest = Path::new(dest);
            std::fs::create_dir_all(dest)?;
            for e in &a.entries {
                let bytes = a.file(&data, e);
                let out = dest.join(&e.name);
                if utf8 && is_text_page(&e.name) {
                    std::fs::write(out, kamenicky::decode(bytes))?;
                } else {
                    std::fs::write(out, bytes)?;
                }
            }
            println!("rozbaleno {} souboru do {}", a.entries.len(), dest.display());
        }
        _ => {
            eprintln!("pouziti:\n  dmtool list <soubor.dm>\n  dmtool extract <soubor.dm> <slozka> [--utf8]");
            return Err("spatne argumenty".into());
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("chyba: {e}");
            ExitCode::FAILURE
        }
    }
}
